use sqlx::AnyPool;

use crate::errors::AppError;
use crate::models::Alias;

#[derive(Clone)]
pub struct AliasRepository {
    pool: AnyPool,
}

impl AliasRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    pub async fn get_all(&self) -> Result<Vec<Alias>, AppError> {
        let rows = crate::db::query_as::<Alias, _>(
            "SELECT id, type, user_id, \"key\", value FROM aliases ORDER BY id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<Alias>, AppError> {
        if user_id.is_empty() {
            return Ok(Vec::new());
        }
        let rows = crate::db::query_as::<Alias, _>(
            "SELECT id, type, user_id, \"key\", value FROM aliases \
             WHERE user_id = ? ORDER BY id ASC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn get_by_user_and_type(
        &self,
        user_id: &str,
        summary_type: i64,
    ) -> Result<Vec<Alias>, AppError> {
        if user_id.is_empty() {
            return Ok(Vec::new());
        }
        let rows = crate::db::query_as::<Alias, _>(
            "SELECT id, type, user_id, \"key\", value FROM aliases \
             WHERE user_id = ? AND type = ? ORDER BY id ASC",
        )
        .bind(user_id)
        .bind(summary_type)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn get_by_user_and_key_and_type(
        &self,
        user_id: &str,
        key: &str,
        summary_type: i64,
    ) -> Result<Vec<Alias>, AppError> {
        if user_id.is_empty() {
            return Ok(Vec::new());
        }
        let rows = crate::db::query_as::<Alias, _>(
            "SELECT id, type, user_id, \"key\", value FROM aliases \
             WHERE user_id = ? AND \"key\" = ? AND type = ? ORDER BY id ASC",
        )
        .bind(user_id)
        .bind(key)
        .bind(summary_type)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }
}

impl AliasRepository {
    /// Go `AliasRepository.Insert`.
    pub async fn insert(&self, alias: &Alias) -> Result<(), AppError> {
        crate::db::query("INSERT INTO aliases (type, user_id, \"key\", value) VALUES (?, ?, ?, ?)")
            .bind(alias.r#type)
            .bind(&alias.user_id)
            .bind(&alias.key)
            .bind(&alias.value)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Go `AliasRepository.DeleteBatch`. Deleting an empty match set succeeds
    /// (observed: GORM treats the empty primary-key list as a no-op).
    pub async fn delete_batch(&self, ids: &[i64]) -> Result<(), AppError> {
        if ids.is_empty() {
            return Ok(());
        }
        for id in ids {
            crate::db::query("DELETE FROM aliases WHERE id = ?")
                .bind(id)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }
}
