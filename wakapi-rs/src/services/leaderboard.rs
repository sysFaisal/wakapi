use crate::errors::AppError;
use crate::models::{LeaderboardItemRanked, Filters, SUMMARY_LANGUAGE, UNKNOWN_SUMMARY_KEY};
use crate::repositories::leaderboard::{LeaderboardRepository, NewLeaderboardItem};
use crate::services::summary::SummaryService;
use crate::services::user::UserService;
use crate::utils::UserTz;
use crate::routes::api::summary::resolve_interval_go;

/// ponytail: no cache (Go ttlcache 6h); reads hit the DB directly.
#[derive(Clone)]
pub struct LeaderboardService {
    repo: LeaderboardRepository,
    users: UserService,
    summaries: SummaryService,
    /// Config `app.leaderboard_scope` (Go LeaderboardService.defaultScope).
    scope: String,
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
        }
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
        self.repo
            .get_all_aggregated(intervals, by, limit, skip)
            .await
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
    /// leaderboard for all users opted in (public_leaderboard=1).
    /// ponytail: totals are recomputed live from durations (Go reads
    /// persisted summaries via Retrieve); numbers match when the
    /// summaries table is up to date.
    pub async fn generate(&self) -> Result<(), AppError> {
        tracing::info!("generating leaderboard, interval {}", self.scope);
        let users = self.users.get_all_by_leaderboard(true).await?;
        let interval = self.scope.clone();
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
            match self.generate_by_user(&user, &interval).await {
                Ok(item) => {
                    if let Err(e) = self.repo.insert_batch(&[item]).await {
                        tracing::error!(
                            "failed to persist general leaderboard for {}: {}",
                            user.id,
                            e
                        );
                    }
                }
                Err(e) => tracing::error!(
                    "failed to regenerate general leaderboard for {}: {}",
                    user.id,
                    e
                ),
            }
            match self.generate_aggregated_by_user(&user, &interval, SUMMARY_LANGUAGE).await {                Ok(items) if !items.is_empty() => {
                    if let Err(e) = self.repo.insert_batch(&items).await {
                        tracing::error!(
                            "failed to persist aggregated leaderboard for {}: {}",
                            user.id,
                            e
                        );
                    }
                }
                Ok(_) => {}
                Err(e) => tracing::error!(
                    "failed to regenerate aggregated leaderboard for {}: {}",
                    user.id,
                    e
                ),
            }
        }
        tracing::info!("finished leaderboard generation");
        Ok(())
    }

    /// Mirrors Go GenerateByUser: total time minus unknown language time.
    async fn generate_by_user(
        &self,
        user: &crate::models::User,
        interval: &str,
    ) -> Result<NewLeaderboardItem, AppError> {
        let tz = UserTz::from_location(user.location_name());
        let (from, to) = resolve_interval_go(interval, &tz, user.start_of_week_day())
            .ok_or_else(|| AppError::BadRequest(format!("invalid interval {interval}")))?;
        // Go passes DefaultHeartbeatsTimeout (600s) as the custom timeout.
        let timeout_ns = Some(600i64 * 1_000_000_000);
        let summary = self
            .summaries
            .summarize(
                from.timestamp_millis(),
                to.timestamp_millis(),
                user,
                &Filters::default(),
                timeout_ns,
            )
            .await?;
        let total = summary.total_time()
            - summary.total_time_by_key(SUMMARY_LANGUAGE, UNKNOWN_SUMMARY_KEY);
        // Go LeaderboardItem.Total is time.Duration: stored as ns.
        Ok(NewLeaderboardItem {
            user_id: user.id.clone(),
            interval: interval.to_string(),
            by: None,
            total: total * 1_000_000_000,
            key: None,
        })
    }

    /// Mirrors Go GenerateAggregatedByUser: one row per key, excluding the
    /// unknown-language bucket.
    async fn generate_aggregated_by_user(
        &self,
        user: &crate::models::User,
        interval: &str,
        by: u8,
    ) -> Result<Vec<NewLeaderboardItem>, AppError> {
        let tz = UserTz::from_location(user.location_name());
        let (from, to) = resolve_interval_go(interval, &tz, user.start_of_week_day())
            .ok_or_else(|| AppError::BadRequest(format!("invalid interval {interval}")))?;
        let summary = self
            .summaries
            .summarize(
                from.timestamp_millis(),
                to.timestamp_millis(),
                user,
                &Filters::default(),
                None,
            )
            .await?;
        let mut items = Vec::new();
        for item in summary.get_by_type(by) {
            if item.key == UNKNOWN_SUMMARY_KEY {
                continue;
            }
            items.push(NewLeaderboardItem {
                user_id: user.id.clone(),
                interval: interval.to_string(),
                by: Some(by as i64),
                total: summary.total_time_by_key(by, &item.key) * 1_000_000_000,
                key: Some(item.key.clone()),
            });
        }
        Ok(items)
    }
}
