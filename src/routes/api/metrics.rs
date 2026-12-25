//! Fase 3.5: Prometheus metrics (Go `routes/api/metrics.go`). Route exists
//! only when `security.expose_metrics=true`; otherwise Go chi 404s.

use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header::CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use chrono::{Duration as ChronoDuration, Utc};

use crate::errors::go_not_found_response;
use crate::middlewares::authenticate::{PeerIp, try_optional_user_with_ip};
use crate::models::{
    SUMMARY_CATEGORY, SUMMARY_EDITOR, SUMMARY_LABEL, SUMMARY_LANGUAGE, SUMMARY_MACHINE, SUMMARY_OS,
    SUMMARY_PROJECT, User,
};
use crate::routes::api::summary::{aliased_summary, resolve_interval_go, user_tz};
use crate::state::AppState;

const PREFIX: &str = "wakatime";

struct Metric {
    name: String,
    value: i64,
    desc: &'static str,
    kind: &'static str, // "gauge" | "counter"
    labels: Vec<(String, String)>,
}

impl Metric {
    fn gauge(name: &str, desc: &'static str, value: i64) -> Self {
        Self {
            name: name.to_string(),
            value,
            desc,
            kind: "gauge",
            labels: Vec::new(),
        }
    }
    fn gauge_labeled(
        name: &str,
        desc: &'static str,
        value: i64,
        labels: Vec<(String, String)>,
    ) -> Self {
        Self {
            name: name.to_string(),
            value,
            desc,
            kind: "gauge",
            labels,
        }
    }
    fn counter(name: &str, desc: &'static str, value: i64) -> Self {
        Self {
            name: name.to_string(),
            value,
            desc,
            kind: "counter",
            labels: Vec::new(),
        }
    }
    fn counter_labeled(
        name: &str,
        desc: &'static str,
        value: i64,
        labels: Vec<(String, String)>,
    ) -> Self {
        Self {
            name: name.to_string(),
            value,
            desc,
            kind: "counter",
            labels,
        }
    }
}

fn print_metrics(mut metrics: Vec<Metric>) -> String {
    // Go: sort.Sort(metrics) by Key() (unstable sort by name only).
    metrics.sort_by(|a, b| a.name.cmp(&b.name));
    let mut out = String::new();
    let mut printed: Vec<&str> = Vec::new();
    for m in &metrics {
        if !printed.contains(&m.name.as_str()) {
            out.push_str(&format!(
                "# HELP {} {}\n# TYPE {} {}\n",
                m.name, m.desc, m.name, m.kind
            ));
            printed.push(m.name.as_str());
        }
        let labels = if m.labels.is_empty() {
            String::new()
        } else {
            let inner = m
                .labels
                .iter()
                .map(|(k, v)| format!("{}=\"{}\"", k, v))
                .collect::<Vec<_>>()
                .join(",");
            format!("{{{}}}", inner)
        };
        out.push_str(&format!("{}{} {}\n", m.name, labels, m.value));
    }
    out
}

const DESC_HEARTBEATS: &str = "Total number of tracked heartbeats.";
const DESC_ALL_TIME: &str = "Total seconds (all time).";
const DESC_TOTAL: &str = "Total seconds.";
const DESC_EDITORS: &str = "Total seconds for each editor.";
const DESC_PROJECTS: &str = "Total seconds for each project.";
const DESC_LANGUAGES: &str = "Total seconds for each language.";
const DESC_OPERATING_SYSTEMS: &str = "Total seconds for each operating system.";
const DESC_MACHINES: &str = "Total seconds for each machine.";
const DESC_LABELS: &str = "Total seconds for each project label.";
const DESC_CATEGORIES: &str = "Total seconds for each category.";
const DESC_RANK: &str = "User's current rank in the public leaderboard.";
const DESC_ADMIN_TOTAL_TIME: &str = "Total seconds (all users, all time).";
const DESC_ADMIN_TOTAL_HEARTBEATS: &str =
    "Total number of tracked heartbeats (all users, all time)";
const DESC_ADMIN_USER_HEARTBEATS: &str = "Total number of tracked heartbeats by user (all time).";
const DESC_ADMIN_USER_TIME: &str =
    "Total tracked activity in seconds (all time) (active users only).";
const DESC_ADMIN_TOTAL_USERS: &str = "Total number of registered users.";
const DESC_ADMIN_ACTIVE_USERS: &str = "Number of active users.";
const DESC_JOB_QUEUE_ENQUEUED: &str = "Number of jobs currently enqueued";
const DESC_JOB_QUEUE_TOTAL_FINISHED: &str = "Total number of processed jobs";
const DESC_MEM_ALLOC: &str = "Total number of bytes currently allocated for heap";
const DESC_MEM_SYS: &str = "Total number of bytes currently obtained from the OS";
const DESC_MEM_HEAP_SYS: &str = "Total number of bytes currently obtained from the OS for heap";
const DESC_MEM_HEAP_IDLE: &str = "Total number of bytes currently allocated for heap but unused";
const DESC_MEM_HEAP_RELEASED: &str =
    "Total number of idling heap memory in bytes released back to the OD";
const DESC_MEM_HEAP_INUSE: &str = "Total number of bytes currently allocated and used for heap";
const DESC_MEM_STACK_SYS: &str = "Total number of bytes currently obtained from the OS for stack";
const DESC_MEM_STACK_INUSE: &str = "Total number of bytes currently allocated and used for stack";
const DESC_PAUSED_TOTAL: &str = "Total cumulative nanoseconds stop-the-world pause time due to GC";
const DESC_NUM_GC_TOTAL: &str = "Total cumulative number of GC cycles";
const DESC_GOROUTINES: &str = "Total number of currently running goroutines";
const DESC_DATABASE_SIZE: &str = "Total database size in bytes";
const KEY_LATEST_TOTAL_TIME: &str = "latest_total_time";

const QUEUE_NAMES: &[&str] = &[
    "wakapi.default",
    "wakapi.processing",
    "wakapi.processing_2",
    "wakapi.reports",
    "wakapi.mail",
    "wakapi.imports",
    "wakapi.housekeeping",
];

fn err500() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "500 internal server error",
    )
        .into_response()
}

async fn user_metrics(state: &AppState, user: &User) -> Result<Vec<Metric>, String> {
    let now_ms = Utc::now().timestamp_millis();
    // Go: Aliased(time.Time{}, time.Now(), user, Retrieve, nil, nil, false)
    let summary_all = aliased_summary(
        state,
        user,
        0,
        now_ms,
        &crate::models::Filters::default(),
        false,
    )
    .await
    .map_err(|e| e.to_string())?;
    let cumulative = summary_all.total_time();

    let tz = user_tz(user);
    let (today_from, today_to) = resolve_interval_go("today", &tz, user.start_of_week_day())
        .ok_or_else(|| "invalid interval".to_string())?;
    let summary_today = aliased_summary(
        state,
        user,
        today_from.timestamp_millis(),
        today_to.timestamp_millis(),
        &crate::models::Filters::default(),
        false,
    )
    .await
    .map_err(|e| e.to_string())?;

    let heartbeat_count = state
        .heartbeats
        .count_by_user(&user.id)
        .await
        .map_err(|e| e.to_string())?;

    let mut rank: i64 = 0;
    if state.config.app.leaderboard_enabled {
        let scope = state.config.app.leaderboard_scope.clone();
        let intervals = match crate::routes::api::summary::canonical_interval_key_strict(&scope) {
            Some(c) => vec![c.to_string()],
            None => vec![scope],
        };
        let rows = state
            .leaderboards
            .get_by_user_and_interval(&user.id, &intervals, None)
            .await
            .map_err(|e| e.to_string())?;
        if !rows.is_empty() {
            rank = rows[0].rank;
        }
    }

    let mut metrics = vec![
        Metric::gauge(
            &format!("{}_cumulative_seconds_total", PREFIX),
            DESC_ALL_TIME,
            cumulative,
        ),
        Metric::gauge(
            &format!("{}_seconds_total", PREFIX),
            DESC_TOTAL,
            summary_today.total_time(),
        ),
        Metric::gauge(
            &format!("{}_heartbeats_total", PREFIX),
            DESC_HEARTBEATS,
            heartbeat_count,
        ),
    ];

    let dims: [(u8, &str, &str); 7] = [
        (SUMMARY_PROJECT, "project_seconds_total", DESC_PROJECTS),
        (SUMMARY_LANGUAGE, "language_seconds_total", DESC_LANGUAGES),
        (SUMMARY_EDITOR, "editor_seconds_total", DESC_EDITORS),
        (
            SUMMARY_OS,
            "operating_system_seconds_total",
            DESC_OPERATING_SYSTEMS,
        ),
        (SUMMARY_MACHINE, "machine_seconds_total", DESC_MACHINES),
        (SUMMARY_LABEL, "label_seconds_total", DESC_LABELS),
        (SUMMARY_CATEGORY, "category_seconds_total", DESC_CATEGORIES),
    ];
    for (t, suffix, desc) in dims {
        for item in summary_today.get_by_type(t) {
            metrics.push(Metric::gauge_labeled(
                &format!("{}_{}", PREFIX, suffix),
                desc,
                summary_today.total_time_by_key(t, &item.key),
                vec![("name".to_string(), item.key.clone())],
            ));
        }
    }

    metrics.push(Metric::gauge(&format!("{}_rank", PREFIX), DESC_RANK, rank));

    // Runtime metrics: ponytail — Go runtime values (goroutines/mem/GC) are
    // process-specific; emit 0 until a Rust runtime source is wired.
    metrics.push(Metric::gauge(
        &format!("{}_goroutines_total", PREFIX),
        DESC_GOROUTINES,
        0,
    ));
    metrics.push(Metric::gauge(
        &format!("{}_mem_alloc", PREFIX),
        DESC_MEM_ALLOC,
        0,
    ));
    metrics.push(Metric::gauge(
        &format!("{}_mem_sys", PREFIX),
        DESC_MEM_SYS,
        0,
    ));
    metrics.push(Metric::gauge(
        &format!("{}_mem_heap_sys", PREFIX),
        DESC_MEM_HEAP_SYS,
        0,
    ));
    metrics.push(Metric::gauge(
        &format!("{}_mem_heap_idle", PREFIX),
        DESC_MEM_HEAP_IDLE,
        0,
    ));
    metrics.push(Metric::gauge(
        &format!("{}_mem_heap_released", PREFIX),
        DESC_MEM_HEAP_RELEASED,
        0,
    ));
    metrics.push(Metric::gauge(
        &format!("{}_mem_heap_inuse", PREFIX),
        DESC_MEM_HEAP_INUSE,
        0,
    ));
    metrics.push(Metric::gauge(
        &format!("{}_mem_stack_sys", PREFIX),
        DESC_MEM_STACK_SYS,
        0,
    ));
    metrics.push(Metric::gauge(
        &format!("{}_mem_stack_inuse", PREFIX),
        DESC_MEM_STACK_INUSE,
        0,
    ));
    metrics.push(Metric::counter(
        &format!("{}_paused_total", PREFIX),
        DESC_PAUSED_TOTAL,
        0,
    ));
    metrics.push(Metric::counter(
        &format!("{}_num_gc_total", PREFIX),
        DESC_NUM_GC_TOTAL,
        0,
    ));

    let db_size = match state.metrics.get_database_size().await {
        Ok(n) => n,
        Err(_) => 0,
    };
    metrics.push(Metric::gauge(
        &format!("{}_db_total_bytes", PREFIX),
        DESC_DATABASE_SIZE,
        db_size,
    ));

    // Job queues: ponytail — Rust has no Go job queues; emit the 7 known
    // queues with 0 counts until a queue runtime exists.
    for q in QUEUE_NAMES {
        metrics.push(Metric::gauge_labeled(
            &format!("{}_queue_jobs_enqueued", PREFIX),
            DESC_JOB_QUEUE_ENQUEUED,
            0,
            vec![("queue".to_string(), q.to_string())],
        ));
        metrics.push(Metric::counter_labeled(
            &format!("{}_queue_jobs_total_finished", PREFIX),
            DESC_JOB_QUEUE_TOTAL_FINISHED,
            0,
            vec![("queue".to_string(), q.to_string())],
        ));
    }

    Ok(metrics)
}

async fn admin_metrics(state: &AppState, user: &User) -> Result<Vec<Metric>, String> {
    if !user.is_admin.unwrap_or(false) {
        return Err("unauthorized".to_string());
    }

    let mut total_seconds: i64 = 0;
    if let Ok(Some(kv)) = state.key_values.get_string(KEY_LATEST_TOTAL_TIME).await {
        if let Some(v) = kv.value.as_deref().filter(|s| !s.is_empty()) {
            if let Ok(ms) = crate::utils::parse_go_duration_ms(v) {
                total_seconds = ms / 1000;
            }
        }
    }

    let total_users = state.users.count().await.unwrap_or(0);
    let total_heartbeats = state.heartbeats.count().await.unwrap_or(0);

    let active_users = state
        .users
        .get_active(state.config.app.inactive_days)
        .await
        .map_err(|e| e.to_string())?;

    let mut metrics = vec![
        Metric::gauge(
            &format!("{}_admin_seconds_total", PREFIX),
            DESC_ADMIN_TOTAL_TIME,
            total_seconds,
        ),
        Metric::gauge(
            &format!("{}_admin_heartbeats_total", PREFIX),
            DESC_ADMIN_TOTAL_HEARTBEATS,
            total_heartbeats,
        ),
        Metric::gauge(
            &format!("{}_admin_users_total", PREFIX),
            DESC_ADMIN_TOTAL_USERS,
            total_users,
        ),
        Metric::gauge(
            &format!("{}_admin_users_active_total", PREFIX),
            DESC_ADMIN_ACTIVE_USERS,
            active_users.len() as i64,
        ),
    ];

    let active_ids: Vec<String> = active_users.iter().map(|u| u.id.clone()).collect();
    let user_counts = state
        .heartbeats
        .count_by_users(&active_ids)
        .await
        .map_err(|e| e.to_string())?;
    for (uid, cnt) in user_counts {
        metrics.push(Metric::gauge_labeled(
            &format!("{}_admin_user_heartbeats_total", PREFIX),
            DESC_ADMIN_USER_HEARTBEATS,
            cnt,
            vec![("user".to_string(), uid)],
        ));
    }

    // Go: ResolveIntervalTZ(IntervalAny, time.Local, Monday) then
    // to = to.Truncate(time.Hour); Aliased(from, to, activeUser, ...).
    let local_tz = crate::utils::UserTz::Local;
    let (from_dt, to_dt) = resolve_interval_go("any", &local_tz, 1)
        .ok_or_else(|| "invalid any interval".to_string())?;
    let to_ms = (to_dt.timestamp_millis() / 3_600_000) * 3_600_000;
    for u in &active_users {
        match aliased_summary(
            state,
            u,
            from_dt.timestamp_millis(),
            to_ms,
            &crate::models::Filters::default(),
            false,
        )
        .await
        {
            Ok(summary) => {
                metrics.push(Metric::gauge_labeled(
                    &format!("{}_admin_user_time_seconds_total", PREFIX),
                    DESC_ADMIN_USER_TIME,
                    summary.total_time(),
                    vec![("user".to_string(), u.id.clone())],
                ));
            }
            Err(_) => {
                // Go logs and skips this user.
                continue;
            }
        }
    }

    Ok(metrics)
}

pub async fn get_metrics(
    State(state): State<AppState>,
    Query(_params): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
    uri: axum::http::Uri,
    peer: PeerIp,
) -> Response {
    if !state.config.security.expose_metrics {
        return go_not_found_response();
    }
    // Go middleware is non-optional: no principal -> 401 (also covers ?api_key=).
    let principal = match try_optional_user_with_ip(&state, &headers, peer.0).await {
        Some(u) => Some(u),
        None => {
            let key = uri.query().and_then(|q| {
                q.split('&')
                    .find_map(|pair| pair.strip_prefix("api_key="))
                    .map(|v| v.to_string())
            });
            match key {
                Some(k) if !k.is_empty() => state.users.get_user_by_key(&k, false).await.ok(),
                _ => None,
            }
        }
    };
    let Some(user) = principal else {
        return (StatusCode::UNAUTHORIZED, "401 unauthorized").into_response();
    };

    let mut metrics = match user_metrics(&state, &user).await {
        Ok(m) => m,
        Err(_) => return err500(),
    };
    if user.is_admin.unwrap_or(false) {
        match admin_metrics(&state, &user).await {
            Ok(m) => metrics.extend(m),
            Err(_) => return err500(),
        }
    }

    let body = print_metrics(metrics);
    (
        StatusCode::OK,
        [(CONTENT_TYPE, "text/plain; charset=utf-8")],
        Body::from(body),
    )
        .into_response()
}

#[allow(dead_code)]
fn _unused(_d: ChronoDuration) {}
