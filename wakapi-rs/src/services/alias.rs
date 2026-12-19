use crate::errors::AppError;
use crate::models::Alias;
use crate::repositories::alias::AliasRepository;

/// ponytail: no in-memory alias cache yet (Go uses a sync.Map). Add when
/// alias mutations exist and per-request DB reads become hot.
#[derive(Clone)]
pub struct AliasService {
    repo: AliasRepository,
}

impl AliasService {
    pub fn new(repo: AliasRepository) -> Self {
        Self { repo }
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<Alias>, AppError> {
        self.repo.get_by_user(user_id).await
    }

    pub async fn get_by_user_and_type(
        &self,
        user_id: &str,
        summary_type: i64,
    ) -> Result<Vec<Alias>, AppError> {
        self.repo.get_by_user_and_type(user_id, summary_type).await
    }

    /// Go `AliasService.Create`: `Alias.IsValid` then insert.
    pub async fn create(&self, alias: &Alias) -> Result<(), AppError> {
        if !alias_is_valid(alias) {
            return Err(AppError::BadRequest("invalid alias".to_string()));
        }
        self.repo.insert(alias).await
    }

    /// Go `AliasService.DeleteMulti`.
    pub async fn delete_multi(&self, aliases: &[Alias]) -> Result<(), AppError> {
        for a in aliases {
            if a.user_id.is_empty() {
                return Err(AppError::BadRequest("no user id specified".to_string()));
            }
        }
        let ids: Vec<i64> = aliases.iter().map(|a| a.id).collect();
        self.repo.delete_batch(&ids).await
    }

    pub async fn get_by_user_and_key_and_type(
        &self,
        user_id: &str,
        key: &str,
        summary_type: i64,
    ) -> Result<Vec<Alias>, AppError> {
        self.repo
            .get_by_user_and_key_and_type(user_id, key, summary_type)
            .await
    }
}

/// Go `models.Alias.IsValid` + `validateWildcard`.
fn alias_is_valid(alias: &Alias) -> bool {
    alias.key != ""
        && alias.value != ""
        && (0..=8).contains(&alias.r#type)
        && validate_wildcard(&alias.value)
}

fn validate_wildcard(value: &str) -> bool {
    if !value.contains('*') && !value.contains('?') {
        return true;
    }
    let stripped = value.replace(['*', '?'], "");
    stripped.chars().count() >= 3
}
