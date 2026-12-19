use sqlx::SqlitePool;

use crate::errors::AppError;
use crate::models::User;

#[derive(Clone)]
pub struct UserRepository {
    pool: SqlitePool,
}

impl UserRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn find_by_user_api_key(&self, key: &str) -> Result<Option<User>, AppError> {
        let user = sqlx::query_as::<_, User>(
            "SELECT id, api_key, email, password, created_at, last_logged_in_at, \
             has_data, heartbeats_timeout_sec FROM users WHERE api_key = ? LIMIT 1",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;
        Ok(user)
    }

    pub async fn find_by_api_key(
        &self,
        key: &str,
        require_full_access: bool,
    ) -> Result<Option<User>, AppError> {
        let user = sqlx::query_as::<_, User>(
            "SELECT u.id, u.api_key, u.email, u.password, u.created_at, \
             u.last_logged_in_at, u.has_data, u.heartbeats_timeout_sec \
             FROM api_keys k JOIN users u ON u.id = k.user_id \
             WHERE k.api_key = ? AND (? = 0 OR k.read_only = 0) LIMIT 1",
        )
        .bind(key)
        .bind(if require_full_access { 1 } else { 0 })
        .fetch_optional(&self.pool)
        .await?;
        Ok(user)
    }

    pub async fn set_has_data(&self, user_id: &str) -> Result<(), AppError> {
        sqlx::query("UPDATE users SET has_data = 1 WHERE id = ?")
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
