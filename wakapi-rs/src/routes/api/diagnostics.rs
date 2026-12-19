use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header::CONTENT_TYPE, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::models::Diagnostics;
use crate::state::AppState;

pub async fn post(State(state): State<AppState>, body: Bytes) -> Response {
    // Go json.Decoder.Decode reads the first JSON value only and tolerates a
    // JSON null (leaving the zero struct); mirror both traits.
    let mut stream =
        serde_json::Deserializer::from_slice(&body).into_iter::<serde_json::Value>();
    let value = match stream.next() {
        Some(Ok(v)) => v,
        _ => return (StatusCode::BAD_REQUEST, "400 bad request").into_response(),
    };
    let diagnostics: Diagnostics = if value.is_null() {
        Diagnostics::default()
    } else {
        match serde_json::from_value(value) {
            Ok(d) => d,
            Err(_) => return (StatusCode::BAD_REQUEST, "400 bad request").into_response(),
        }
    };

    match state.diagnostics.create(&diagnostics).await {
        Ok(()) => (
            StatusCode::CREATED,
            [(CONTENT_TYPE, "application/json")],
            "{}\n",
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "500 internal server error",
        )
            .into_response(),
    }
}
