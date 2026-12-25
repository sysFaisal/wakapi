use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use chrono::Duration as ChronoDuration;

use crate::errors::AppError;
use crate::models::{Filters, User};
use crate::repositories::heartbeat::HeartbeatRepository;
use crate::services::duration::DurationService;
use crate::services::summary::SummaryService;
use crate::services::user::UserService;
use crate::utils::UserTz;

/// Aggregation service (Go `AggregationService` port) with per-user locks.
#[derive(Clone)]
pub struct AggregationService {
    users: UserService,
    summaries: SummaryService,
    durations: DurationService,
    heartbeats: HeartbeatRepository,
    locks: Arc<Mutex<HashSet<String>>>,
}

impl AggregationService {
    pub fn new(
        users: UserService,
        summaries: SummaryService,
        durations: DurationService,
        heartbeats: HeartbeatRepository,
    ) -> Self {
        Self {
            users,
            summaries,
            durations,
            heartbeats,
            locks: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub fn try_lock(&self, user_id: &str) -> bool {
        let mut locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        locks.insert(user_id.to_string())
    }

    pub fn unlock(&self, user_id: &str) {
        let mut locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        locks.remove(user_id);
    }

    pub fn is_locked(&self, user_id: &str) -> bool {
        let locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        locks.contains(user_id)
    }

    /// Clears summaries for a user and runs a full duration + summary rebuild.
    pub async fn regenerate_user(&self, user: &User) -> Result<(), AppError> {
        self.summaries.delete_by_user(&user.id).await?;
        self.aggregate_user_full(user).await
    }

    /// Mirrors Go generateUserJobs.
    pub fn generate_user_jobs(user: &User, start_ms: i64) -> Vec<(i64, i64)> {
        let tz = UserTz::from_location(user.location_name());
        let Some(start_local) = tz.local_dt_ms(start_ms) else {
            return Vec::new();
        };
        let from_before = start_local - ChronoDuration::seconds(1);
        let from_date = from_before.date_naive() + ChronoDuration::days(1);
        let mut from_ms = tz.midnight_ms(from_date);
        let today_midnight = tz.midnight_ms(tz.now_local().date_naive());
        let end_ms = today_midnight - 1_000;

        let mut jobs = Vec::new();
        // Guard against pathological clock/tz loops.
        for _ in 0..100_000 {
            if from_ms >= end_ms {
                break;
            }
            let Some(from_local) = tz.local_dt_ms(from_ms) else {
                break;
            };
            let next_date = from_local.date_naive() + ChronoDuration::days(1);
            let mut to_ms = tz.midnight_ms(next_date);
            if to_ms <= from_ms {
                to_ms = from_ms + 24 * 3_600_000;
            }
            jobs.push((from_ms, to_ms));
            from_ms = to_ms;
        }
        jobs
    }

    /// Mirrors Go AggregateSummaries(userId, DurationsRegenerationFull): full
    /// duration regeneration plus daily summaries for one user.
    pub async fn aggregate_user_full(&self, user: &User) -> Result<(), AppError> {
        let start_ms = self
            .heartbeats
            .get_first_all()
            .await?
            .into_iter()
            .find(|(id, _)| id == &user.id)
            .map(|(_, t)| t)
            .unwrap_or(-1);
        self.durations.regenerate(user, true).await?;
        if start_ms < 0 {
            return Ok(());
        }
        for (from_ms, to_ms) in Self::generate_user_jobs(user, start_ms) {
            let summary = self
                .summaries
                .summarize(from_ms, to_ms, user, &Filters::default(), None)
                .await?;
            if let Err(e) = self.summaries.insert(&summary).await {
                tracing::error!(
                    "failed to save summary for {} [{}..{}]: {}",
                    user.id,
                    from_ms,
                    to_ms,
                    e
                );
            }
        }
        Ok(())
    }

    /// Mirrors Go AggregateSummaries(..., DurationsRegenerationIncremental) for all users.
    pub async fn aggregate_summaries(&self) -> Result<(), AppError> {
        let last_summaries = self.summaries.repo().get_last_by_user().await?;
        let first_heartbeats: HashMap<String, i64> =
            self.heartbeats.get_first_all().await?.into_iter().collect();
        let users = self.users.get_all().await?;

        for user in users {
            let start = last_summaries
                .get(&user.id)
                .copied()
                .filter(|t| *t >= 0)
                .or_else(|| first_heartbeats.get(&user.id).copied().filter(|t| *t >= 0));
            let Some(start_ms) = start else {
                continue;
            };

            if let Err(e) = self.durations.regenerate(&user, false).await {
                tracing::error!("failed to regenerate durations for {}: {}", user.id, e);
            }
            for (from_ms, to_ms) in Self::generate_user_jobs(&user, start_ms) {
                match self
                    .summaries
                    .summarize(from_ms, to_ms, &user, &Filters::default(), None)
                    .await
                {
                    Ok(summary) => {
                        if let Err(e) = self.summaries.insert(&summary).await {
                            tracing::error!(
                                "failed to save summary for {} [{}..{}]: {}",
                                user.id,
                                from_ms,
                                to_ms,
                                e
                            );
                        }
                    }
                    Err(e) => {
                        tracing::error!(
                            "failed to summarize for {} [{}..{}]: {}",
                            user.id,
                            from_ms,
                            to_ms,
                            e
                        );
                    }
                }
            }
        }
        Ok(())
    }
}
