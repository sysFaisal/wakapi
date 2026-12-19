use sqlx::SqlitePool;

use crate::errors::AppError;
use crate::models::LanguageMapping;

#[derive(Clone)]
pub struct LanguageMappingRepository {
    pool: SqlitePool,
}

impl LanguageMappingRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn get_all(&self) -> Result<Vec<LanguageMapping>, AppError> {
        let rows = sqlx::query_as::<_, LanguageMapping>(
            "SELECT id, user_id, extension, language FROM language_mappings ORDER BY id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<LanguageMapping>, AppError> {
        if user_id.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query_as::<_, LanguageMapping>(
            "SELECT id, user_id, extension, language FROM language_mappings \
             WHERE user_id = ? ORDER BY id ASC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }
}
