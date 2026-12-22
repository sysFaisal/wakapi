use sqlx::AnyPool;

use crate::errors::AppError;
use crate::models::LanguageMapping;

#[derive(Clone)]
pub struct LanguageMappingRepository {
    pool: AnyPool,
}

impl LanguageMappingRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    pub async fn get_all(&self) -> Result<Vec<LanguageMapping>, AppError> {
        let rows = crate::db::query_as::<LanguageMapping, _>(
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
        let rows = crate::db::query_as::<LanguageMapping, _>(
            "SELECT id, user_id, extension, language FROM language_mappings \
             WHERE user_id = ? ORDER BY id ASC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }
}

impl LanguageMappingRepository {
    /// Go `LanguageMappingRepository.GetById`.
    pub async fn get_by_id(&self, id: i64) -> Result<Option<LanguageMapping>, AppError> {
        let row = crate::db::query_as::<LanguageMapping, _>(
            "SELECT id, user_id, extension, language FROM language_mappings WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    /// Go `LanguageMappingRepository.Insert` (composite unique on
    /// `(user_id, extension)`; an empty extension is accepted by SQLite).
    pub async fn insert(&self, mapping: &LanguageMapping) -> Result<(), AppError> {
        crate::db::query(
            "INSERT INTO language_mappings (user_id, extension, language) VALUES (?, ?, ?)",
        )
        .bind(&mapping.user_id)
        .bind(mapping.extension.clone().unwrap_or_default())
        .bind(mapping.language.clone().unwrap_or_default())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Go `LanguageMappingRepository.Delete`.
    pub async fn delete(&self, id: i64) -> Result<(), AppError> {
        crate::db::query("DELETE FROM language_mappings WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
