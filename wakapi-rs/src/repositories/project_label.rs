use sqlx::SqlitePool;

use crate::errors::AppError;
use crate::models::ProjectLabel;

#[derive(Clone)]
pub struct ProjectLabelRepository {
    pool: SqlitePool,
}

impl ProjectLabelRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn get_all(&self) -> Result<Vec<ProjectLabel>, AppError> {
        let rows = sqlx::query_as::<_, ProjectLabel>(
            "SELECT id, user_id, project_key, label FROM project_labels ORDER BY id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<ProjectLabel>, AppError> {
        if user_id.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query_as::<_, ProjectLabel>(
            "SELECT id, user_id, project_key, label FROM project_labels \
             WHERE user_id = ? ORDER BY id ASC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }
}
