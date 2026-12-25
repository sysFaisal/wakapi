//! Port of Go `services/housekeeping.go`: data-retention cleanup, inactive
//! user cleanup and database vacuuming, driven by the cron scheduler.

use chrono::Duration as ChronoDuration;

use crate::errors::AppError;
use crate::models::User;
use crate::repositories::duration::DurationRepository;
use crate::repositories::heartbeat::HeartbeatRepository;
use crate::repositories::summary::SummaryRepository;
use crate::state::AppState;

pub struct HousekeepingService;

impl HousekeepingService {
    /// Mirrors Go CleanUserDataBefore: drops heartbeats, durations and
    /// summaries at or before `before_ms`.
    pub async fn clean_user_data_before(state: &AppState, user: &User, before_ms: i64) -> Result<(), AppError> {
        tracing::warn!(
            "cleaning up user data older than {:?} (user {})",
            chrono::DateTime::from_timestamp_millis(before_ms),
            user.id
        );
        if state.config.app.data_cleanup_dry_run {
            tracing::info!("skipping actual data deletion for dry run");
            return Ok(());
        }
        HeartbeatRepository::new(state.pool.clone())
            .delete_by_user_before(&user.id, before_ms)
            .await?;
        DurationRepository::new(state.pool.clone())
            .delete_by_user_before(&user.id, before_ms)
            .await?;
        SummaryRepository::new(state.pool.clone())
            .delete_by_user_before(&user.id, before_ms)
            .await?;
        Ok(())
    }

    /// Mirrors Go runCleanData: per-user retention cutoff
    /// `now - data_retention_months`.
    pub async fn run_clean_data(state: &AppState) -> Result<(), AppError> {
        let retention = state.config.app.data_retention_months;
        if retention <= 0 {
            return Ok(());
        }
        let users = state.users.get_all().await?;
        let before_ms = (chrono::Utc::now() - ChronoDuration::days(30 * retention))
            .timestamp_millis();
        for user in users {
            if let Err(e) = Self::clean_user_data_before(state, &user, before_ms).await {
                tracing::error!("failed to clear old user data: user {} ({})", user.id, e);
            }
        }
        Ok(())
    }

    /// Mirrors Go CleanInactiveUsers: delete users that never logged in since
    /// `before_ms` and have no data.
    pub async fn run_clean_inactive_users(state: &AppState) -> Result<(), AppError> {
        let max_months = state.config.app.max_inactive_months;
        if max_months <= 0 {
            return Ok(());
        }
        let before_ms = (chrono::Utc::now() - ChronoDuration::days(30 * max_months))
            .timestamp_millis();
        let users = state.users.get_all().await?;
        let mut deleted = 0;
        for u in &users {
            let last_ok = u.last_logged_in_at.unwrap_or(0) >= before_ms;
            if last_ok || u.has_data {
                continue;
            }
            tracing::warn!("deleting user due to inactivity and no data: {}", u.id);
            if let Err(e) = state.users.delete_user(&u.id).await {
                tracing::error!("failed to delete user {}: {}", u.id, e);
            } else {
                deleted += 1;
            }
        }
        tracing::info!(
            "deleted users due to inactivity: {} of {}",
            deleted,
            users.len()
        );
        Ok(())
    }

    /// Mirrors Go runVacuumOrOptimizeDatabase (SQLite/Postgres: VACUUM,
    /// MySQL: OPTIMIZE TABLE).
    pub async fn vacuum(state: &AppState) -> Result<(), AppError> {
        match crate::db::dialect() {
            crate::db::Dialect::Mysql => {
                for table in [
                    "users",
                    "api_keys",
                    "aliases",
                    "language_mappings",
                    "project_labels",
                    "key_string_values",
                    "heartbeats",
                    "durations",
                    "summaries",
                    "summary_items",
                    "diagnostics",
                    "leaderboard_items",
                ] {
                    crate::db::query(format!("OPTIMIZE TABLE {table}"))
                        .execute(&state.pool)
                        .await?;
                }
            }
            _ => {
                crate::db::query("VACUUM").execute(&state.pool).await?;
            }
        }
        Ok(())
    }
}
