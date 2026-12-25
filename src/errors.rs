use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("401 unauthorized")]
    Unauthorized,
    #[error("{0}")]
    BadRequest(String),
    #[error("404 not found")]
    NotFound,
    #[error("{0}")]
    Internal(String),
}

/// Mirrors Go `net/http` NotFound: status 404, plain-text content type,
/// and body `404 page not found\n` (plus `X-Content-Type-Options: nosniff`).
pub fn go_not_found_response() -> Response {
    (
        StatusCode::NOT_FOUND,
        [
            (
                axum::http::header::CONTENT_TYPE,
                "text/plain; charset=utf-8",
            ),
            (
                axum::http::header::HeaderName::from_static("x-content-type-options"),
                "nosniff",
            ),
        ],
        "404 page not found\n",
    )
        .into_response()
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Internal(e.to_string())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::Unauthorized => {
                (StatusCode::UNAUTHORIZED, "401 unauthorized").into_response()
            }
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg).into_response(),
            AppError::NotFound => (StatusCode::NOT_FOUND, "404 not found").into_response(),
            AppError::Internal(msg) => {
                tracing::error!("internal error: {}", msg);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "500 internal server error",
                )
                    .into_response()
            }
        }
    }
}
