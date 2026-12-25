//! Cron scheduler (Fase 6): mirrors Go's service `Schedule()` methods —
//! daily summary aggregation, leaderboard generation, data cleanup and
//! database vacuuming, each driven by its configurable cron expression.
//!
//! Like Go's artifex default queue (single worker), all job bodies run on
//! one serialized queue so concurrent cron jobs never fight over the SQLite
//! write lock.

use std::future::Future;
use std::pin::Pin;

use crate::services::housekeeping::HousekeepingService;
use crate::state::AppState;
use crate::utils::cron::Schedule;

type JobFuture = Pin<Box<dyn Future<Output = ()> + Send>>;
type Job = Box<dyn FnOnce() -> JobFuture + Send>;

/// Serial job queue: one consumer executes enqueued jobs back to back.
fn job_queue() -> (std::sync::mpsc::Sender<Job>, std::sync::mpsc::Receiver<Job>) {
    std::sync::mpsc::channel()
}

pub async fn schedule(state: AppState) {
    let (tx, rx) = job_queue();
    // Single consumer: executes job futures one at a time. Each job runs in
    // its own tokio task so a panic or stuck job cannot kill the consumer.
    tokio::spawn(async move {
        loop {
            match rx.recv() {
                Ok(job) => {
                    let handle = tokio::spawn(async move { job().await });
                    if let Err(e) = handle.await {
                        tracing::error!("scheduled job panicked: {e}");
                    }
                }
                Err(_) => return, // sender dropped: server shutting down
            }
        }
    });

    let enqueue = |tx: &std::sync::mpsc::Sender<Job>, job: Job| {
        let _ = tx.send(job);
    };

    // 1. Summary aggregation (daily).
    let agg_state = state.clone();
    let agg_tx = tx.clone();
    spawn_cron(
        "summary aggregation",
        state.config.app.aggregation_cron(),
        move || {
            let (s, t) = (agg_state.clone(), agg_tx.clone());
            enqueue(
                &t,
                Box::new(move || {
                    Box::pin(async move {
                        if let Err(e) = s.aggregation.aggregate_summaries().await {
                            tracing::error!("failed to regenerate summaries: {}", e);
                        }
                    }) as JobFuture
                }),
            )
        },
    );

    // 2. Leaderboard generation (possibly multiple crons, like Go).
    for expr in state.config.app.leaderboard_crons() {
        let lb_state = state.clone();
        let lb_tx = tx.clone();
        spawn_cron("leaderboard generation", expr, move || {
            let (s, t) = (lb_state.clone(), lb_tx.clone());
            enqueue(
                &t,
                Box::new(move || {
                    Box::pin(async move {
                        if !s.config.app.leaderboard_enabled {
                            return;
                        }
                        if let Err(e) = s.leaderboards.generate().await {
                            tracing::error!("failed to generate leaderboard: {}", e);
                        }
                    }) as JobFuture
                }),
            )
        });
    }

    // 3. Data cleanup (retention + inactive users).
    let hk_state = state.clone();
    let hk_tx = tx.clone();
    spawn_cron(
        "data cleanup",
        state.config.app.data_cleanup_time.clone(),
        move || {
            let (s, t) = (hk_state.clone(), hk_tx.clone());
            enqueue(
                &t,
                Box::new(move || {
                    Box::pin(async move {
                        if let Err(e) = HousekeepingService::run_clean_data(&s).await {
                            tracing::error!("data cleanup failed: {}", e);
                        }
                        if let Err(e) = HousekeepingService::run_clean_inactive_users(&s).await {
                            tracing::error!("inactive users cleanup failed: {}", e);
                        }
                    }) as JobFuture
                }),
            )
        },
    );

    // 4. Database vacuum / optimization.
    let vac_state = state.clone();
    let vac_tx = tx.clone();
    spawn_cron(
        "database vacuum",
        state.config.app.optimize_database_time.clone(),
        move || {
            let (s, t) = (vac_state.clone(), vac_tx.clone());
            enqueue(
                &t,
                Box::new(move || {
                    Box::pin(async move {
                        if let Err(e) = HousekeepingService::vacuum(&s).await {
                            tracing::error!("database vacuum failed: {}", e);
                        }
                    }) as JobFuture
                }),
            )
        },
    );

    // 5. Weekly email reports (only sends when mail.enabled = true).
    if state.mail.is_enabled() && !state.config.app.report_time_weekly.trim().is_empty() {
        let rep_state = state.clone();
        let rep_tx = tx.clone();
        spawn_cron(
            "weekly reports",
            state.config.app.report_time_weekly.clone(),
            move || {
                let (s, t) = (rep_state.clone(), rep_tx.clone());
                enqueue(
                    &t,
                    Box::new(move || {
                        Box::pin(async move {
                            if let Err(e) =
                                crate::services::report::ReportService::send_weekly_reports(&s)
                                    .await
                            {
                                tracing::error!("weekly reports failed: {}", e);
                            }
                        }) as JobFuture
                    }),
                )
            },
        );
    }
}

/// Spawns a tokio task for `name` firing on `expr`; at each tick `fire`
/// runs (it enqueues the actual job body onto the serial queue).
fn spawn_cron<F: FnMut() + Send + 'static>(name: &'static str, expr: String, mut fire: F) {
    let schedule = match Schedule::parse(&expr) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("invalid cron expression for {} ({}): {}", name, expr, e);
            return;
        }
    };
    tokio::spawn(async move {
        loop {
            let now = chrono::Utc::now();
            let Some(next) = schedule.next_after(now) else {
                tracing::error!("no upcoming fire time for {} ({}); stopping", name, expr);
                return;
            };
            let wait = (next - now).to_std().unwrap_or_default();
            tokio::time::sleep(wait).await;
            tracing::info!("running scheduled job: {}", name);
            fire();
        }
    });
}
