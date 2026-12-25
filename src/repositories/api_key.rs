use sqlx::AnyPool;

use crate::errors::AppError;
use crate::models::ApiKey;

#[derive(Clone)]
pub struct ApiKeyRepository {
    pool: AnyPool,
}

impl ApiKeyRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    /// Go `ApiKeyRepository.GetByUser`.
    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<ApiKey>, AppError> {
        if user_id.is_empty() {
            return Ok(Vec::new());
        }
        let rows = crate::db::query_as::<ApiKey, _>(
            "SELECT api_key, user_id, read_only, label FROM api_keys WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Go `ApiKeyRepository.Insert` (validates the same as `ApiKey.IsValid`).
    pub async fn insert(&self, key: &ApiKey) -> Result<(), AppError> {
        if key.api_key.is_empty() || key.label.clone().unwrap_or_default().is_empty() {
            return Err(AppError::BadRequest("invalid API key".to_string()));
        }
        crate::db::query(
            "INSERT INTO api_keys (api_key, user_id, read_only, label) VALUES (?, ?, ?, ?)",
        )
        .bind(&key.api_key)
        .bind(&key.user_id)
        .bind(key.readonly)
        .bind(key.label.clone().unwrap_or_default())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Go `ApiKeyRepository.Delete` (by key value).
    pub async fn delete(&self, api_key: &str) -> Result<(), AppError> {
        crate::db::query("DELETE FROM api_keys WHERE api_key = ?")
            .bind(api_key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
