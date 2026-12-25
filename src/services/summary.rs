use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use chrono::{Duration as ChronoDuration, Local, TimeZone};

use crate::errors::AppError;
use crate::models::{
    Filters, Heartbeat, SUMMARY_BRANCH, SUMMARY_CATEGORY, SUMMARY_EDITOR, SUMMARY_ENTITY,
    SUMMARY_LANGUAGE, SUMMARY_MACHINE, SUMMARY_OS, SUMMARY_PROJECT, SummaryData, SummaryItem, User,
    ZERO_TIME_MS, all_summary_types,
};
use crate::repositories::summary::SummaryRepository;
use crate::services::duration::DurationService;

#[derive(Clone)]
pub struct SummaryService {
    repo: SummaryRepository,
    durations: DurationService,
    heartbeat_cache: Arc<Mutex<HashMap<String, i64>>>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn local_midnight_ms(ms: i64) -> i64 {
    let Some(utc) = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms) else {
        return ms;
    };
    let local = utc.with_timezone(&Local);
    let date = local.date_naive();
    let naive = date.and_hms_opt(0, 0, 0).unwrap();
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|d| d.timestamp_millis())
        .unwrap_or(ms - (ms.rem_euclid(86_400_000)))
}

fn local_midnight_after_ms(ms: i64, days: i64) -> i64 {
    let Some(utc) = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms) else {
        return ms;
    };
    let date = utc.with_timezone(&Local).date_naive() + ChronoDuration::days(days);
    let naive = date.and_hms_opt(0, 0, 0).unwrap();
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|d| d.timestamp_millis())
        .unwrap_or(ms + days * 86_400_000)
}

impl SummaryService {
    pub fn new(repo: SummaryRepository, durations: DurationService) -> Self {
        Self {
            repo,
            durations,
            heartbeat_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn repo(&self) -> &SummaryRepository {
        &self.repo
    }

    pub fn durations(&self) -> &DurationService {
        &self.durations
    }

    pub async fn insert(&self, summary: &SummaryData) -> Result<i64, AppError> {
        self.repo.insert(summary).await
    }

    pub async fn delete_by_user(&self, user_id: &str) -> Result<(), AppError> {
        self.repo.delete_by_user(user_id).await
    }

    /// Mirrors Go SummaryService.Summarize (live aggregation from durations).
    pub async fn summarize(
        &self,
        from_ms: i64,
        to_ms: i64,
        user: &User,
        filters: &Filters,
        custom_timeout_ns: Option<i64>,
    ) -> Result<SummaryData, AppError> {
        let durations = self
            .durations
            .get(from_ms, to_ms, user, filters, custom_timeout_ns, false)
            .await?;

        let mut types = vec![
            SUMMARY_PROJECT,
            SUMMARY_LANGUAGE,
            SUMMARY_EDITOR,
            SUMMARY_OS,
            SUMMARY_MACHINE,
            SUMMARY_CATEGORY,
        ];
        if filters.is_project_details() {
            types.push(SUMMARY_BRANCH);
            types.push(SUMMARY_ENTITY);
        }

        let mut summary = SummaryData {
            user_id: user.id.clone(),
            from_ms,
            to_ms,
            num_heartbeats: durations.iter().map(|d| d.num_heartbeats).sum(),
            ..Default::default()
        };

        for t in types {
            let mut map: HashMap<String, i64> = HashMap::new();
            for d in &durations {
                *map.entry(d.get_key(t)).or_insert(0) += d.duration_ns;
            }
            let mut items: Vec<SummaryItem> = map
                .into_iter()
                .map(|(key, ns)| SummaryItem {
                    key,
                    total: ns / 1_000_000_000,
                })
                .collect();
            items.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.key.cmp(&b.key)));
            if let Some(list) = summary.get_by_type_mut(t) {
                *list = items;
            }
        }

        if let (Some(first), Some(last)) = (durations.first(), durations.last()) {
            summary.from_ms = first.time_ms;
            summary.to_ms = last.time_ms;
        }
        if !filters.is_project_details() {
            summary.branches.clear();
            summary.entities.clear();
        }
        summary.sort_items();
        Ok(summary)
    }

    /// Mirrors Go SummaryService.Retrieve.
    pub async fn retrieve(
        &self,
        from_ms: i64,
        to_ms: i64,
        user: &User,
        filters: &Filters,
        custom_timeout_ns: Option<i64>,
    ) -> Result<SummaryData, AppError> {
        let requested_timeout = custom_timeout_ns.unwrap_or_else(|| user.heartbeats_timeout_ns());
        let requires_filtering = !filters.is_empty();
        let must_recompute =
            requires_filtering || requested_timeout != user.heartbeats_timeout_ns();

        let mut summaries = if !must_recompute {
            let mut result = self
                .repo
                .get_by_user_within(&user.id, from_ms, to_ms)
                .await?;
            Self::fix_zero_duration(&mut result);
            result
        } else {
            Vec::new()
        };

        let missing = Self::get_missing_intervals(from_ms, to_ms, &summaries, false);
        let missing_len = missing.len();
        for (start, end) in missing {
            let s = self
                .summarize(start, end, user, filters, custom_timeout_ns)
                .await?;
            if missing_len > 2 && s.from_ms == s.to_ms {
                continue;
            }
            summaries.push(s);
        }

        summaries.sort_by_key(|s| s.from_ms);
        let mut summary = Self::merge_summaries(&summaries)?;

        if summary.from_ms < from_ms {
            summary.from_ms = from_ms;
        }
        if summary.total_time() == 0 {
            summary.from_ms = from_ms;
            summary.to_ms = to_ms;
        }
        summary.sort_items();
        Ok(summary)
    }

    /// Mirrors Go SummaryService's heartbeat-created listener (batched): checks
    /// the cached latest heartbeat once per batch and drops summaries whose
    /// `to_time` reaches the earliest out-of-order heartbeat.
    pub async fn on_heartbeats_created(
        &self,
        user_id: &str,
        heartbeats: &[Heartbeat],
    ) -> Result<(), AppError> {
        let (Some(min_time), Some(max_time)) = (
            heartbeats.iter().map(|h| h.time).min(),
            heartbeats.iter().map(|h| h.time).max(),
        ) else {
            return Ok(());
        };
        let previous = self.heartbeat_cache.lock().unwrap().get(user_id).copied();
        if previous.is_none_or(|t| min_time < t) {
            if let Some(latest) = self.repo.get_last_by_single_user(user_id).await? {
                if latest > min_time {
                    self.repo.delete_by_user_after(user_id, min_time).await?;
                }
            }
        }
        let next = previous.map_or(max_time, |p| p.max(max_time));
        self.heartbeat_cache
            .lock()
            .unwrap()
            .insert(user_id.to_string(), next);
        Ok(())
    }

    fn fix_zero_duration(summaries: &mut [SummaryData]) {
        let n = summaries.len();
        for i in 0..n {
            if summaries[i].from_ms == summaries[i].to_ms {
                summaries[i].to_ms += 1_000;
                if i + 1 < n && summaries[i + 1].from_ms < summaries[i].to_ms {
                    summaries[i + 1].from_ms += 1_000;
                }
            }
        }
    }

    fn get_missing_intervals(
        from_ms: i64,
        to_ms: i64,
        summaries: &[SummaryData],
        precise: bool,
    ) -> Vec<(i64, i64)> {
        if summaries.is_empty() {
            return vec![(from_ms, to_ms)];
        }
        let mut intervals = Vec::new();
        if from_ms < summaries[0].from_ms {
            intervals.push((from_ms, summaries[0].from_ms));
        }
        for i in 0..summaries.len().saturating_sub(1) {
            let t1 = summaries[i].to_ms;
            let t2 = summaries[i + 1].from_ms;
            if t1 == t2 || t1 == to_ms || t1 > to_ms {
                continue;
            }
            let mut td1 = t1;
            let mut td2 = t2;
            if !precise {
                td1 = local_midnight_after_ms(t1, 1);
                td2 = local_midnight_ms(t2);
                if local_midnight_after_ms(td1, 1) == t1 {
                    td1 -= 3_600_000;
                }
            }
            if td1 < td2 {
                intervals.push((t1, t2));
            }
        }
        if to_ms > summaries[summaries.len() - 1].to_ms {
            intervals.push((summaries[summaries.len() - 1].to_ms, to_ms));
        }
        intervals
    }

    fn merge_summary_items(existing: Vec<SummaryItem>, new: &[SummaryItem]) -> Vec<SummaryItem> {
        let mut items: HashMap<String, SummaryItem> =
            existing.into_iter().map(|i| (i.key.clone(), i)).collect();
        for item in new {
            if let Some(it) = items.get_mut(&item.key) {
                it.total += item.total;
            } else {
                items.insert(
                    item.key.clone(),
                    SummaryItem {
                        key: item.key.clone(),
                        total: item.total,
                    },
                );
            }
        }
        let mut list: Vec<SummaryItem> = items.into_values().collect();
        list.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.key.cmp(&b.key)));
        list
    }

    fn merge_summaries(summaries: &[SummaryData]) -> Result<SummaryData, AppError> {
        if summaries.is_empty() {
            return Err(AppError::Internal("no summaries given".to_string()));
        }
        let mut final_summary = SummaryData::new_empty(&summaries[0].user_id);
        let mut min_time = now_ms();
        let mut max_time = ZERO_TIME_MS;
        let mut processed: HashSet<i64> = HashSet::new();

        for s in summaries {
            if processed.contains(&s.from_ms) {
                continue;
            }
            if s.user_id != final_summary.user_id {
                return Err(AppError::Internal("users don't match".to_string()));
            }
            let total_time = s.total_time();
            if s.from_ms < min_time && total_time > 0 {
                min_time = s.from_ms;
            }
            if s.to_ms > max_time && total_time > 0 {
                max_time = s.to_ms;
            }
            for t in all_summary_types() {
                let merged = Self::merge_summary_items(
                    final_summary.get_by_type(t).clone(),
                    s.get_by_type(t),
                );
                if let Some(list) = final_summary.get_by_type_mut(t) {
                    *list = merged;
                }
            }
            final_summary.num_heartbeats += s.num_heartbeats;
            processed.insert(s.from_ms);
        }
        final_summary.from_ms = min_time;
        final_summary.to_ms = if max_time < min_time {
            min_time
        } else {
            max_time
        };
        Ok(final_summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: &str, total: i64) -> SummaryItem {
        SummaryItem {
            key: key.to_string(),
            total,
        }
    }

    #[test]
    fn merge_fix_and_missing_intervals() {
        let a = SummaryData {
            user_id: "u".into(),
            from_ms: 1_000,
            to_ms: 1_000,
            projects: vec![item("p1", 30)],
            ..Default::default()
        };
        let b = SummaryData {
            user_id: "u".into(),
            from_ms: 5_000,
            to_ms: 9_000,
            projects: vec![item("p1", 10), item("p2", 20)],
            ..Default::default()
        };
        let mut fixed = vec![a, b];
        SummaryService::fix_zero_duration(&mut fixed);
        assert_eq!((fixed[0].from_ms, fixed[0].to_ms), (1_000, 2_000));
        assert_eq!(fixed[1].from_ms, 5_000);

        let merged = SummaryService::merge_summaries(&fixed).unwrap();
        assert_eq!((merged.from_ms, merged.to_ms), (1_000, 9_000));
        assert_eq!(merged.total_time_by(SUMMARY_PROJECT), 60);
        assert_eq!(merged.num_heartbeats, 0);

        // Cross-day gap: summaries end/start at 10:00 and 12:00 next day UTC.
        let day = 86_400_000i64;
        let s1 = SummaryData {
            user_id: "u".into(),
            from_ms: 0,
            to_ms: 10 * 3_600_000,
            ..Default::default()
        };
        let s2 = SummaryData {
            user_id: "u".into(),
            from_ms: day + 12 * 3_600_000,
            to_ms: day + 13 * 3_600_000,
            ..Default::default()
        };
        let missing = SummaryService::get_missing_intervals(0, 2 * day, &[s1, s2], false);
        // Adjacent days produce no intra-gap; only the post tail is missing.
        assert_eq!(missing, vec![(day + 13 * 3_600_000, 2 * day)]);
    }
}
