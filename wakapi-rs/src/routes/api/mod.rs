pub mod health;
pub mod heartbeat;
pub mod summary;

use axum::routing::{get, post};
use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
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
        .route("/summary", get(summary::get))
        .route("/summary/", get(summary::get))
}
