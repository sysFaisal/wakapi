use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use crate::errors::AppError;
use crate::models::{Duration, Filters, Heartbeat, User, ZERO_TIME_MS};
use crate::repositories::duration::DurationRepository;
use crate::repositories::heartbeat::HeartbeatRepository;
use crate::services::language_mapping::LanguageMappingService;
use crate::utils::UserTz;

#[derive(Clone)]
pub struct DurationService {
    repo: DurationRepository,
    heartbeats: HeartbeatRepository,
    language_mappings: LanguageMappingService,
    pending: Arc<Mutex<HashSet<String>>>,
}

impl DurationService {
    pub fn new(
        repo: DurationRepository,
        heartbeats: HeartbeatRepository,
        language_mappings: LanguageMappingService,
    ) -> Self {
        Self {
            repo,
            heartbeats,
            language_mappings,
            pending: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub fn repo(&self) -> &DurationRepository {
        &self.repo
    }

    /// Mirrors Go DurationService.getLive.
    pub async fn get_live(
        &self,
        from_ms: i64,
        to_ms: i64,
        user: &User,
        timeout_ns: i64,
        include_entities: bool,
    ) -> Result<Vec<Duration>, AppError> {
        let heartbeats = self
            .heartbeats
            .find_all_in_range(&user.id, from_ms, to_ms)
            .await?;
        let tz = UserTz::from_location(user.location_name());

        let mut groups: Vec<Duration> = Vec::new();
        let mut latest_idx: Option<usize> = None;
        let mut entity_durations: HashMap<(String, String), i64> = HashMap::new();

        for hb in heartbeats {
            // Go ExcludeFromDurations: (type == "app" AND category == "ai coding")
            if hb.r#type.as_deref() == Some("app") && hb.category.as_deref() == Some("ai coding") {
                continue;
            }
            let mut d1 = Duration::new_from_heartbeat(&hb, timeout_ns);
            if !include_entities {
                d1 = d1.with_entity_ignored();
            }
            let d1 = d1.hashed();

            let Some(li) = latest_idx else {
                groups.push(d1);
                latest_idx = Some(0);
                continue;
            };

            let same_day = tz.date_of(d1.time_ms) == tz.date_of(groups[li].time_ms);
            let dur_ns = if same_day {
                (d1.time_ms - groups[li].time_ms) * 1_000_000 - groups[li].duration_ns
            } else {
                0
            };
            let contribution = if dur_ns < timeout_ns { dur_ns } else { 0 };
            groups[li].duration_ns += contribution;

            if dur_ns >= timeout_ns || groups[li].group_hash != d1.group_hash || !same_day {
                groups.push(d1);
                latest_idx = Some(groups.len() - 1);
            } else {
                groups[li].num_heartbeats += 1;
                // Mirrors Go updateDurationEntity heuristic.
                let gh = groups[li].group_hash.clone();
                let key1 = (gh.clone(), hb.entity.clone());
                let key2 = (gh, groups[li].entity.clone());
                let entry = entity_durations.entry(key1).or_insert(0);
                *entry += groups[li].duration_ns;
                let dur1 = *entry;
                let dur2 = entity_durations.get(&key2).copied().unwrap_or(0);
                if dur1 > dur2 {
                    groups[li].entity = hb.entity.clone();
                }
            }
        }

        groups.sort_by_key(|d| d.time_ms);
        Ok(groups)
    }

    fn filters_to_matches(d: &Duration, filters: &Filters) -> bool {
        // Mirrors Go DurationService.filtersToColumnMap (NativeSummaryTypes only).
        let check = |list: &[String], value: &str| -> bool {
            list.is_empty() || Filters::matches(list, value)
        };
        check(&filters.project, &d.project)
            && check(&filters.language, &d.language)
            && check(&filters.editor, &d.editor)
            && check(&filters.os, &d.operating_system)
            && check(&filters.machine, &d.machine)
            && check(&filters.branch, &d.branch)
            && check(&filters.category, &d.category)
    }

    async fn augment(&self, durations: &mut [Duration], user_id: &str) -> Result<(), AppError> {
        let mappings = self
            .language_mappings
            .resolve_by_user(user_id)
            .await
            .unwrap_or_default();
        for d in durations {
            d.augmented(&mappings);
        }
        Ok(())
    }

    fn filter<'a>(
        &self,
        durations: Vec<Duration>,
        user: &User,
        filters: &Filters,
    ) -> Vec<Duration> {
        durations
            .into_iter()
            .filter(|d| filters.match_duration(d))
            .filter(|d| !(user.exclude_unknown_projects() && d.project.is_empty()))
            .collect()
    }

    async fn get_cached(
        &self,
        from_ms: i64,
        to_ms: i64,
        user: &User,
        filters: &Filters,
    ) -> Result<Vec<Duration>, AppError> {
        let mut durations = self.repo.get_all_within(from_ms, to_ms, &user.id).await?;
        if !filters.is_empty() {
            durations.retain(|d| Self::filters_to_matches(d, filters));
        }
        self.augment(&mut durations, &user.id).await?;
        durations.sort_by_key(|d| d.time_ms);
        Ok(durations)
    }

    async fn get_latest_time(
        &self,
        user: &User,
        cached: &[Duration],
        filters: &Filters,
    ) -> Result<i64, AppError> {
        if !filters.is_empty() {
            if let Ok(Some(latest)) = self.repo.get_latest_by_user(&user.id).await {
                return Ok(latest.time_end_ms());
            }
        }
        if let Some(last) = cached.last() {
            return Ok(last.time_end_ms());
        }
        Ok(ZERO_TIME_MS)
    }

    /// Mirrors Go DurationService.merge.
    fn merge(d1: Vec<Duration>, d2: Vec<Duration>, user: &User) -> Result<Vec<Duration>, AppError> {
        if d1.is_empty() {
            return Ok(d2);
        }
        if d2.is_empty() {
            return Ok(d1);
        }
        let middle_left = d1.last().unwrap().clone();
        let middle_right = d2.first().unwrap().clone();
        let diff_ns =
            (middle_right.time_ms - middle_left.time_ms) * 1_000_000 - middle_left.duration_ns;
        if diff_ns < 0 {
            return Err(AppError::Internal(
                "failed to merge durations due to overlap".to_string(),
            ));
        }

        let mut merged = Vec::with_capacity(d1.len() + d2.len());
        merged.extend_from_slice(&d1[..d1.len() - 1]);

        if diff_ns < user.heartbeats_timeout_ns() {
            if middle_left.group_hash == middle_right.group_hash {
                let mut m = middle_left;
                m.duration_ns += diff_ns + middle_right.duration_ns;
                m.num_heartbeats += middle_right.num_heartbeats;
                m.rehash();
                merged.push(m);
            } else {
                let mut left = middle_left;
                left.duration_ns += diff_ns;
                left.rehash();
                merged.push(left);
                merged.push(middle_right);
            }
        } else {
            merged.push(middle_left);
            merged.push(middle_right);
        }
        if d2.len() > 1 {
            merged.extend_from_slice(&d2[1..]);
        }
        Ok(merged)
    }

    /// Mirrors Go DurationService.Get.
    pub async fn get(
        &self,
        from_ms: i64,
        to_ms: i64,
        user: &User,
        filters: &Filters,
        custom_timeout_ns: Option<i64>,
        skip_cache: bool,
    ) -> Result<Vec<Duration>, AppError> {
        let effective_timeout = custom_timeout_ns.unwrap_or_else(|| user.heartbeats_timeout_ns());
        let skip_cache = skip_cache
            || effective_timeout != user.heartbeats_timeout_ns()
            || filters.is_project_details();

        if skip_cache {
            let mut durations = self
                .get_live(
                    from_ms,
                    to_ms,
                    user,
                    effective_timeout,
                    filters.is_project_details(),
                )
                .await?;
            self.augment(&mut durations, &user.id).await?;
            return Ok(self.filter(durations, user, filters));
        }

        let cached = match self.get_cached(from_ms, to_ms, user, filters).await {
            Ok(c) => c,
            Err(e) => {
                tracing::error!("failed to get cached durations: {}", e);
                Vec::new()
            }
        };
        let mut durations = cached.clone();

        let latest_time = self.get_latest_time(user, &cached, filters).await?;
        let mut missing_from = 0i64;
        let mut need_live = false;
        if latest_time == ZERO_TIME_MS {
            if cached.is_empty() {
                missing_from = from_ms;
                need_live = true;
            }
        } else if latest_time < to_ms {
            missing_from = if from_ms > latest_time {
                from_ms
            } else {
                latest_time + 1_000
            };
            need_live = true;
        }

        if need_live && (missing_from == ZERO_TIME_MS || missing_from < to_ms) {
            let mut missing = self
                .get_live(
                    missing_from,
                    to_ms,
                    user,
                    effective_timeout,
                    filters.is_project_details(),
                )
                .await?;
            self.augment(&mut missing, &user.id).await?;
            if cached.is_empty() {
                durations = missing;
            } else {
                durations = Self::merge(cached, missing, user)?;
            }
        }

        Ok(self.filter(durations, user, filters))
    }

    /// Mirrors Go DurationService.Regenerate.
    pub async fn regenerate(&self, user: &User, force_all: bool) -> Result<(), AppError> {
        {
            let mut pending = self.pending.lock().unwrap();
            if !pending.insert(user.id.clone()) {
                return Ok(());
            }
        }
        let result = self.regenerate_inner(user, force_all).await;
        self.pending.lock().unwrap().remove(&user.id);
        result
    }

    async fn regenerate_inner(&self, user: &User, force_all: bool) -> Result<(), AppError> {
        let mut from_ms = ZERO_TIME_MS;
        if !force_all {
            if let Some(latest) = self.repo.get_latest_by_user(&user.id).await? {
                from_ms = latest.time_end_ms();
            }
        }

        if !force_all && from_ms == ZERO_TIME_MS {
            let latest_hb = self.heartbeats.get_latest_time(&user.id).await?;
            if latest_hb.is_none() || latest_hb == Some(0) {
                return Ok(());
            }
        }

        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let durations = self
            .get(from_ms, now_ms, user, &Filters::default(), None, force_all)
            .await?;

        if force_all {
            self.repo.delete_by_user(&user.id).await?;
        }
        self.repo.insert_batch(&durations).await?;
        Ok(())
    }

    /// Incrementally regenerates durations covering `heartbeats`: only drops
    /// and recomputes durations whose span overlaps `[min_time - timeout, now]`,
    /// avoiding full-history rewrites on every heartbeat POST.
    pub async fn on_heartbeats_created(
        &self,
        user: &User,
        heartbeats: &[Heartbeat],
    ) -> Result<(), AppError> {
        let Some(min_hb_time) = heartbeats.iter().map(|h| h.time).min() else {
            return Ok(());
        };
        {
            let mut pending = self.pending.lock().unwrap();
            if !pending.insert(user.id.clone()) {
                return Ok(());
            }
        }
        let result = self.regenerate_incremental_from(user, min_hb_time).await;
        self.pending.lock().unwrap().remove(&user.id);
        result
    }

    async fn regenerate_incremental_from(
        &self,
        user: &User,
        min_hb_time: i64,
    ) -> Result<(), AppError> {
        // When no durations exist yet (fresh/pre-seeded DB), backfill once from
        // the start of history so earlier heartbeats are never skipped.
        if self.repo.get_latest_by_user(&user.id).await?.is_none() {
            return self.regenerate_inner(user, true).await;
        }
        let timeout_ms = user.heartbeats_timeout_ms();
        let cutoff = min_hb_time.saturating_sub(timeout_ms);
        let overlap_start = self.repo.min_time_overlapping(&user.id, cutoff).await?;
        let from_ms = overlap_start.map_or(min_hb_time, |t| t.min(min_hb_time));

        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        // Include future-skewed heartbeats (Go Timely allows up to +1h).
        let to_ms = now_ms.max(min_hb_time).saturating_add(3_600_000);

        let durations = self
            .get(from_ms, to_ms, user, &Filters::default(), None, true)
            .await?;

        if overlap_start.is_some() {
            self.repo.delete_by_user_from(&user.id, from_ms).await?;
        }
        self.repo.insert_batch(&durations).await?;
        Ok(())
    }

    pub async fn delete_by_user(&self, user_id: &str) -> Result<(), AppError> {
        self.repo.delete_by_user(user_id).await
    }
}
