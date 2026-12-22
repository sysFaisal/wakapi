//! WakaTime v1 compat handlers (Fase 3.4): projects, heartbeats GET,
//! user_agents, leaders. Mirrors Go `routes/compat/wakatime/v1`.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Duration, NaiveDateTime, NaiveTime, Utc};

use crate::errors::AppError;
use crate::middlewares::authenticate::{PeerIp, check_effective_user, try_optional_user_with_ip};
use crate::models::compat_wakatime as vm;
use crate::models::{LeaderboardItemRanked, SUMMARY_LANGUAGE, SUMMARY_PROJECT, User};
use crate::routes::api::badge::fmt_wakatime_duration_secs;
use crate::routes::api::summary::{
    canonical_interval_key_strict, fmt_time_ms, interval_human_readable, parse_datetime,
    resolve_interval_go, split_range_by_days_ms, user_tz,
};
use crate::state::AppState;
use crate::utils::UserTz;

fn text_response(status: StatusCode, body: impl Into<String>) -> Response {
    (status, body.into()).into_response()
}

/// Effective user for mandatory-auth routes (Go CheckEffectiveUser).
async fn effective_user(
    state: &AppState,
    headers: &HeaderMap,
    uri: &Uri,
    user_param: &str,
    remote_ip: Option<std::net::IpAddr>,
) -> Result<User, Response> {
    check_effective_user(state, headers, uri, user_param, remote_ip).await
}

fn err500_something_wrong() -> Response {
    text_response(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong")
}

fn err_internal() -> Response {
    text_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "500 internal server error",
    )
}

// ---------------------------------------------------------------------------
// GET /compat/wakatime/v1/users/{user}/projects[/{id}]
// ---------------------------------------------------------------------------

struct RawProjectStat {
    project: String,
    first_ms: i64,
    last_ms: i64,
    count: i64,
    top_language: String,
}

/// Mirrors Go ProjectService.GetUserProjectStats (no cache): raw per-project
/// stats merged through project aliases, sorted by Last desc.
async fn load_user_project_stats(
    state: &AppState,
    user: &User,
    from_ms: i64,
    to_ms: i64,
) -> Result<Vec<RawProjectStat>, AppError> {
    let rows = state
        .heartbeats
        .repo()
        .get_user_project_stats(&user.id, from_ms, to_ms)
        .await?;
    let aliases = state
        .aliases
        .get_by_user_and_type(&user.id, SUMMARY_PROJECT as i64)
        .await?;
    let canonical_map = &state.config.app.canonical_language_names;

    let mut merged: Vec<RawProjectStat> = Vec::new();
    let mut max_counts: Vec<i64> = Vec::new();
    for (project, first, last, count, top_language) in rows {
        // Go GetAliasOrDefault: resolves alias by wildmatch on canonical key.
        let canonical =
            crate::utils::canonical_name(&project, SUMMARY_PROJECT as i64, canonical_map);
        let mut alias_key = canonical.clone();
        for a in &aliases {
            if crate::utils::wildmatch(&a.value, &canonical) {
                alias_key = a.key.clone();
                break;
            }
        }
        if let Some(idx) = merged.iter().position(|m| m.project == alias_key) {
            let existing = &mut merged[idx];
            existing.count += count;
            if first < existing.first_ms {
                existing.first_ms = first;
            }
            if last > existing.last_ms {
                existing.last_ms = last;
            }
            if count > max_counts[idx] {
                existing.top_language = top_language;
                max_counts[idx] = count;
            }
        } else {
            merged.push(RawProjectStat {
                project: alias_key,
                first_ms: first,
                last_ms: last,
                count,
                top_language,
            });
            max_counts.push(count);
        }
    }
    merged.sort_by(|a, b| b.last_ms.cmp(&a.last_ms));
    Ok(merged)
}

fn begin_of_today_ms(tz: &UserTz) -> i64 {
    let now = tz.now_local();
    tz.midnight_ms(now.date_naive())
}

async fn load_projects(
    state: &AppState,
    user: &User,
    q: &str,
    exact: bool,
) -> Result<Vec<vm::ProjectEntry>, Response> {
    // Go: GetUserProjectStats(user, time.Time{}, BeginOfToday(Local)).
    // time.Time{} zero -> DB BETWEEN includes epoch 0; CustomTime zero is
    // year 1 in Go but the seeded data predates nothing, so 0 is fine here.
    let to_ms = begin_of_today_ms(&UserTz::Local);
    let tz = user_tz(user);
    let stats = match load_user_project_stats(state, user, 0, to_ms).await {
        Ok(s) => s,
        Err(_) => return Err(err500_something_wrong()),
    };
    let mut projects = Vec::new();
    for p in &stats {
        let keep = if exact {
            p.project == q
        } else {
            p.project.starts_with(q)
        };
        if !keep {
            continue;
        }
        projects.push(vm::ProjectEntry {
            id: p.project.clone(),
            name: p.project.clone(),
            last_heartbeat_at: vm::fmt_time_local(p.last_ms),
            human_readable_last_heartbeat_at: vm::format_go_datetime_human(p.last_ms, &tz, true),
            urlencoded_name: vm::url_query_escape(&p.project),
            created_at: vm::fmt_time_local(p.first_ms),
        });
    }
    Ok(projects)
}

pub async fn get_projects(
    State(state): State<AppState>,
    Path(user_param): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    uri: Uri,
    peer: PeerIp,
) -> Response {
    let user = match effective_user(&state, &headers, &uri, &user_param, peer.0).await {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let q = params.get("q").cloned().unwrap_or_default();
    match load_projects(&state, &user, &q, false).await {
        Ok(projects) => Json(serde_json::json!({ "data": projects })).into_response(),
        Err(resp) => resp,
    }
}

pub async fn get_project_one(
    State(state): State<AppState>,
    Path((user_param, id)): Path<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
    peer: PeerIp,
) -> Response {
    let user = match effective_user(&state, &headers, &uri, &user_param, peer.0).await {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    match load_projects(&state, &user, &id, true).await {
        Ok(projects) => {
            if projects.len() != 1 {
                return text_response(StatusCode::NOT_FOUND, "404 not found");
            }
            Json(serde_json::json!({ "data": projects[0] })).into_response()
        }
        Err(resp) => resp,
    }
}

// ---------------------------------------------------------------------------
// GET /compat/wakatime/v1/users/{user}/heartbeats
// ---------------------------------------------------------------------------

pub async fn get_heartbeats(
    State(state): State<AppState>,
    Path(user_param): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    uri: Uri,
    peer: PeerIp,
) -> Response {
    let user = match effective_user(&state, &headers, &uri, &user_param, peer.0).await {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let tz = user_tz(&user);
    let date_param = params.get("date").cloned().unwrap_or_default();
    let date = match parse_datetime(&date_param, &tz) {
        Some(d) => d,
        None => return text_response(StatusCode::BAD_REQUEST, "bad date"),
    };
    // Go: BeginOfDay(date.In(tz)) .. EndOfDay(date.In(tz)); repo uses [from, to).
    let date_naive = date.date_naive();
    let range_from = tz.midnight(date_naive);
    let range_to_naive =
        NaiveDateTime::new(date_naive, NaiveTime::from_hms_opt(23, 59, 59).unwrap());
    let range_to = tz
        .from_local(range_to_naive)
        .map(|d| d + Duration::milliseconds(999))
        .unwrap_or(range_from);
    let from_ms = range_from.timestamp_millis();
    let to_ms = range_to.timestamp_millis();

    let mut heartbeats = match state
        .heartbeats
        .repo()
        .find_all_in_range(&user.id, from_ms, to_ms)
        .await
    {
        Ok(h) => h,
        Err(_) => return err_internal(),
    };
    // Augment with language mappings (Go HeartbeatService.GetAllWithin ->
    // Heartbeat.Augment: longest matching ".ext" suffix on entity wins).
    match state.language_mappings.resolve_by_user(&user.id).await {
        Ok(mappings) => {
            for hb in &mut heartbeats {
                let mut max_prec: i64 = -1;
                for (ext, target) in &mappings {
                    let suffix = format!(".{}", ext);
                    if hb.entity.ends_with(&suffix) {
                        let prec = ext.matches('.').count() as i64;
                        if prec > max_prec {
                            hb.language = Some(target.clone());
                            max_prec = prec;
                        }
                    }
                }
            }
        }
        Err(_) => return err_internal(),
    }

    let data: Vec<vm::HeartbeatEntryView> =
        heartbeats.iter().map(vm::heartbeat_entry_from).collect();
    // Go formats rangeFrom/rangeTo in UTC with time.RFC3339 ("Z" suffix).
    let start = range_from
        .with_timezone(&Utc)
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let end = range_to
        .with_timezone(&Utc)
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let timezone = crate::routes::api::summary::resolve_iana_zone_name(&tz);
    Json(serde_json::json!({
        "data": data,
        "end": end,
        "start": start,
        "timezone": timezone,
    }))
    .into_response()
}

// ---------------------------------------------------------------------------
// GET /compat/wakatime/v1/users/{user}/user_agents
// ---------------------------------------------------------------------------

pub async fn get_user_agents(
    State(state): State<AppState>,
    Path(user_param): Path<String>,
    headers: HeaderMap,
    uri: Uri,
    peer: PeerIp,
) -> Response {
    let user = match effective_user(&state, &headers, &uri, &user_param, peer.0).await {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let rows = match state
        .heartbeats
        .repo()
        .get_user_agents_by_user(&user.id)
        .await
    {
        Ok(r) => r,
        Err(_) => return err500_something_wrong(),
    };
    // ponytail: Go always fails here on SQLite — its `first_seen`/`last_seen`
    // are `*time.Time` scanned from integer `min(time)`/`max(time)` columns,
    // and the glebarez/sqlite driver errors ("unsupported Scan ... int64 into
    // *time.Time"), so the handler returns 500 whenever the user has any
    // user-agent row. Mirror Go for parity; remove once upstream fixes the
    // query (scan via CustomTime/int64 first).
    if !rows.is_empty() {
        return err500_something_wrong();
    }
    let data: Vec<vm::UserAgentEntryView> = rows
        .iter()
        .map(
            |(ua, os, editor, ai_model, first_ms, last_ms)| vm::UserAgentEntryView {
                id: vm::uuid_from_seed(ua),
                editor: editor.clone().unwrap_or_default(),
                ai_model: ai_model.clone().unwrap_or_default(),
                os: os.clone().unwrap_or_default(),
                value: ua.clone(),
                version: String::new(),
                is_browser_extension: false,
                is_desktop_app: false,
                first_seen: fmt_time_ms(*first_ms, &UserTz::Local),
                last_seen: fmt_time_ms(*last_ms, &UserTz::Local),
            },
        )
        .collect();
    Json(serde_json::json!({ "data": data, "total_pages": 1 })).into_response()
}

// ---------------------------------------------------------------------------
// GET /compat/wakatime/v1/leaders
// ---------------------------------------------------------------------------

fn parse_page_params(params: &HashMap<String, String>, def_page: i64, def_size: i64) -> (i64, i64) {
    // Go utils.ParsePageParamsWithDefault: page_size only when > 0.
    let mut page = params
        .get("page")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let mut size = 0i64;
    if let Some(s) = params.get("page_size").and_then(|s| s.parse::<i64>().ok()) {
        if s > 0 {
            size = s;
        }
    }
    if page == 0 {
        page = def_page;
    }
    if size == 0 {
        size = def_size;
    }
    (page, size)
}

fn top_keys_totals_by_user(items: &[LeaderboardItemRanked], user_id: &str) -> Vec<(String, i64)> {
    // Go TopKeysTotalsByUser(SummaryLanguage, userId): group key lowercased,
    // sum totals, sort desc.
    let mut map: HashMap<String, (String, i64)> = HashMap::new();
    for item in items.iter().filter(|i| i.user_id == user_id) {
        let (Some(key), Some(by)) = (&item.key, item.by) else {
            continue;
        };
        if by != SUMMARY_LANGUAGE as i64 {
            continue;
        }
        let lower = key.to_lowercase();
        let entry = map.entry(lower).or_insert_with(|| (key.clone(), 0));
        entry.1 += item.total;
    }
    let mut out: Vec<(String, i64)> = map.into_values().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

async fn resolve_user_views(
    state: &AppState,
    ids: &[String],
    public: bool,
) -> HashMap<String, vm::UserView> {
    let mut out = HashMap::new();
    let template = state.config.app.avatar_url_template.clone();
    let base_path = state.config.server.base_path.clone();
    let public_url = state.config.public_url();
    for id in ids {
        if let Ok(Some(u)) = state.users.get_user_by_id(id).await {
            let view = if public {
                vm::UserView::new_public_from_user(&u, &template, &public_url, &base_path)
            } else {
                vm::UserView::new_from_user_leaders(&u, &template, &public_url, &base_path)
            };
            out.insert(id.clone(), view);
        }
    }
    out
}

pub async fn get_leaders(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    uri: Uri,
    peer: PeerIp,
) -> Response {
    let require_auth = state.config.app.leaderboard_require_auth;
    let principle = match try_optional_user_with_ip(&state, &headers, peer.0).await {
        Some(u) => Some(u),
        None => {
            if require_auth {
                return text_response(StatusCode::UNAUTHORIZED, "401 unauthorized");
            }
            let query_key = uri.query().and_then(|q| {
                q.split('&')
                    .find_map(|pair| pair.strip_prefix("api_key="))
                    .map(|v| v.to_string())
            });
            match query_key {
                Some(k) if !k.is_empty() => state.users.get_user_by_key(&k, false).await.ok(),
                _ => None,
            }
        }
    };

    let language_param = params
        .get("language")
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let (page, page_size) = parse_page_params(&params, 1, 100);
    let limit = page_size;
    let skip = (page - 1) * page_size;
    if skip < 0 {
        // Go Offset() can be negative; SQL rank > negative keeps everything.
    }
    let _ = limit;

    let scope_str = state.config.app.leaderboard_scope.clone();
    let canonical = match canonical_interval_key_strict(&scope_str) {
        Some(c) => c.to_string(),
        None => scope_str.clone(),
    };
    let intervals = vec![canonical.clone()];
    let by_lang = SUMMARY_LANGUAGE as i64;

    // primary leaderboard
    let mut primary: Vec<LeaderboardItemRanked> = if language_param.is_empty() {
        match state
            .leaderboards
            .get_all_aggregated(&intervals, None, limit, skip)
            .await
        {
            Ok(v) => v,
            Err(_) => return err500_something_wrong(),
        }
    } else {
        match state
            .leaderboards
            .get_all_aggregated(&intervals, Some(by_lang), limit, skip)
            .await
        {
            Ok(v) => v
                .into_iter()
                .filter(|i| {
                    i.key
                        .as_deref()
                        .map(|k| k.to_lowercase() == language_param)
                        .unwrap_or(false)
                })
                .collect(),
            Err(_) => return err500_something_wrong(),
        }
    };
    primary.retain(|i| i.total > 0);

    // language leaderboard (all pages, for per-user language totals)
    let language_leaderboard = match state
        .leaderboards
        .get_all_aggregated(&intervals, Some(by_lang), 65535, 0)
        .await
    {
        Ok(v) => v,
        Err(_) => return err500_something_wrong(),
    };

    // ensure current user visible
    if let Some(actor) = &principle {
        if !primary.iter().any(|i| i.user_id == actor.id) {
            let mine = if language_param.is_empty() {
                state
                    .leaderboards
                    .get_by_user_and_interval(&actor.id, &intervals, None)
                    .await
            } else {
                state
                    .leaderboards
                    .get_by_user_and_interval(&actor.id, &intervals, Some(by_lang))
                    .await
                    .map(|v| {
                        v.into_iter()
                            .filter(|i| {
                                i.key
                                    .as_deref()
                                    .map(|k| k.to_lowercase() == language_param)
                                    .unwrap_or(false)
                            })
                            .collect()
                    })
            };
            if let Ok(mine) = mine {
                for item in mine {
                    if !primary.iter().any(|i| i.id == item.id) {
                        primary.push(item);
                    }
                }
            }
        }
    }

    // range meta
    let utc = UserTz::Named(chrono_tz::UTC);
    let (from_dt, to_dt) = match resolve_interval_go(&canonical, &utc, 1) {
        Some(pair) => pair,
        None => {
            let now = Utc::now();
            let fixed = now.fixed_offset();
            (fixed, fixed)
        }
    };
    let num_days =
        split_range_by_days_ms(from_dt.timestamp_millis(), to_dt.timestamp_millis(), &utc).len()
            as i64;
    let num_days = if num_days == 0 { 1 } else { num_days };

    let total_users = state.leaderboards.count_users(true).await.unwrap_or(0);
    let total_pages = if page_size > 0 {
        total_users / page_size + 1
    } else {
        1
    };

    // resolve users (public views for data, full for current_user)
    let mut ids: Vec<String> = Vec::new();
    for i in &primary {
        if !ids.contains(&i.user_id) {
            ids.push(i.user_id.clone());
        }
    }
    let public_views = resolve_user_views(&state, &ids, true).await;
    let self_views = resolve_user_views(&state, &ids, false).await;

    let current_user = principle.as_ref().and_then(|actor| {
        primary
            .iter()
            .find(|i| i.user_id == actor.id)
            .and_then(|found| {
                self_views
                    .get(&actor.id)
                    .map(|uv| vm::LeadersCurrentUserView {
                        rank: found.rank,
                        page: 1,
                        user: uv.clone_view(),
                    })
            })
    });

    let mut data = Vec::with_capacity(primary.len());
    for entry in &primary {
        // Go `Total` is time.Duration (ns in DB): entry.Total / time.Second.
        let total_secs = entry.total / 1_000_000_000;
        let daily_avg_secs = if num_days > 0 {
            entry.total / (1_000_000_000 * num_days)
        } else {
            0
        };
        let languages: Vec<vm::LeadersLanguageView> =
            top_keys_totals_by_user(&language_leaderboard, &entry.user_id)
                .into_iter()
                .map(|(name, total)| vm::LeadersLanguageView {
                    name,
                    total_seconds: (total / 1_000_000_000) as f64,
                })
                .collect();
        let user_view = public_views
            .get(&entry.user_id)
            .cloned()
            .unwrap_or_else(|| vm::UserView::empty_public());
        data.push(vm::LeadersEntryView {
            rank: entry.rank,
            running_total: vm::LeadersRunningTotalView {
                total_seconds: total_secs as f64,
                human_readable_total: fmt_wakatime_duration_secs(total_secs),
                daily_average: daily_avg_secs as f64,
                human_readable_daily_average: fmt_wakatime_duration_secs(daily_avg_secs),
                languages,
            },
            user: user_view,
        });
    }

    let range = vm::LeadersRangeView {
        end_text: vm::format_go_datetime_human(to_dt.timestamp_millis(), &utc, false),
        end_date: rfc3339_no_nanos(to_dt),
        start_text: vm::format_go_datetime_human(from_dt.timestamp_millis(), &utc, false),
        start_date: rfc3339_no_nanos(from_dt),
        name: canonical.clone(),
        text: interval_human_readable(&canonical).to_string(),
    };

    let view = vm::LeadersView {
        current_user,
        data,
        page,
        total_pages,
        language: language_param,
        range,
    };
    Json(view).into_response()
}

fn rfc3339_no_nanos(dt: DateTime<chrono::FixedOffset>) -> String {
    // Go time.Format(time.RFC3339) renders UTC as "...Z".
    if dt.offset().local_minus_utc() == 0 {
        dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
    } else {
        dt.format("%Y-%m-%dT%H:%M:%S%:z").to_string()
    }
}
