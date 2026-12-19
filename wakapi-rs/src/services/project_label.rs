use std::collections::HashMap;

use crate::errors::AppError;
use crate::models::ProjectLabel;
use crate::repositories::project_label::ProjectLabelRepository;

#[derive(Clone)]
pub struct ProjectLabelService {
    repo: ProjectLabelRepository,
}

impl ProjectLabelService {
    pub fn new(repo: ProjectLabelRepository) -> Self {
        Self { repo }
    }

    /// Go `ProjectLabelService.Create`.
    pub async fn create(&self, label: &ProjectLabel) -> Result<(), AppError> {
        self.repo.insert(label).await
    }

    /// Go `ProjectLabelService.Delete`.
    pub async fn delete(&self, label: &ProjectLabel) -> Result<(), AppError> {
        if label.user_id.is_empty() {
            return Err(AppError::BadRequest("no user id specified".to_string()));
        }
        self.repo.delete(label.id).await
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<ProjectLabel>, AppError> {
        self.repo.get_by_user(user_id).await
    }

    /// Mirrors Go ProjectLabelService.GetByUserGroupedInverted:
    /// label -> project labels.
    pub async fn get_by_user_grouped_inverted(
        &self,
        user_id: &str,
    ) -> Result<HashMap<String, Vec<ProjectLabel>>, AppError> {
        let mut grouped: HashMap<String, Vec<ProjectLabel>> = HashMap::new();
        for l in self.repo.get_by_user(user_id).await? {
            grouped
                .entry(l.label.clone().unwrap_or_default())
                .or_default()
                .push(l);
        }
        Ok(grouped)
    }
}
