//! Serves the Vue frontend build from the filesystem (`frontend/dist`) so the
//! frontend can be rebuilt and swapped without recompiling the Rust binary.
//! The SPA uses hash routing, so only `/` and the static asset folders are
//! served here; all `/api/*` and Go-parity web routes (`/login`, `/signup`,
//! `/settings`, ...) keep priority because they are registered as concrete
//! routes.
//!
//! The dist root is resolved from `server.frontend_dir` (default
//! `frontend/dist`) relative to the working directory, falling back to the
//! directory containing the binary.

use std::path::PathBuf;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::state::AppState;

pub fn router() -> Router<crate::state::AppState> {
    Router::new()
        .route("/", get(index))
        .route("/assets/{*path}", get(asset))
        .route("/fonts/{*path}", get(static_file))
        .route("/favicon.ico", get(favicon))
}

/// Resolve the frontend dist directory: an absolute configured path is used
/// as-is; a relative path is tried against the working directory and then the
/// executable's directory.
fn resolve_root(state: &AppState) -> PathBuf {
    let configured = state
        .config
        .server
        .frontend_dir
        .trim()
        .to_string();
    if !configured.is_empty() {
        let p = PathBuf::from(&configured);
        if p.is_absolute() {
            return p;
        }
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let candidate = cwd.join(&configured);
        if candidate.is_dir() {
            return candidate;
        }
    }
    // Fallback: <exe_dir>/frontend/dist
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.to_path_buf()))
        .map(|d| d.join("frontend").join("dist"))
        .unwrap_or_else(|| PathBuf::from("frontend").join("dist"))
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

/// Reject traversal and absolute components in static asset paths.
fn safe_rel_path(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    for seg in path.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.contains('\\') {
            return None;
        }
    }
    Some(path.to_string())
}

async fn serve_rel(state: &AppState, rel: &str, cache: &'static str) -> Response {
    let Some(rel) = safe_rel_path(rel) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let root = resolve_root(state);
    let full = root.join(&rel);
    match tokio::fs::read(&full).await {
        Ok(bytes) => {
            let mut resp = (StatusCode::OK, bytes).into_response();
            let headers = resp.headers_mut();
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static(content_type(&rel)),
            );
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
            resp
        }
        Err(_) => {
            if rel == "index.html" {
                // A friendly hint when the frontend has not been built yet.
                let body = "<!doctype html><html><body>\
                    <h1>wakapi-rs: frontend not built</h1>\
                    <p>Run <code>cd frontend &amp;&amp; npm install &amp;&amp; npm run build</code> \
                    (output: <code>frontend/dist</code>), or set <code>server.frontend_dir</code>.</p>\
                    </body></html>";
                let mut resp = (StatusCode::NOT_FOUND, body).into_response();
                resp.headers_mut().insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("text/html; charset=utf-8"),
                );
                return resp;
            }
            (StatusCode::NOT_FOUND, "not found").into_response()
        }
    }
}

async fn favicon(State(state): State<AppState>) -> Response {
    serve_rel(&state, "favicon.ico", "public, max-age=86400").await
}

async fn index(State(state): State<AppState>) -> Response {
    serve_rel(&state, "index.html", "no-cache").await
}

async fn asset(State(state): State<AppState>, Path(path): Path<String>) -> Response {
    // Vite emits hashed filenames under assets/ and copies public/ (fonts)
    // to the dist root; both are immutable caches.
    serve_rel(&state, &format!("assets/{path}"), "public, max-age=31536000, immutable").await
}

async fn static_file(State(state): State<AppState>, Path(path): Path<String>) -> Response {
    serve_rel(&state, &format!("fonts/{path}"), "public, max-age=31536000, immutable").await
}
