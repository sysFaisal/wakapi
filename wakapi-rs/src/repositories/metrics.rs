use sqlx::AnyPool;

use crate::errors::AppError;

/// Mirrors Go MetricsRepository (SQLite branch only).
#[derive(Clone)]
pub struct MetricsRepository {
    pool: AnyPool,
}

impl MetricsRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    /// Mirrors Go MetricsRepository.GetDatabaseSize for SQLite
    /// (page_count * page_size).
    pub async fn get_database_size(&self) -> Result<i64, AppError> {
        let size: i64 = crate::db::query_scalar(
            "SELECT page_count * page_size as size \
             FROM pragma_page_count(), pragma_page_size()",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(size)
    }
}
