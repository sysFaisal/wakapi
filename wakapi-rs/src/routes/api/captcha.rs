//! Go `routes/api/captcha.go`: `GET /api/captcha/{id}.png` served by
//! `captcha.Server(240, 80)`.
//!
//! Go's handler sets the cache headers first, ignores the image error from an
//! unknown id and then serves the (empty) buffer with `net/http.ServeContent`,
//! so a missing id yields `200 image/png`, `Content-Length: 0`,
//! `Accept-Ranges: bytes`. Other extensions are not routed at all (Go only
//! registers `{id}.png`), hence the plain 404.

use std::collections::HashMap;

use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::http::header::{ACCEPT_RANGES, CACHE_CONTROL, CONTENT_TYPE, EXPIRES, PRAGMA};
use axum::response::{IntoResponse, Response};

use crate::errors::go_not_found_response;
use crate::utils::captcha;

pub async fn get(
    Path(rest): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let id = match rest.strip_suffix(".png") {
        Some(id) if !id.is_empty() && !id.contains('/') => id,
        _ => return go_not_found_response(),
    };

    if let Some(reload) = query.get("reload").filter(|v| !v.is_empty()) {
        let _ = reload;
        let _ = captcha::reload(id);
    }

    let body = captcha::render_png(id).unwrap_or_default();
    (
        StatusCode::OK,
        [
            (CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (PRAGMA, "no-cache"),
            (EXPIRES, "0"),
            (CONTENT_TYPE, "image/png"),
            (ACCEPT_RANGES, "bytes"),
        ],
        body,
    )
        .into_response()
}
