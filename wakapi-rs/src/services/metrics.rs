use crate::errors::AppError;
use crate::repositories::metrics::MetricsRepository;

/// ponytail: no cache (Go ttlcache for active users); DB read directly.
#[derive(Clone)]
pub struct MetricsService {
    repo: MetricsRepository,
}

impl MetricsService {
    pub fn new(repo: MetricsRepository) -> Self {
        Self { repo }
    }

    pub async fn get_database_size(&self) -> Result<i64, AppError> {
        self.repo.get_database_size().await
    }
}
