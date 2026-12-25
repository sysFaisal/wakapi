use std::time::Duration;

use crate::errors::AppError;
use crate::models::Alias;
use crate::repositories::alias::AliasRepository;
use crate::utils::cache::TtlCache;

#[derive(Clone)]
pub struct AliasService {
    repo: AliasRepository,
    user_cache: TtlCache<String, Vec<Alias>>,
}

impl AliasService {
    pub fn new(repo: AliasRepository) -> Self {
        Self {
            repo,
            user_cache: TtlCache::new(Duration::from_secs(10 * 60)),
        }
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<Alias>, AppError> {
        let key = user_id.to_string();
        if let Some(cached) = self.user_cache.get(&key) {
            return Ok(cached);
        }
        let rows = self.repo.get_by_user(user_id).await?;
        self.user_cache.insert(key, rows.clone());
        Ok(rows)
    }

    pub async fn get_by_user_and_type(
        &self,
        user_id: &str,
        summary_type: i64,
    ) -> Result<Vec<Alias>, AppError> {
        let all = self.get_by_user(user_id).await?;
        Ok(all
            .into_iter()
            .filter(|a| a.r#type == summary_type)
            .collect())
    }

    /// Go `AliasService.Create`: `Alias.IsValid` then insert.
    pub async fn create(&self, alias: &Alias) -> Result<(), AppError> {
        if !alias_is_valid(alias) {
            return Err(AppError::BadRequest("invalid alias".to_string()));
        }
        self.repo.insert(alias).await?;
        self.user_cache.remove(&alias.user_id);
        Ok(())
    }

    /// Go `AliasService.DeleteMulti`.
    pub async fn delete_multi(&self, aliases: &[Alias]) -> Result<(), AppError> {
        for a in aliases {
            if a.user_id.is_empty() {
                return Err(AppError::BadRequest("no user id specified".to_string()));
            }
        }
        let ids: Vec<i64> = aliases.iter().map(|a| a.id).collect();
        self.repo.delete_batch(&ids).await?;
        for a in aliases {
            self.user_cache.remove(&a.user_id);
        }
        Ok(())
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
