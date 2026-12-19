use crate::errors::AppError;
use crate::models::User;
use crate::repositories::user::UserRepository;

#[derive(Clone)]
pub struct UserService {
    repo: UserRepository,
}

impl UserService {
    pub fn new(repo: UserRepository) -> Self {
        Self { repo }
    }

    /// Mirrors Go UserService.GetUserByKey: users.api_key first, then api_keys join.
    pub async fn get_user_by_key(
        &self,
        key: &str,
        require_full_access: bool,
    ) -> Result<User, AppError> {
        if key.is_empty() {
            return Err(AppError::Unauthorized);
        }
        if let Some(user) = self.repo.find_by_user_api_key(key).await? {
            return Ok(user);
        }
        if let Some(user) = self
            .repo
            .find_by_api_key(key, require_full_access)
            .await?
        {
            return Ok(user);
        }
        Err(AppError::Unauthorized)
    }

    /// Mirrors Go UserService.GetUserById (Ok(None) when missing).
    pub async fn get_user_by_id(&self, id: &str) -> Result<Option<User>, AppError> {
        self.repo.find_by_id(id).await
    }

    pub async fn set_has_data(&self, user_id: &str) -> Result<(), AppError> {
        self.repo.set_has_data(user_id).await
    }

    pub async fn get_all(&self) -> Result<Vec<User>, AppError> {
        self.repo.get_all().await
    }
}
