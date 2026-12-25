use sqlx::AnyPool;

use crate::errors::AppError;
use crate::models::ProjectLabel;

#[derive(Clone)]
pub struct ProjectLabelRepository {
    pool: AnyPool,
}

impl ProjectLabelRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    pub async fn get_all(&self) -> Result<Vec<ProjectLabel>, AppError> {
        let rows = crate::db::query_as::<ProjectLabel, _>(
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
        let rows = crate::db::query_as::<ProjectLabel, _>(
            "SELECT id, user_id, project_key, label FROM project_labels \
             WHERE user_id = ? ORDER BY id ASC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }
}

impl ProjectLabelRepository {
    /// Go `ProjectLabelRepository.Insert`.
    pub async fn insert(&self, label: &ProjectLabel) -> Result<(), AppError> {
        crate::db::query("INSERT INTO project_labels (user_id, project_key, label) VALUES (?, ?, ?)")
            .bind(&label.user_id)
            .bind(label.project_key.clone().unwrap_or_default())
            .bind(label.label.clone().unwrap_or_default())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Go `ProjectLabelRepository.Delete`.
    pub async fn delete(&self, id: i64) -> Result<(), AppError> {
        crate::db::query("DELETE FROM project_labels WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
