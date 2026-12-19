use std::collections::HashMap;

use crate::errors::AppError;
use crate::models::LanguageMapping;
use crate::repositories::language_mapping::LanguageMappingRepository;

/// ponytail: no TTL cache yet (Go caches per user for 24h). Add when mapping
/// tables grow or summary throughput matters.
#[derive(Clone)]
pub struct LanguageMappingService {
    repo: LanguageMappingRepository,
    custom_languages: HashMap<String, String>,
}

impl LanguageMappingService {
    pub fn new(repo: LanguageMappingRepository, custom_languages: HashMap<String, String>) -> Self {
        Self {
            repo,
            custom_languages,
        }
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
        let mut mappings = self.custom_languages.clone();
        for m in self.repo.get_by_user(user_id).await? {
            mappings.insert(
                m.extension.unwrap_or_default(),
                m.language.unwrap_or_default(),
            );
        }
        Ok(mappings)
    }
}
