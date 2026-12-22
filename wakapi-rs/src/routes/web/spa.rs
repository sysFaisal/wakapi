//! Serves the embedded Vue frontend build (`frontend/dist`) so the whole
//! dashboard ships inside the single `wakapi-rs` binary. The SPA uses hash
//! routing, so only `/` and `/assets/*` are served here; all `/api/*` and
//! Go-parity web routes (`/login`, `/signup`, `/settings`, ...) keep
//! priority because they are registered as concrete routes.

use axum::Router;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use include_dir::{Dir, include_dir};

static DIST: Dir = include_dir!("$OUT_DIR/spa");

pub fn router() -> Router<crate::state::AppState> {
    Router::new()
        .route("/", get(index))
        .route("/assets/{*path}", get(asset))
        .route("/favicon.ico", get(asset_favicon))
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "ico" => "image/x-icon",
        "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

async fn index() -> Response {
    match DIST.get_file("index.html") {
        Some(file) => {
            let mut resp = (StatusCode::OK, file.contents()).into_response();
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            );
            resp.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-cache"),
            );
            resp
        }
        None => (StatusCode::NOT_FOUND, "dist not embedded").into_response(),
    }
}

async fn asset(axum::extract::Path(path): axum::extract::Path<String>) -> Response {
    // Vite emits hashed filenames under assets/.
    match DIST.get_file(format!("assets/{path}")) {
        Some(file) => {
            let mut resp = (StatusCode::OK, file.contents()).into_response();
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static(content_type(&path)),
            );
            // Hashed filenames: safe to cache immutable.
            resp.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            );
            resp
        }
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

async fn asset_favicon() -> Response {
    asset(axum::extract::Path("favicon.ico".to_string())).await
}
