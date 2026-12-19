use axum::http::header::{HeaderMap, LOCATION};
use axum::http::{header::CONTENT_TYPE, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::errors::go_not_found_response;

/// ponytail: simplified UA classification mirroring mileusna/useragent's OS
/// switch (Desktop/Mobile/Tablet flags). Upgrade by porting that library's
/// token/bot-name tables if exotic UAs matter.
fn is_browser_ua(ua: &str) -> bool {
    let lower = ua.to_lowercase();
    let tablet = ua.contains("iPad") || (ua.contains("Android") && lower.contains("tablet"));
    let desktop = ua.contains("Windows NT")
        || ua.contains("Macintosh")
        || ua.contains("FreeBSD")
        || ua.contains("CrOS")
        || (ua.contains("Linux") && !ua.contains("Android"));
    let mobile = ua.contains("iPhone")
        || ua.contains("Windows Phone OS")
        || ua.contains("BlackBerry")
        || ua.contains("OpenHarmony")
        || (ua.contains("Android") && !tablet);
    desktop || tablet || mobile
}

pub async fn get(headers: HeaderMap) -> Response {
    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    // Go: redirect browser UAs (except WakaTime CLI) to the web UI root.
    if is_browser_ua(ua) && !ua.contains("wakatime") {
        return (
            StatusCode::FOUND,
            [
                (LOCATION, "/"),
                (CONTENT_TYPE, "text/html; charset=utf-8"),
            ],
            "<a href=\"/\">Found</a>.\n\n",
        )
            .into_response();
    }
    go_not_found_response()
}
