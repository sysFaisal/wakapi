use crate::errors::AppError;
use crate::models::LeaderboardItemRanked;
use crate::repositories::leaderboard::LeaderboardRepository;

/// ponytail: no cache (Go ttlcache 6h); reads hit the DB directly.
#[derive(Clone)]
pub struct LeaderboardService {
    repo: LeaderboardRepository,
}

impl LeaderboardService {
    pub fn new(repo: LeaderboardRepository) -> Self {
        Self { repo }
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
}
