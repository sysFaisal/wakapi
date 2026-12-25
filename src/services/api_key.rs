use crate::errors::AppError;
use crate::models::ApiKey;
use crate::repositories::api_key::ApiKeyRepository;

/// ponytail: no per-user TTL cache yet (Go caches API keys for 24h).
#[derive(Clone)]
pub struct ApiKeyService {
    repo: ApiKeyRepository,
}

impl ApiKeyService {
    pub fn new(repo: ApiKeyRepository) -> Self {
        Self { repo }
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<ApiKey>, AppError> {
        self.repo.get_by_user(user_id).await
    }

    pub async fn create(&self, key: &ApiKey) -> Result<(), AppError> {
        self.repo.insert(key).await
    }

    pub async fn delete(&self, key: &ApiKey) -> Result<(), AppError> {
        if key.user_id.is_empty() {
            return Err(AppError::BadRequest("no user id specified".to_string()));
        }
        self.repo.delete(&key.api_key).await
    }
}
