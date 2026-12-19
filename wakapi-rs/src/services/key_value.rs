use crate::errors::AppError;
use crate::models::KeyStringValue;
use crate::repositories::key_value::KeyValueRepository;

#[derive(Clone)]
pub struct KeyValueService {
    repo: KeyValueRepository,
}

impl KeyValueService {
    pub fn new(repo: KeyValueRepository) -> Self {
        Self { repo }
    }

    pub async fn get_string(&self, key: &str) -> Result<Option<KeyStringValue>, AppError> {
        self.repo.get(key).await
    }

    /// Mirrors Go KeyValueService.MustGetString (returns empty value on miss).
    pub async fn must_get_string(&self, key: &str) -> KeyStringValue {
        match self.repo.get(key).await {
            Ok(Some(kv)) => kv,
            _ => KeyStringValue {
                key: key.to_string(),
                value: Some(String::new()),
            },
        }
    }

    pub async fn put_string(&self, key: &str, value: &str) -> Result<(), AppError> {
        self.repo.set(key, value).await
    }

    /// Go `KeyValueService.DeleteString`.
    pub async fn delete_string(&self, key: &str) -> Result<(), AppError> {
        self.repo.delete(key).await
    }
}
