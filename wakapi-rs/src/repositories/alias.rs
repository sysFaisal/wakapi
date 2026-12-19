use sqlx::SqlitePool;

use crate::errors::AppError;
use crate::models::Alias;

#[derive(Clone)]
pub struct AliasRepository {
    pool: SqlitePool,
}

impl AliasRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn get_all(&self) -> Result<Vec<Alias>, AppError> {
        let rows = sqlx::query_as::<_, Alias>(
            "SELECT id, type, user_id, key, value FROM aliases ORDER BY id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<Alias>, AppError> {
        if user_id.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query_as::<_, Alias>(
            "SELECT id, type, user_id, key, value FROM aliases \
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
        let rows = sqlx::query_as::<_, Alias>(
            "SELECT id, type, user_id, key, value FROM aliases \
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
        let rows = sqlx::query_as::<_, Alias>(
            "SELECT id, type, user_id, key, value FROM aliases \
             WHERE user_id = ? AND key = ? AND type = ? ORDER BY id ASC",
        )
        .bind(user_id)
        .bind(key)
        .bind(summary_type)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }
}
