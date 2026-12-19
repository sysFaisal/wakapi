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

    pub fn repo(&self) -> &HeartbeatRepository {
        &self.repo
    }
}
