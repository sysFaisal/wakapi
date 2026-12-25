use sqlx::AnyPool;

use crate::errors::AppError;
use crate::models::KeyStringValue;

#[derive(Clone)]
pub struct KeyValueRepository {
    pool: AnyPool,
}

impl KeyValueRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    pub async fn get_all(&self) -> Result<Vec<KeyStringValue>, AppError> {
        let rows = crate::db::query_as::<KeyStringValue, _>(
            "SELECT \"key\", value FROM key_string_values ORDER BY \"key\" ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn get(&self, key: &str) -> Result<Option<KeyStringValue>, AppError> {
        let row = crate::db::query_as::<KeyStringValue, _>(
            "SELECT \"key\", value FROM key_string_values WHERE \"key\" = ? LIMIT 1",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    pub async fn set(&self, key: &str, value: &str) -> Result<(), AppError> {
        crate::db::query(
            "INSERT INTO key_string_values (\"key\", value) VALUES (?, ?) \
             ON CONFLICT(\"key\") DO UPDATE SET \"value\" = excluded.\"value\"",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn delete(&self, key: &str) -> Result<(), AppError> {
        crate::db::query("DELETE FROM key_string_values WHERE \"key\" = ?")
            .bind(key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
