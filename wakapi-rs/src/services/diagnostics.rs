use crate::errors::AppError;
use crate::models::Diagnostics;
use crate::repositories::diagnostics::DiagnosticsRepository;

#[derive(Clone)]
pub struct DiagnosticsService {
    repo: DiagnosticsRepository,
}

impl DiagnosticsService {
    pub fn new(repo: DiagnosticsRepository) -> Self {
        Self { repo }
    }

    /// Mirrors Go DiagnosticsService.Create (zeroes ID, then inserts).
    pub async fn create(&self, diagnostics: &Diagnostics) -> Result<(), AppError> {
        self.repo.insert(diagnostics).await
    }
}
