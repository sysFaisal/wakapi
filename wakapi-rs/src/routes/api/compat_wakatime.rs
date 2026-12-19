//! WakaTime v1 compat handlers (Fase 3.3): users, summaries, stats,
//! statusbar, all_time_since_today. Mirrors Go `routes/compat/wakatime/v1`.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Duration, NaiveDateTime, NaiveTime, SecondsFormat, Utc};

use crate::errors::AppError;
use crate::middlewares::authenticate::{check_effective_user, try_optional_user};
use crate::models::compat_wakatime as vm;
use crate::models::{Filters, User};
use crate::routes::api::badge::check_filter_permissions;
use crate::routes::api::summary::{
    aliased_summary, interval_human_readable, parse_datetime,
    resolve_interval_go, resolve_maximum_range_alias, split_range_by_days_ms, user_tz,
};
use crate::state::AppState;
use crate::utils::UserTz;

fn text_response(status: StatusCode, body: impl Into<String>) -> Response {
    (status, body.into()).into_response()
}

fn internal_error(e: AppError) -> Response {
    match e {
        AppError::Internal(_) => text_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "500 internal server error",
        ),
        other => other.into_response(),
    }
}

/// Effective user for mandatory-auth routes; Err(Response) already has the
/// Go body/status written (401 `401 unauthorized`). Mirrors CheckEffectiveUser.
async fn effective_user(
    state: &AppState,
    headers: &HeaderMap,
    uri: &Uri,
    user_param: &str,
) -> Result<User, Response> {
    check_effective_user(state, headers, uri, user_param).await
}

fn parse_summary_filters(params: &HashMap<String, String>) -> Filters {
    let mut f = Filters::default();
    let get = |name: &str| -> Option<String> {
        params.get(name).filter(|s| !s.is_empty()).cloned()
    };
    if let Some(v) = get("project") {
        f.project.push(v);
    }
    if let Some(v) = get("language") {
        f.language.push(v);
    }
    if let Some(v) = get("editor") {
        f.editor.push(v);
    }
    if let Some(v) = get("machine") {
        f.machine.push(v);
    }
    if let Some(v) = get("operating_system") {
        f.os.push(v);
    }
    if let Some(v) = get("label") {
        f.label.push(v);
    }
    if let Some(v) = get("branch") {
        f.branch.push(v);
    }
    if let Some(v) = get("entity") {
        f.branch.push(v);
    }
    if let Some(v) = get("category") {
        f.category.push(v);
    }
    f
}

// ---------------------------------------------------------------------------
// GET /compat/wakatime/v1/users/{user}
// ---------------------------------------------------------------------------

pub async fn get_user(
    State(state): State<AppState>,
    Path(user_param): Path<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let user = match effective_user(&state, &headers, &uri, &user_param).await {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let template = state.config.app.avatar_url_template.clone();
    let base_path = state.config.server.base_path.clone();
    let public_url = state.config.public_url();
    let mut view = vm::UserView::new_from_user(&user, &template, &public_url, &base_path);
    match state.heartbeats.get_latest_by_user(&user.id).await {
        Ok(Some(hb)) => {
            view = view.with_latest_heartbeat(&hb);
        }
        Ok(None) => {
            // Go: repository returns zero Heartbeat without error, so
            // WithLatestHeartbeat(zero) is applied: last_heartbeat_at stays
            // zero time ("0001-01-01T00:00:00Z"), project/editor empty.
        }
        Err(e) => {
            tracing::error!("get latest heartbeat: {}", e);
        }
    }
    Json(serde_json::json!({ "data": view })).into_response()
}

// ---------------------------------------------------------------------------
// GET /compat/wakatime/v1/users/{user}/summaries
// ---------------------------------------------------------------------------

pub async fn get_summaries(
    State(state): State<AppState>,
    Path(user_param): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let user = match effective_user(&state, &headers, &uri, &user_param).await {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let range_param = params.get("range").cloned().unwrap_or_default();
    let start_param = params.get("start").cloned().unwrap_or_default();
    let end_param = params.get("end").cloned().unwrap_or_default();
    let tz_param = params.get("timezone").cloned().unwrap_or_default();

    let mut tz = user_tz(&user);
    let start_of_week = user.start_of_week_day();
    if !tz_param.is_empty() {
        // Go: time.LoadLocation error -> keep user TZ.
        if let Ok(loaded) = tz_param.parse::<chrono_tz::Tz>() {
            tz = UserTz::Named(loaded);
        }
    }

    let (start_dt, end_dt) = if !range_param.is_empty() {
        match resolve_interval_go(&range_param, &tz, start_of_week) {
            Some(v) => v,
            None => {
                return text_response(
                    StatusCode::BAD_REQUEST,
                    "invalid 'range' parameter",
                )
            }
        }
    } else if !start_param.is_empty()
        && start_param == end_param
        && resolve_interval_go(&start_param, &tz, start_of_week).is_some()
    {
        resolve_interval_go(&start_param, &tz, start_of_week).unwrap()
    } else {
        let start_s = start_param.replacen(' ', "+", 1);
        let start = match parse_datetime(&start_s, &tz) {
            Some(v) => v,
            None => {
                return text_response(
                    StatusCode::BAD_REQUEST,
                    "missing required 'start' parameter",
                )
            }
        };
        let end_s = end_param.replacen(' ', "+", 1);
        let end = match parse_datetime(&end_s, &tz) {
            Some(v) => v,
            None => {
                return text_response(
                    StatusCode::BAD_REQUEST,
                    "missing required 'end' parameter",
                )
            }
        };
        (start, end)
    };

    // end inclusive: EndOfDay(end)
    let end_dt = end_of_day_dt(end_dt, &tz);
    if !(end_dt > start_dt) {
        return text_response(
            StatusCode::BAD_REQUEST,
            "'end' date must be after 'start' date",
        );
    }

    let filters = parse_summary_filters(&params);
    let intervals = split_range_by_days_ms(
        start_dt.timestamp_millis(),
        end_dt.timestamp_millis(),
        &tz,
    );

    let mut summaries = Vec::with_capacity(intervals.len());
    for (i_from, i_to) in &intervals {
        let mut data = match aliased_summary(&state, &user, *i_from, *i_to, &filters, false).await {
            Ok(d) => d,
            Err(e) => return internal_error(e),
        };
        // Go overrides From/To with the requested interval (to minus 1s).
        data.from_ms = *i_from;
        data.to_ms = *i_to - 1_000;
        summaries.push(data);
    }

    let has_details = filters.is_project_details();
    let view = vm::new_summaries_from(&summaries, &tz, has_details);
    Json(view).into_response()
}

fn end_of_day_dt(dt: DateTime<chrono::FixedOffset>, tz: &UserTz) -> DateTime<chrono::FixedOffset> {
    // Go datetime.EndOfDay: 23:59:59.999999999 of the same day in dt's zone.
    let date = dt.date_naive();
    let naive = NaiveDateTime::new(date, NaiveTime::from_hms_opt(23, 59, 59).unwrap());
    tz.from_local(naive)
        .map(|d| d + Duration::milliseconds(999))
        .unwrap_or(dt)
}

// ---------------------------------------------------------------------------
// GET [/v1|/compat/wakatime/v1]/users/{user}/stats[/{range}]
// ---------------------------------------------------------------------------

/// Stats without a range segment (Go registers both forms).
pub async fn get_stats_norange(
    State(state): State<AppState>,
    Path(user_param): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    get_stats(
        State(state),
        Path((user_param, None)),
        Query(params),
        headers,
        uri,
    )
    .await
}

pub async fn get_stats(
    State(state): State<AppState>,
    Path((user_param, range_param)): Path<(String, Option<String>)>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let authorized = try_optional_user(&state, &headers)
        .await
        .or_else(|| {
            // query api_key fallback (Go api-key query modality)
            None
        });
    let authorized = match authorized {
        Some(u) => Some(u),
        None => {
            // check_effective-style query fallback
            // uri from extractor
            let query_key = uri
                .query()
                .and_then(|q| {
                    q.split('&').find_map(|pair| pair.strip_prefix("api_key="))
                })
                .map(|v| v.replace("%20", " ").replace("%2B", "+"));
            match query_key {
                Some(k) if !k.is_empty() => {
                    state.users.get_user_by_key(&k, false).await.ok()
                }
                _ => None,
            }
        }
    };

    let mut user_param = user_param.clone();
    if let Some(auth) = &authorized {
        if user_param == "current" {
            user_param = auth.id.clone();
        }
    }

    let requested_user = match state.users.get_user_by_id(&user_param).await {
        Ok(Some(u)) => u,
        _ => return text_response(StatusCode::NOT_FOUND, "user not found"),
    };

    let mut range_param = range_param.unwrap_or_default();
    if range_param.is_empty() {
        let share_days = requested_user.share_data_max_days.unwrap_or(0);
        range_param = resolve_maximum_range_alias(share_days)
            .unwrap_or("last_7_days")
            .to_string();
    }

    let tz = user_tz(&requested_user);
    let (range_from, range_to) = match resolve_interval_go(
        &range_param,
        &tz,
        requested_user.start_of_week_day(),
    ) {
        Some(v) => v,
        None => return text_response(StatusCode::BAD_REQUEST, "invalid range"),
    };

    let is_same = authorized
        .as_ref()
        .map(|a| a.id == requested_user.id)
        .unwrap_or(false);
    let share_days = requested_user.share_data_max_days.unwrap_or(0);
    // Go: minStart = rangeTo.AddDate(0, 0, -ShareDataMaxDays)
    let min_start_ms = range_to.timestamp_millis() - share_days * 86_400_000;
    if !is_same && share_days >= 0 && range_from.timestamp_millis() < min_start_ms {
        return text_response(
            StatusCode::FORBIDDEN,
            "requested time range too broad",
        );
    }

    let filters = parse_summary_filters(&params);
    if !is_same {
        if let Err(e) = check_filter_permissions(&filters, &requested_user) {
            return text_response(StatusCode::FORBIDDEN, e);
        }
    }

    let summary = match aliased_summary(
        &state,
        &requested_user,
        range_from.timestamp_millis(),
        range_to.timestamp_millis(),
        &filters,
        false,
    )
    .await
    {
        Ok(s) => s,
        Err(e) => return internal_error(e),
    };
    if summary.user_id != requested_user.id {
        return text_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "mismatch between requested user and summary owner",
        );
    }

    let mut data = vm::new_stats_from(&summary, &requested_user);
    let canonical = crate::routes::api::summary::canonical_interval_key_strict(&range_param)
        .unwrap_or(range_param.as_str());
    data.range = range_param.clone();
    data.human_readable_range = interval_human_readable(canonical).to_string();
    data.is_coding_activity_visible = share_days != 0;
    data.is_other_usage_visible = any_data_shared(&requested_user);

    if !is_same {
        let flag = |v: Option<bool>| v.unwrap_or(false);
        if !flag(requested_user.share_editors) {
            data.editors.clear();
        }
        if !flag(requested_user.share_languages) {
            data.languages.clear();
        }
        if !flag(requested_user.share_projects) {
            data.projects.clear();
            data.branches = None;
        }
        if !flag(requested_user.share_oss) {
            data.operating_systems.clear();
        }
        if !flag(requested_user.share_machines) {
            data.machines.clear();
        }
        if !any_data_shared(&requested_user) {
            data.categories.clear();
        }
    }

    Json(serde_json::json!({ "data": data })).into_response()
}

fn any_data_shared(user: &User) -> bool {
    let flag = |v: Option<bool>| v.unwrap_or(false);
    user.share_data_max_days.unwrap_or(0) != 0
        && (flag(user.share_editors)
            || flag(user.share_languages)
            || flag(user.share_projects)
            || flag(user.share_oss)
            || flag(user.share_machines)
            || flag(user.share_labels))
}

// ---------------------------------------------------------------------------
// GET [/users|/v1/users|/compat/wakatime/v1/users]/{user}/statusbar/{range}
// ---------------------------------------------------------------------------

pub async fn get_statusbar(
    State(state): State<AppState>,
    Path((user_param, range_param)): Path<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let user = match effective_user(&state, &headers, &uri, &user_param).await {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let range_param = if range_param.is_empty() {
        "today".to_string()
    } else {
        range_param
    };
    let tz = user_tz(&user);
    let (range_from, range_to) = match resolve_interval_go(
        &range_param,
        &tz,
        user.start_of_week_day(),
    ) {
        Some(v) => v,
        None => return text_response(StatusCode::BAD_REQUEST, "invalid range"),
    };

    let empty = Filters::default();
    let summary = match aliased_summary(
        &state,
        &user,
        range_from.timestamp_millis(),
        range_to.timestamp_millis(),
        &empty,
        false,
    )
    .await
    {
        Ok(s) => s,
        Err(e) => return internal_error(e),
    };

    // Go statusbar embeds SummariesData by value, so its custom MarshalJSON
    // (pointer receiver) is bypassed and nil branches/entities emit as null.
    let first = vm::summaries_data_from(&summary, &tz, false, true);
    Json(serde_json::json!({
        "cached_at": chrono::Utc::now().to_rfc3339_opts(SecondsFormat::AutoSi, true),
        "data": first,
    }))
    .into_response()
}

// ---------------------------------------------------------------------------
// GET /compat/wakatime/v1/users/{user}/all_time_since_today
// ---------------------------------------------------------------------------

pub async fn get_all_time(
    State(state): State<AppState>,
    Path(user_param): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let user = match effective_user(&state, &headers, &uri, &user_param).await {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let filters = parse_summary_filters(&params);
    let select_only = filters.count_distinct_types() <= 1;

    let now_ms = Utc::now().timestamp_millis();
    let summary = match aliased_summary(&state, &user, 0, now_ms, &filters, select_only).await {
        Ok(s) => s,
        Err(e) => return internal_error(e),
    };

    let data = vm::new_all_time_from(&summary, &user);
    Json(serde_json::json!({ "data": data })).into_response()
}
