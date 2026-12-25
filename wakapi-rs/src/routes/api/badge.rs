use std::collections::HashMap;

use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::{StatusCode, header::CACHE_CONTROL, header::CONTENT_TYPE};
use axum::response::{IntoResponse, Response};

use crate::errors::AppError;
use crate::middlewares::authenticate::try_optional_user_with_ip;
use crate::models::{Filters, SummaryData, User};
use crate::routes::api::summary::{aliased_total_secs, parse_badge_params};
use crate::state::AppState;
use crate::utils::badge as badge_util;

pub const ERR_TOO_BROAD: &str = "requested time range too broad";
pub const ERR_NOT_SHARED: &str = "user did not opt in to share entity-specific data";

pub fn check_filter_permissions(filters: &Filters, user: &User) -> Result<(), &'static str> {
    let flag = |v: Option<bool>| v.unwrap_or(false);
    if filters.project_exists() && !flag(user.share_projects) {
        return Err(ERR_NOT_SHARED);
    }
    if Filters::exists(&filters.language) && !flag(user.share_languages) {
        return Err(ERR_NOT_SHARED);
    }
    if Filters::exists(&filters.editor) && !flag(user.share_editors) {
        return Err(ERR_NOT_SHARED);
    }
    if Filters::exists(&filters.os) && !flag(user.share_oss) {
        return Err(ERR_NOT_SHARED);
    }
    if Filters::exists(&filters.machine) && !flag(user.share_machines) {
        return Err(ERR_NOT_SHARED);
    }
    if Filters::exists(&filters.label) && !flag(user.share_labels) {
        return Err(ERR_NOT_SHARED);
    }
    if filters.branch_exists() && !flag(user.share_projects) {
        return Err(ERR_NOT_SHARED);
    }
    if Filters::exists(&filters.category) {
        return Err(ERR_NOT_SHARED);
    }
    Ok(())
}

/// FmtWakatimeDuration (helpers/date.go): round to minutes, "%d hrs %d mins".
pub fn fmt_wakatime_duration_secs(total_secs: i64) -> String {
    let rounded_min = (total_secs as f64 / 60.0).round() as i64;
    let h = rounded_min / 60;
    let m = rounded_min % 60;
    format!("{} hrs {} mins", h, m)
}

fn respond_svg(bytes: String) -> Response {
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, "image/svg+xml"),
            (CACHE_CONTROL, "max-age=3600"),
        ],
        Body::from(bytes),
    )
        .into_response()
}

fn forbidden(msg: &str) -> Response {
    (StatusCode::FORBIDDEN, msg.to_string()).into_response()
}

pub async fn badge_svg(
    State(state): State<AppState>,
    Path((user_id, rest)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
    req: Request,
) -> Response {
    // Go optional auth: principal is set only when a valid key is presented.
    let authorized = try_optional_user_with_ip(
        &state,
        req.headers(),
        req.extensions()
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .map(|c| c.0.ip()),
    )
    .await;
    let user = match state.users.get_user_by_id(&user_id).await {
        Ok(Some(u)) => u,
        _ => return (StatusCode::NOT_FOUND, "").into_response(),
    };
    // Go parses params from the full request path (incl. interval/filter segments).
    let full_path = format!("/api/badge/{}/{}", user_id, rest);
    let is_same = authorized
        .as_ref()
        .map(|a| a.id == user.id)
        .unwrap_or(false);
    let (interval, filters) = match parse_badge_params(&full_path, is_same, &user) {
        Ok(v) => v,
        Err(e) => return forbidden(e),
    };
    let total_secs = match aliased_total_secs(&state, &user, &interval, &filters).await {
        Ok(t) => t,
        Err(AppError::Internal(_)) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "500 internal server error".to_string(),
            )
                .into_response();
        }
        Err(e) => return e.into_response(),
    };
    let _data: SummaryData = SummaryData::default();
    let label = query
        .get("label")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| state.public_hostname());
    let mut color = query
        .get("color")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| "2F855A".to_string());
    if !color.starts_with('#') && badge_util::color_scheme(&color).is_none() {
        color = format!("#{}", color);
    }
    let message = fmt_wakatime_duration_secs(total_secs);
    let cache_key = format!("badge:{}:{}:{}:{}", user.id, full_path, label, color);
    static BADGE_CACHE: std::sync::OnceLock<crate::utils::cache::TtlCache<String, String>> =
        std::sync::OnceLock::new();
    let cache = BADGE_CACHE.get_or_init(|| {
        crate::utils::cache::TtlCache::new(std::time::Duration::from_secs(3600))
    });
    let svg = if let Some(cached) = cache.get(&cache_key) {
        cached
    } else {
        let rendered = badge_util::render_bytes(&label, &message, &color);
        cache.insert(cache_key, rendered.clone());
        rendered
    };
    respond_svg(svg)
}

pub async fn badge_shields(
    State(state): State<AppState>,
    Path((user_id, rest)): Path<(String, String)>,
) -> Response {
    let user = match state.users.get_user_by_id(&user_id).await {
        Ok(Some(u)) => u,
        _ => return (StatusCode::NOT_FOUND, "").into_response(),
    };
    let full_path = format!("/api/compat/shields/v1/{}/{}", user_id, rest);
    let (interval, filters) = match parse_badge_params(&full_path, false, &user) {
        Ok(v) => v,
        Err(e) => return forbidden(e),
    };
    let total_secs = match aliased_total_secs(&state, &user, &interval, &filters).await {
        Ok(t) => t,
        Err(AppError::Internal(_)) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "500 internal server error".to_string(),
            )
                .into_response();
        }
        Err(e) => return e.into_response(),
    };
    let vm = serde_json::json!({
        "schemaVersion": 1,
        "label": state.public_hostname(),
        "message": fmt_wakatime_duration_secs(total_secs),
        "color": "2F855A",
    });
    (StatusCode::OK, axum::Json(vm)).into_response()
}
