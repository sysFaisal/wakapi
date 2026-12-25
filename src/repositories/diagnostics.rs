use sqlx::AnyPool;

use crate::errors::AppError;
use crate::models::Diagnostics;

#[derive(Clone)]
pub struct DiagnosticsRepository {
    pool: AnyPool,
}

impl DiagnosticsRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    pub async fn insert(&self, d: &Diagnostics) -> Result<(), AppError> {
        crate::db::query(
            "INSERT INTO diagnostics (platform, architecture, plugin, cli_version, logs, stacktrace) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(d.platform.as_deref().unwrap_or(""))
        .bind(d.architecture.as_deref().unwrap_or(""))
        .bind(d.plugin.as_deref().unwrap_or(""))
        .bind(d.cli_version.as_deref().unwrap_or(""))
        .bind(d.logs.as_deref().unwrap_or(""))
        .bind(d.stacktrace.as_deref().unwrap_or(""))
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
