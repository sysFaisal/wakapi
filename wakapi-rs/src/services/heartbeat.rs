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
}
