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
        if let Some(user) = self.repo.find_by_api_key(key, require_full_access).await? {
            return Ok(user);
        }
        Err(AppError::Unauthorized)
    }

    /// Mirrors Go UserService.GetUserById (Ok(None) when missing).
    pub async fn get_user_by_id(&self, id: &str) -> Result<Option<User>, AppError> {
        self.repo.find_by_id(id).await
    }

    /// Mirrors Go UserService.GetUserByEmail (validates syntax; MX check is
    /// ponytail-skipped in Rust, see README known gaps).
    pub async fn get_user_by_email(&self, email: &str) -> Result<Option<User>, AppError> {
        if email.is_empty() || !crate::utils::valid_email(email) {
            return Ok(None);
        }
        self.repo.find_by_email(email).await
    }

    /// Mirrors Go UserService.CreateOrGet: insert with GORM defaults, return
    /// `(user, created)`; an existing id is returned untouched.
    pub async fn create_or_get(
        &self,
        user: &User,
        password_hash: &str,
    ) -> Result<(User, bool), AppError> {
        self.repo.insert_or_get(user, password_hash).await
    }

    /// Mirrors Go UserService.Update (cache flush is a no-op here).
    pub async fn update(&self, user: &User) -> Result<User, AppError> {
        self.repo.update_all(user).await?;
        Ok(user.clone())
    }

    pub async fn set_has_data(&self, user_id: &str) -> Result<(), AppError> {
        self.repo.set_has_data(user_id).await
    }

    pub async fn get_all(&self) -> Result<Vec<User>, AppError> {
        self.repo.get_all().await
    }

    /// Mirrors Go UserService.GetAllByLeaderboard.
    pub async fn get_all_by_leaderboard(&self, enabled: bool) -> Result<Vec<User>, AppError> {
        self.repo.get_all_by_leaderboard(enabled).await
    }

    /// Mirrors Go UserService.Delete (repo delete_user).
    pub async fn delete_user(&self, user_id: &str) -> Result<(), AppError> {
        self.repo.delete_user(user_id).await
    }

    pub async fn change_user_id(&self, old_id: &str, new_id: &str) -> Result<User, AppError> {
        self.repo.change_user_id(old_id, new_id).await
    }

    pub async fn get_user_by_reset_token(&self, token: &str) -> Result<Option<User>, AppError> {
        self.repo.find_by_reset_token(token).await
    }

    pub async fn get_user_by_unsubscribe_token(
        &self,
        token: &str,
    ) -> Result<Option<User>, AppError> {
        self.repo.find_by_unsubscribe_token(token).await
    }

    pub async fn get_user_by_sub(
        &self,
        auth_type: &str,
        sub: &str,
    ) -> Result<Option<User>, AppError> {
        self.repo.find_by_sub(auth_type, sub).await
    }

    pub async fn get_all_by_reports(&self, enabled: bool) -> Result<Vec<User>, AppError> {
        self.repo.get_all_by_reports(enabled).await
    }

    /// Mirrors Go UserService.Count.
    pub async fn count(&self) -> Result<i64, AppError> {
        self.repo.count().await
    }

    /// Mirrors Go UserService.GetActive with `exact=false`:
    /// `minDate = now - inactive_days` days, truncated to begin of hour
    /// in server-local time (Go `datetime.BeginOfHour` uses the local zone).
    pub async fn get_active(&self, inactive_days: i64) -> Result<Vec<User>, AppError> {
        use chrono::{Duration as ChronoDuration, TimeZone, Timelike, Utc};
        let min_local_naive = (Utc::now() - ChronoDuration::days(inactive_days)).naive_utc();
        // BeginOfHour in Local: convert instant to local, truncate, back.
        let utc = chrono::DateTime::<Utc>::from_naive_utc_and_offset(min_local_naive, Utc);
        let local = utc.with_timezone(&chrono::Local);
        let begin = local.date_naive().and_hms_opt(local.hour(), 0, 0).unwrap();
        let begin_local = chrono::Local
            .from_local_datetime(&begin)
            .earliest()
            .map(|d| d.timestamp_millis())
            .unwrap_or(utc.timestamp_millis());
        self.repo.get_by_last_active_after(begin_local).await
    }
}
