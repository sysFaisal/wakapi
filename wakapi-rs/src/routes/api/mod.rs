pub mod avatar;
pub mod badge;
pub mod diagnostics;
pub mod health;
pub mod heartbeat;
pub mod root;
pub mod summary;

use axum::routing::{get, post};
use axum::Router;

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
        .route("/badge/{user}/{*rest}", get(badge::badge_svg))
        .route(
            "/compat/shields/v1/{user}/{*rest}",
            get(badge::badge_shields),
        )
        .route("/summary", get(summary::get))
        .route("/summary/", get(summary::get))
}
