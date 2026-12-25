use std::time::Duration;

use crate::errors::AppError;
use crate::models::{Filters, LeaderboardItemRanked, SUMMARY_LANGUAGE, UNKNOWN_SUMMARY_KEY};
use crate::repositories::leaderboard::{LeaderboardRepository, NewLeaderboardItem};
use crate::routes::api::summary::resolve_interval_go;
use crate::services::summary::SummaryService;
use crate::services::user::UserService;
use crate::utils::UserTz;
use crate::utils::cache::TtlCache;

#[derive(Clone)]
pub struct LeaderboardService {
    repo: LeaderboardRepository,
    users: UserService,
    summaries: SummaryService,
    /// Config `app.leaderboard_scope` (Go LeaderboardService.defaultScope).
    scope: String,
    agg_cache: TtlCache<String, Vec<LeaderboardItemRanked>>,
}

impl LeaderboardService {
    pub fn new(
        repo: LeaderboardRepository,
        users: UserService,
        summaries: SummaryService,
        scope: String,
    ) -> Self {
        Self {
            repo,
            users,
            summaries,
            scope,
            agg_cache: TtlCache::new(Duration::from_secs(6 * 3600)),
        }
    }

    pub fn flush_cache(&self) {
        self.agg_cache.clear();
    }

    pub async fn count_users(&self, exclude_zero: bool) -> Result<i64, AppError> {
        self.repo.count_users(exclude_zero).await
    }

    pub async fn get_all_aggregated(
        &self,
        intervals: &[String],
        by: Option<i64>,
        limit: i64,
        skip: i64,
    ) -> Result<Vec<LeaderboardItemRanked>, AppError> {
        let key = format!("{}|{:?}|{limit}|{skip}", intervals.join(","), by);
        if let Some(cached) = self.agg_cache.get(&key) {
            return Ok(cached);
        }
        let rows = self
            .repo
            .get_all_aggregated(intervals, by, limit, skip)
            .await?;
        self.agg_cache.insert(key, rows.clone());
        Ok(rows)
    }

    pub async fn get_by_user_and_interval(
        &self,
        user_id: &str,
        intervals: &[String],
        by: Option<i64>,
    ) -> Result<Vec<LeaderboardItemRanked>, AppError> {
        self.repo
            .get_by_user_and_interval(user_id, intervals, by)
            .await
    }

    /// Mirrors Go LeaderboardService.Schedule -> generate: regenerates the
    /// leaderboard for all users opted in (public_leaderboard=1), reusing a
    /// single summary computation when the user uses the default 600s timeout.
    pub async fn generate(&self) -> Result<(), AppError> {
        tracing::info!("generating leaderboard, interval {}", self.scope);
        let users = self.users.get_all_by_leaderboard(true).await?;
        let interval = self.scope.clone();
        const DEFAULT_TIMEOUT_NS: i64 = 600 * 1_000_000_000;

        for user in users {
            if let Err(e) = self
                .repo
                .delete_by_user_and_interval(&user.id, &interval)
                .await
            {
                tracing::error!(
                    "failed to delete leaderboard items for {}: {}",
                    user.id,
                    e
                );
                continue;
            }
            let tz = UserTz::from_location(user.location_name());
            let Some((from, to)) = resolve_interval_go(&interval, &tz, user.start_of_week_day())
            else {
                tracing::error!("invalid leaderboard interval {interval}");
                continue;
            };
            let from_ms = from.timestamp_millis();
            let to_ms = to.timestamp_millis();

            let default_summary = match self
                .summaries
                .summarize(
                    from_ms,
                    to_ms,
                    &user,
                    &Filters::default(),
                    Some(DEFAULT_TIMEOUT_NS),
                )
                .await
            {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!(
                        "failed to regenerate general leaderboard for {}: {}",
                        user.id,
                        e
                    );
                    continue;
                }
            };

            let total = default_summary.total_time()
                - default_summary.total_time_by_key(SUMMARY_LANGUAGE, UNKNOWN_SUMMARY_KEY);
            let mut batch = vec![NewLeaderboardItem {
                user_id: user.id.clone(),
                interval: interval.clone(),
                by: None,
                total: total * 1_000_000_000,
                key: None,
            }];

            // Reuse default_summary when the user's timeout already equals 600s.
            let lang_summary = if user.heartbeats_timeout_ns() == DEFAULT_TIMEOUT_NS {
                Some(default_summary)
            } else {
                match self
                    .summaries
                    .summarize(from_ms, to_ms, &user, &Filters::default(), None)
                    .await
                {
                    Ok(s) => Some(s),
                    Err(e) => {
                        tracing::error!(
                            "failed to regenerate aggregated leaderboard for {}: {}",
                            user.id,
                            e
                        );
                        None
                    }
                }
            };

            if let Some(summary) = lang_summary {
                for item in summary.get_by_type(SUMMARY_LANGUAGE) {
                    if item.key == UNKNOWN_SUMMARY_KEY {
                        continue;
                    }
                    batch.push(NewLeaderboardItem {
                        user_id: user.id.clone(),
                        interval: interval.clone(),
                        by: Some(SUMMARY_LANGUAGE as i64),
                        total: summary.total_time_by_key(SUMMARY_LANGUAGE, &item.key)
                            * 1_000_000_000,
                        key: Some(item.key.clone()),
                    });
                }
            }

            if let Err(e) = self.repo.insert_batch(&batch).await {
                tracing::error!(
                    "failed to persist leaderboard items for {}: {}",
                    user.id,
                    e
                );
            }
        }
        self.flush_cache();
        tracing::info!("finished leaderboard generation");
        Ok(())
    }
}
