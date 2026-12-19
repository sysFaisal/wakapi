use crate::errors::AppError;
use crate::models::Alias;
use crate::repositories::alias::AliasRepository;

/// ponytail: no in-memory alias cache yet (Go uses a sync.Map). Add when
/// alias mutations exist and per-request DB reads become hot.
#[derive(Clone)]
pub struct AliasService {
    repo: AliasRepository,
}

impl AliasService {
    pub fn new(repo: AliasRepository) -> Self {
        Self { repo }
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<Alias>, AppError> {
        self.repo.get_by_user(user_id).await
    }

    pub async fn get_by_user_and_type(
        &self,
        user_id: &str,
        summary_type: i64,
    ) -> Result<Vec<Alias>, AppError> {
        self.repo.get_by_user_and_type(user_id, summary_type).await
    }

    pub async fn get_by_user_and_key_and_type(
        &self,
        user_id: &str,
        key: &str,
        summary_type: i64,
    ) -> Result<Vec<Alias>, AppError> {
        self.repo
            .get_by_user_and_key_and_type(user_id, key, summary_type)
            .await
    }
}
