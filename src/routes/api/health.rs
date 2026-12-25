use axum::Json;
use axum::extract::State;
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use crate::state::AppState;

#[derive(Serialize)]
struct HealthResponse {
    app: i32,
    db: i32,
}

pub async fn get(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let db_status = if crate::db::query("SELECT 1").execute(&state.pool).await.is_ok() {
        1
    } else {
        0
    };

    let wants_json = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.contains("application/json"))
        .unwrap_or(false);

    if wants_json {
        return (
            StatusCode::OK,
            Json(HealthResponse {
                app: 1,
                db: db_status,
            }),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        [(CONTENT_TYPE, "text/plain")],
        format!("app=1\ndb={}", db_status),
    )
        .into_response()
}
