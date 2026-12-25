//! Weekly coding report generator (port of Go `services/report.go`).

use chrono::{Duration as ChronoDuration, Utc};

use crate::errors::AppError;
use crate::models::Filters;
use crate::state::AppState;
use crate::utils::uuid_v4;

pub struct ReportService;

impl ReportService {
    /// Generates and sends weekly email reports to all opted-in users with an email.
    pub async fn send_weekly_reports(state: &AppState) -> Result<(), AppError> {
        if !state.mail.is_enabled() {
            return Ok(());
        }
        let users = state.users.get_all_by_reports(true).await?;
        let now = Utc::now();
        let from_ms = (now - ChronoDuration::days(7)).timestamp_millis();
        let to_ms = now.timestamp_millis();

        for mut user in users {
            if user.email.as_deref().unwrap_or("").is_empty() {
                continue;
            }
            if user
                .unsubscribe_token
                .as_deref()
                .unwrap_or("")
                .is_empty()
            {
                user.unsubscribe_token = Some(uuid_v4());
                let _ = state.users.update(&user).await;
            }
            match state
                .summaries
                .retrieve(from_ms, to_ms, &user, &Filters::default(), None)
                .await
            {
                Ok(summary) => {
                    if let Err(e) = state.mail.send_report(&user, &summary).await {
                        tracing::error!("failed to send weekly report to {}: {}", user.id, e);
                    }
                }
                Err(e) => {
                    tracing::error!("failed to generate weekly report for {}: {}", user.id, e);
                }
            }
        }
        Ok(())
    }
}
