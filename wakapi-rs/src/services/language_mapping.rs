use std::collections::HashMap;
use std::time::Duration;

use crate::errors::AppError;
use crate::models::LanguageMapping;
use crate::repositories::language_mapping::LanguageMappingRepository;
use crate::utils::cache::TtlCache;

#[derive(Clone)]
pub struct LanguageMappingService {
    repo: LanguageMappingRepository,
    custom_languages: HashMap<String, String>,
    resolved_cache: TtlCache<String, HashMap<String, String>>,
}

impl LanguageMappingService {
    pub fn new(repo: LanguageMappingRepository, custom_languages: HashMap<String, String>) -> Self {
        Self {
            repo,
            custom_languages,
            resolved_cache: TtlCache::new(Duration::from_secs(10 * 60)),
        }
    }

    /// Go `LanguageMappingService.GetById`.
    pub async fn get_by_id(&self, id: i64) -> Result<Option<LanguageMapping>, AppError> {
        self.repo.get_by_id(id).await
    }

    /// Go `LanguageMappingService.Create` (no IsValid check there).
    pub async fn create(&self, mapping: &LanguageMapping) -> Result<(), AppError> {
        self.repo.insert(mapping).await?;
        self.resolved_cache.remove(&mapping.user_id);
        Ok(())
    }

    /// Go `LanguageMappingService.Delete`.
    pub async fn delete(&self, mapping: &LanguageMapping) -> Result<(), AppError> {
        if mapping.user_id.is_empty() {
            return Err(AppError::BadRequest("no user id specified".to_string()));
        }
        self.repo.delete(mapping.id).await?;
        self.resolved_cache.remove(&mapping.user_id);
        Ok(())
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<LanguageMapping>, AppError> {
        self.repo.get_by_user(user_id).await
    }

    /// Mirrors Go LanguageMappingService.ResolveByUser: server custom_languages
    /// overridden by the user's own mappings (extension -> language).
    pub async fn resolve_by_user(
        &self,
        user_id: &str,
    ) -> Result<HashMap<String, String>, AppError> {
        let key = user_id.to_string();
        if let Some(cached) = self.resolved_cache.get(&key) {
            return Ok(cached);
        }
        let mut mappings = self.custom_languages.clone();
        for m in self.repo.get_by_user(user_id).await? {
            mappings.insert(
                m.extension.unwrap_or_default(),
                m.language.unwrap_or_default(),
            );
        }
        self.resolved_cache.insert(key, mappings.clone());
        Ok(mappings)
    }
}
