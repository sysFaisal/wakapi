pub mod activity;
pub mod auth_api;
pub mod avatar;
pub mod badge;
pub mod captcha;
pub mod compat_extra;
pub mod compat_wakatime;
pub mod diagnostics;
pub mod health;
pub mod heartbeat;
pub mod metrics;
pub mod oidc;
pub mod root;
pub mod settings_api;
pub mod summary;
pub mod webauthn;

use axum::Router;
use axum::routing::{get, post};

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(root::get))
        .route("/health", get(health::get))
        .route("/heartbeat", post(heartbeat::post))
        .route("/heartbeats", post(heartbeat::post))
        .route("/users/{user}/heartbeats", post(heartbeat::post))
        .route("/users/{user}/heartbeats.bulk", post(heartbeat::post))
        .route("/v1/users/{user}/heartbeats", post(heartbeat::post))
        .route("/v1/users/{user}/heartbeats.bulk", post(heartbeat::post))
        .route(
            "/compat/wakatime/v1/users/{user}/heartbeats",
            post(heartbeat::post),
        )
        .route(
            "/compat/wakatime/v1/users/{user}/heartbeats.bulk",
            post(heartbeat::post),
        )
        .route("/plugins/errors", post(diagnostics::post))
        .route("/avatar/{*rest}", get(avatar::get))
        .route("/captcha/{*rest}", get(captcha::get))
        .route("/badge/{user}/{*rest}", get(badge::badge_svg))
        .route(
            "/compat/shields/v1/{user}/{*rest}",
            get(badge::badge_shields),
        )
        .route("/summary", get(summary::get))
        .route("/summary/", get(summary::get))
        // Fase 3.3: WakaTime v1 compat (registered in Go main.go under /api)
        .route(
            "/compat/wakatime/v1/users/{user}",
            get(compat_wakatime::get_user),
        )
        .route(
            "/compat/wakatime/v1/users/{user}/summaries",
            get(compat_wakatime::get_summaries),
        )
        .route(
            "/compat/wakatime/v1/users/{user}/stats/{range}",
            get(compat_wakatime::get_stats),
        )
        .route(
            "/compat/wakatime/v1/users/{user}/stats",
            get(compat_wakatime::get_stats_norange),
        )
        .route(
            "/v1/users/{user}/stats/{range}",
            get(compat_wakatime::get_stats),
        )
        .route(
            "/v1/users/{user}/stats",
            get(compat_wakatime::get_stats_norange),
        )
        .route(
            "/users/{user}/statusbar/{range}",
            get(compat_wakatime::get_statusbar),
        )
        .route(
            "/v1/users/{user}/statusbar/{range}",
            get(compat_wakatime::get_statusbar),
        )
        .route(
            "/compat/wakatime/v1/users/{user}/statusbar/{range}",
            get(compat_wakatime::get_statusbar),
        )
        .route(
            "/compat/wakatime/v1/users/{user}/all_time_since_today",
            get(compat_wakatime::get_all_time),
        )
        // Fase 3.4: WakaTime v1 compat (projects, heartbeats GET, user agents, leaders)
        .route(
            "/compat/wakatime/v1/users/{user}/heartbeats",
            get(compat_extra::get_heartbeats),
        )
        .route(
            "/compat/wakatime/v1/users/{user}/projects",
            get(compat_extra::get_projects),
        )
        .route(
            "/compat/wakatime/v1/users/{user}/projects/{id}",
            get(compat_extra::get_project_one),
        )
        .route(
            "/compat/wakatime/v1/users/{user}/user_agents",
            get(compat_extra::get_user_agents),
        )
        .route(
            "/compat/wakatime/v1/leaders",
            get(compat_extra::get_leaders),
        )
        // Fase 3.5: activity chart + metrics
        .route(
            "/activity/chart/{userWithExt}",
            get(activity::get_activity_chart),
        )
        .route("/metrics", get(metrics::get_metrics))
        .route("/metrics/", get(metrics::get_metrics))
        // JSON auth API for the Vue frontend (frontend/src/api.js)
        .merge(auth_api::router())
        // JSON settings API for SettingsView.vue
        .merge(settings_api::router())
        // OIDC provider discovery API
        .merge(oidc::api_router())
        // WebAuthn / Passkey API
        .merge(webauthn::router())
}

