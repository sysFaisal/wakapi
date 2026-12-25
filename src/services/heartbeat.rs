use crate::errors::AppError;
use crate::models::Heartbeat;
use crate::repositories::heartbeat::HeartbeatRepository;

#[derive(Clone)]
pub struct HeartbeatService {
    repo: HeartbeatRepository,
}

impl HeartbeatService {
    pub fn new(repo: HeartbeatRepository) -> Self {
        Self { repo }
    }

    pub async fn insert_batch(&self, heartbeats: &[Heartbeat]) -> Result<(), AppError> {
        if heartbeats.is_empty() {
            return Ok(());
        }
        self.repo.insert_batch(heartbeats).await
    }

    /// Mirrors Go HeartbeatService.GetLatestByUser (no cache in Rust port).
    pub async fn get_latest_by_user(&self, user_id: &str) -> Result<Option<Heartbeat>, AppError> {
        self.repo.get_latest_by_user(user_id).await
    }

    pub fn repo(&self) -> &HeartbeatRepository {
        &self.repo
    }

    /// Mirrors Go HeartbeatService.Count(true) (exact count on SQLite).
    pub async fn count(&self) -> Result<i64, AppError> {
        self.repo.count().await
    }

    /// Mirrors Go HeartbeatService.CountByUser.
    pub async fn count_by_user(&self, user_id: &str) -> Result<i64, AppError> {
        self.repo.count_by_user(user_id).await
    }

    /// Mirrors Go HeartbeatService.CountByUsers.
    pub async fn count_by_users(
        &self,
        user_ids: &[String],
    ) -> Result<Vec<(String, i64)>, AppError> {
        self.repo.count_by_users(user_ids).await
    }

    pub async fn delete_by_user(&self, user_id: &str) -> Result<(), AppError> {
        self.repo.delete_by_user(user_id).await
    }

    pub async fn get_first_by_user(&self, user_id: &str) -> Result<Option<i64>, AppError> {
        self.repo.get_first_by_user(user_id).await
    }

    pub async fn distinct_projects(&self, user_id: &str) -> Result<Vec<String>, AppError> {
        self.repo.distinct_projects(user_id).await
    }
}
