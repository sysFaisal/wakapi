//! Port of Go `routes/settings.go` backend actions (HTML UI is Fase 5).
//!
//! Auth mirrors `NewWebAuthenticateMiddleware` (cookie only) via [`WebUser`]:
//! unauthenticated requests get the flash + 302 `/` response, never a 401.
//!
//! Go's `PostIndex` calls `w.WriteHeader(code)` *before* rendering the
//! template, so its later `Set-Cookie` is dropped; settings responses therefore
//! never carry a session cookie. The success/error text is emitted as a minimal
//! HTML body (the template itself lands in Fase 5).

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::header::{CONTENT_TYPE, LOCATION, SET_COOKIE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde_json::{Value, json};

use crate::middlewares::authenticate::WebUser;
use crate::models::{ApiKey, LanguageMapping, ProjectLabel, User};
use crate::state::AppState;
use crate::utils::cookie::{self, AUTH_COOKIE_NAME, SESSION_COOKIE_NAME};
use crate::utils::form::Form;
use crate::utils::{
    parse_bool_go, parse_int_go, password, uuid_v4, valid_email, valid_timezone, valid_username,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/settings", get(index).post(post_index))
        .route("/settings/", get(index).post(post_index))
        .route(
            "/settings/oauth/wakatime/callback",
            get(wakatime_oauth_callback),
        )
}

fn http_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

async fn wakatime_oauth_callback(
    State(state): State<AppState>,
    user: WebUser,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let code = params.get("code").map(String::as_str).unwrap_or("");
    let state_param = params.get("state").map(String::as_str).unwrap_or("");
    let kv_key = format!("wakatime_oauth_state_{}", user.0.id);
    let expected = state
        .key_values
        .get_string(&kv_key)
        .await
        .ok()
        .flatten()
        .and_then(|kv| kv.value)
        .unwrap_or_default();
    let _ = state.key_values.delete_string(&kv_key).await;

    if code.is_empty() || expected.is_empty() || expected != state_param {
        return (
            StatusCode::BAD_REQUEST,
            [(CONTENT_TYPE, "text/html; charset=utf-8")],
            "invalid oauth state\n",
        )
            .into_response();
    }

    let redirect_uri = format!(
        "{}{}/settings/oauth/wakatime/callback",
        state.config.public_url(),
        state.config.base_path()
    );
    let client = http_client();
    let token_res = client
        .post("https://wakatime.com/oauth/token")
        .form(&[
            ("client_id", state.config.app.wakatime_client_id.as_str()),
            (
                "client_secret",
                state.config.app.wakatime_client_secret.as_str(),
            ),
            ("redirect_uri", redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
            ("code", code),
        ])
        .send()
        .await;

    let Ok(res) = token_res else {
        return (
            StatusCode::BAD_GATEWAY,
            [(CONTENT_TYPE, "text/html; charset=utf-8")],
            "failed to exchange wakatime oauth token\n",
        )
            .into_response();
    };
    let text = res.text().await.unwrap_or_default();
    let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let access_token = parsed
        .get("access_token")
        .and_then(|v| v.as_str())
        .or_else(|| {
            text.split('&')
                .find_map(|p| p.strip_prefix("access_token="))
        })
        .unwrap_or("")
        .to_string();
    let refresh_token = parsed
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .or_else(|| {
            text.split('&')
                .find_map(|p| p.strip_prefix("refresh_token="))
        })
        .unwrap_or("")
        .to_string();

    if access_token.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            [(CONTENT_TYPE, "text/html; charset=utf-8")],
            "missing access token from wakatime\n",
        )
            .into_response();
    }

    let mut updated = user.0;
    updated.wakatime_access_token = Some(access_token);
    updated.wakatime_refresh_token = if refresh_token.is_empty() {
        None
    } else {
        Some(refresh_token)
    };
    let _ = state.users.update(&updated).await;

    let target = format!("{}/settings?tab=integrations", state.config.base_path());
    (
        StatusCode::FOUND,
        [(LOCATION, target)],
        String::new(),
    )
        .into_response()
}

/// Go `SettingsHandler.GetIndex`. Fase 4 returns a minimal body instead of the
/// `settings` template (parity compares status + cookies only for these).
///
/// Reproduces `routeutils.WithSessionMessages`: flashes are consumed from the
/// request session and the (possibly empty) session is re-saved on every
/// render — Go's `CookieStore.Save` always writes a `Set-Cookie`.
async fn index(State(state): State<AppState>, user: WebUser, headers: HeaderMap) -> Response {
    let mut session = cookie::read_cookie(&headers, SESSION_COOKIE_NAME)
        .and_then(|v| cookie::decode_session_cookie(&state.config, &v).ok())
        .unwrap_or_default();
    let _errors = session.take_flashes("error");
    let _successes = session.take_flashes("success");

    let mut resp = (
        [(CONTENT_TYPE, "text/html; charset=utf-8")],
        format!("settings: {}\n", user.0.id),
    )
        .into_response();

    if let Ok(value) = cookie::encode_session_cookie(&state.config, &session) {
        let header = cookie::build_set_cookie(
            &state.config,
            SESSION_COOKIE_NAME,
            &value,
            state.config.security.cookie_max_age,
        );
        if let Ok(hv) = HeaderValue::from_str(&header) {
            resp.headers_mut()
                .append(axum::http::header::SET_COOKIE, hv);
        }
    }
    resp
}

/// Structured outcome shared between the Go-parity HTML form handler and the
/// JSON settings API.
pub enum ActionOutcome {
    Result {
        code: StatusCode,
        success: Option<String>,
        error: Option<String>,
        data: Option<Value>,
    },
    Redirect {
        location: String,
        clear_auth: bool,
        flash: Option<String>,
    },
}

struct ActionResult {
    code: StatusCode,
    success: Option<String>,
    error: Option<String>,
    data: Option<Value>,
    redirect: Option<(String, bool, Option<String>)>,
}

impl ActionResult {
    fn ok(msg: impl Into<String>) -> Self {
        Self {
            code: StatusCode::OK,
            success: Some(msg.into()),
            error: None,
            data: None,
            redirect: None,
        }
    }

    fn ok_with_data(msg: impl Into<String>, data: Value) -> Self {
        Self {
            code: StatusCode::OK,
            success: Some(msg.into()),
            error: None,
            data: Some(data),
            redirect: None,
        }
    }

    fn accepted(msg: impl Into<String>) -> Self {
        Self {
            code: StatusCode::ACCEPTED,
            success: Some(msg.into()),
            error: None,
            data: None,
            redirect: None,
        }
    }

    fn err(code: StatusCode, msg: impl Into<String>) -> Self {
        Self {
            code,
            success: None,
            error: Some(msg.into()),
            data: None,
            redirect: None,
        }
    }

    fn redirect_to(location: impl Into<String>, clear_auth: bool, flash: Option<String>) -> Self {
        Self {
            code: StatusCode::FOUND,
            success: None,
            error: None,
            data: None,
            redirect: Some((location.into(), clear_auth, flash)),
        }
    }

    fn into_outcome(self) -> ActionOutcome {
        if let Some((location, clear_auth, flash)) = self.redirect {
            ActionOutcome::Redirect {
                location,
                clear_auth,
                flash,
            }
        } else {
            ActionOutcome::Result {
                code: self.code,
                success: self.success,
                error: self.error,
                data: self.data,
            }
        }
    }
}

const CRITICAL: &str = "a critical error has occurred, sorry";

/// Shared dispatcher for both `POST /settings` (HTML form) and
/// `POST /api/settings/action` (JSON).
pub async fn execute_action(state: &AppState, user: &User, form: &Form) -> ActionOutcome {
    let action = form.value("action");
    let result = match action.as_str() {
        "update_user" => action_update_user(state, user, form).await,
        "change_password" => action_change_password(state, user, form).await,
        "change_userid" => action_change_user_id(state, user, form).await,
        "reset_apikey" => action_reset_api_key(state, user).await,
        "add_api_key" => action_add_api_key(state, user, form).await,
        "delete_api_key" => action_delete_api_key(state, user, form).await,
        "add_alias" => action_add_alias(state, user, form).await,
        "delete_alias" => action_delete_alias(state, user, form).await,
        "add_label" => action_add_label(state, user, form).await,
        "delete_label" => action_delete_label(state, user, form).await,
        "add_mapping" => action_add_mapping(state, user, form).await,
        "delete_mapping" => action_delete_mapping(state, user, form).await,
        "update_sharing" => action_update_sharing(state, user, form).await,
        "update_leaderboard" => action_update_leaderboard(state, user, form).await,
        "update_unknown_projects" => action_update_unknown_projects(state, user, form).await,
        "update_heartbeats_timeout" => action_update_heartbeats_timeout(state, user, form).await,
        "update_readme_stats_base_url" => {
            action_update_readme_stats_base_url(state, user, form).await
        }
        "toggle_wakatime" => action_toggle_wakatime(state, user, form).await,
        "connect_wakatime" => action_connect_wakatime(state, user).await,
        "disconnect_wakatime" => action_disconnect_wakatime(state, user).await,
        "check_wakatime" => action_check_wakatime(state, user).await,
        "import_wakatime" => action_import_wakatime(state, user, form).await,
        "regenerate_summaries" => action_regenerate_summaries(state, user).await,
        "clear_data" => action_clear_data(state, user).await,
        "delete_account" => action_delete_account(state, user).await,
        "generate_invite" => action_generate_invite(state, user).await,
        "webauthn_delete" => action_webauthn_delete(state, user, form).await,
        "webauthn_add" => ActionResult::err(
            StatusCode::BAD_REQUEST,
            "use /api/webauthn/register/begin and /api/webauthn/register/finish to register passkeys",
        ),
        _ => ActionResult::err(StatusCode::BAD_REQUEST, "unknown action requests"),
    };
    result.into_outcome()
}

/// Go `PostIndex`: dispatch `action` (removed from the form first).
async fn post_index(
    State(state): State<AppState>,
    user: WebUser,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let form = Form::parse(&body);
    match execute_action(&state, &user.0, &form).await {
        ActionOutcome::Result {
            code,
            success,
            error,
            data: _,
        } => {
            let message = success.or(error).unwrap_or_default();
            (
                code,
                [(CONTENT_TYPE, "text/html; charset=utf-8")],
                format!("{message}\n"),
            )
                .into_response()
        }
        ActionOutcome::Redirect {
            location,
            clear_auth,
            flash,
        } => {
            let target = if location.is_empty() { "/" } else { &location };
            let mut resp = (
                StatusCode::FOUND,
                [(LOCATION, target.to_string())],
                String::new(),
            )
                .into_response();
            if let Some(msg) = flash {
                let mut session = cookie::read_cookie(&headers, SESSION_COOKIE_NAME)
                    .and_then(|v| cookie::decode_session_cookie(&state.config, &v).ok())
                    .unwrap_or_default();
                session.add_flash("success", &msg);
                if let Ok(value) = cookie::encode_session_cookie(&state.config, &session) {
                    let hdr = cookie::build_set_cookie(
                        &state.config,
                        SESSION_COOKIE_NAME,
                        &value,
                        state.config.security.cookie_max_age,
                    );
                    if let Ok(hv) = HeaderValue::from_str(&hdr) {
                        resp.headers_mut().append(SET_COOKIE, hv);
                    }
                }
            }
            if clear_auth {
                if let Ok(hv) = HeaderValue::from_str(&cookie::build_clear_cookie(
                    &state.config,
                    AUTH_COOKIE_NAME,
                )) {
                    resp.headers_mut().append(SET_COOKIE, hv);
                }
            }
            resp
        }
    }
}

/// `schema.Decoder` surrogate: rejects unknown keys and unparsable values.
fn decode_fails(form: &Form, allowed: &[&str]) -> bool {
    !form.has_only(allowed)
}

// ---------------------------------------------------------------------------
// profile
// ---------------------------------------------------------------------------

/// Go `actionUpdateUser` (email / location / start_of_week / reports_weekly /
/// public_leaderboard). Timezone changes return 202 like Go; the actual
/// summary regeneration is a ponytail no-op (summaries are recomputed lazily).
async fn action_update_user(state: &AppState, user: &User, form: &Form) -> ActionResult {
    if decode_fails(
        form,
        &[
            "action",
            "email",
            "location",
            "start_of_week",
            "reports_weekly",
            "public_leaderboard",
        ],
    ) {
        return ActionResult::err(StatusCode::BAD_REQUEST, "missing parameters");
    }
    let email = form.value("email");
    let location = form.value("location");
    let start_of_week = match form.get("start_of_week") {
        Some(v) => match parse_int_go(v) {
            Some(n) => n,
            None => return ActionResult::err(StatusCode::BAD_REQUEST, "missing parameters"),
        },
        None => 0,
    };
    let reports_weekly = match form.get("reports_weekly") {
        Some(v) => match parse_bool_go(v) {
            Some(b) => b,
            None => return ActionResult::err(StatusCode::BAD_REQUEST, "missing parameters"),
        },
        None => false,
    };
    let public_leaderboard = match form.get("public_leaderboard") {
        Some(v) => match parse_bool_go(v) {
            Some(b) => b,
            None => return ActionResult::err(StatusCode::BAD_REQUEST, "missing parameters"),
        },
        None => false,
    };

    if !valid_email(&email) || !valid_timezone(&location) || !(0..=6).contains(&start_of_week) {
        return ActionResult::err(
            StatusCode::BAD_REQUEST,
            "invalid parameters - perhaps invalid e-mail address?",
        );
    }

    let old_loc = match user.location.as_deref() {
        Some("") | None => "Local".to_string(),
        Some(v) => v.to_string(),
    };
    let new_loc = if location.is_empty() {
        "Local".to_string()
    } else {
        location.clone()
    };
    let tz_changed = old_loc != new_loc;

    let mut updated = user.clone();
    updated.email = if email.is_empty() { None } else { Some(email) };
    updated.location = Some(location);
    updated.start_of_week = Some(start_of_week);
    updated.reports_weekly = Some(reports_weekly);
    updated.public_leaderboard = Some(public_leaderboard);

    if state.users.update(&updated).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, CRITICAL);
    }

    if tz_changed {
        if !state.aggregation.try_lock(&updated.id) {
            return ActionResult::ok(
                "user updated successfully, please regenerate your summaries manually",
            );
        }
        let agg_state = state.clone();
        let agg_user = updated.clone();
        tokio::spawn(async move {
            let res = agg_state.aggregation.regenerate_user(&agg_user).await;
            agg_state.aggregation.unlock(&agg_user.id);
            if let Err(e) = res {
                tracing::error!(
                    "failed to regenerate summaries after time zone change for {}: {}",
                    agg_user.id,
                    e
                );
            }
        });
        return ActionResult::accepted(
            "user updated successfully, your summaries are being regenerated to match \
             your new time zone - this may take up to a couple of minutes",
        );
    }
    ActionResult::ok("user updated successfully")
}

/// Go `actionChangePassword`.
async fn action_change_password(state: &AppState, user: &User, form: &Form) -> ActionResult {
    if user.auth_type.as_deref().unwrap_or("local") != "local" {
        return ActionResult::err(
            StatusCode::BAD_REQUEST,
            "cannot reset password for non-local user",
        );
    }
    if decode_fails(
        form,
        &["action", "password_old", "password_new", "password_repeat"],
    ) {
        return ActionResult::err(StatusCode::BAD_REQUEST, "missing parameters");
    }
    let old = form.value("password_old");
    let new = form.value("password_new");
    let repeat = form.value("password_repeat");

    let stored = user.password.clone().unwrap_or_default();
    if !password::compare_password(&stored, &old, &state.config.security.password_salt) {
        return ActionResult::err(StatusCode::UNAUTHORIZED, "invalid credentials");
    }
    if !crate::utils::valid_password(&new) || new != repeat {
        return ActionResult::err(StatusCode::BAD_REQUEST, "invalid parameters");
    }

    let hash = match password::hash_password(&new, &state.config.security.password_salt) {
        Ok(h) => h,
        Err(_) => return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, CRITICAL),
    };
    let mut updated = user.clone();
    updated.password = Some(hash);
    if state.users.update(&updated).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, CRITICAL);
    }
    ActionResult::ok("password was updated successfully")
}

/// Go `actionResetApiKey`.
async fn action_reset_api_key(state: &AppState, user: &User) -> ActionResult {
    let mut updated = user.clone();
    let key = uuid_v4();
    updated.api_key = Some(key.clone());
    if state.users.update(&updated).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, CRITICAL);
    }
    ActionResult::ok(format!("your new api key is: {key}"))
}

// ---------------------------------------------------------------------------
// api keys
// ---------------------------------------------------------------------------

async fn action_add_api_key(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let key = ApiKey {
        api_key: uuid_v4(),
        user_id: user.id.clone(),
        readonly: form.value("api_readonly") == "true",
        label: Some(form.value("api_name")),
    };
    if state.api_keys.create(&key).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, CRITICAL);
    }
    state.users.flush_key_cache();
    ActionResult::ok(format!("you added new api key: {}", key.api_key))
}

async fn action_delete_api_key(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let value = form.value("api_key_value");
    if value == user.api_key.clone().unwrap_or_default() {
        return ActionResult::err(
            StatusCode::BAD_REQUEST,
            "Main api key can only be regenerated, not deleted",
        );
    }
    let keys = match state.api_keys.get_by_user(&user.id).await {
        Ok(keys) => keys,
        Err(_) => {
            return ActionResult::err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not delete API key",
            );
        }
    };
    for key in keys {
        if key.api_key == value {
            if state.api_keys.delete(&key).await.is_err() {
                return ActionResult::err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not delete API key",
                );
            }
            state.users.flush_key_cache();
            return ActionResult::ok("API key deleted successfully");
        }
    }
    ActionResult::err(StatusCode::NOT_FOUND, "API key not found")
}

// ---------------------------------------------------------------------------
// aliases
// ---------------------------------------------------------------------------

async fn action_add_alias(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let alias_type = parse_int_go(&form.value("type")).unwrap_or(99) as u8 as i64;
    let alias = crate::models::Alias {
        id: 0,
        r#type: alias_type,
        user_id: user.id.clone(),
        key: form.value("key"),
        value: form.value("value"),
    };
    if state.aliases.create(&alias).await.is_err() {
        return ActionResult::err(StatusCode::BAD_REQUEST, "invalid input");
    }
    ActionResult::ok("alias added successfully")
}

async fn action_delete_alias(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let key = form.value("key");
    let alias_type = parse_int_go(&form.value("type")).unwrap_or(99) as u8 as i64;
    let aliases = match state
        .aliases
        .get_by_user_and_key_and_type(&user.id, &key, alias_type)
        .await
    {
        Ok(a) => a,
        Err(_) => return ActionResult::err(StatusCode::NOT_FOUND, "aliases not found"),
    };
    if state.aliases.delete_multi(&aliases).await.is_err() {
        return ActionResult::err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not delete aliases",
        );
    }
    ActionResult::ok("aliases deleted successfully")
}

// ---------------------------------------------------------------------------
// project labels
// ---------------------------------------------------------------------------

async fn action_add_label(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let value = form.value("value");
    for key in form.get_all("key") {
        let label = ProjectLabel {
            id: 0,
            user_id: user.id.clone(),
            project_key: Some(key.clone()),
            label: Some(value.clone()),
        };
        let invalid = key.is_empty() || value.is_empty();
        if invalid || state.project_labels.create(&label).await.is_err() {
            return ActionResult::err(
                StatusCode::BAD_REQUEST,
                format!("invalid input for project: {key}"),
            );
        }
    }
    ActionResult::ok("label added to project successfully")
}

async fn action_delete_label(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let label_key = form.value("key");
    let project_key = form.value("value");
    let labels = match state.project_labels.get_by_user(&user.id).await {
        Ok(l) => l,
        Err(_) => {
            return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, "could not delete label");
        }
    };
    for label in labels {
        if label.label.clone().unwrap_or_default() == label_key
            && label.project_key.clone().unwrap_or_default() == project_key
        {
            if state.project_labels.delete(&label).await.is_err() {
                return ActionResult::err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not delete label",
                );
            }
            return ActionResult::ok("label deleted successfully");
        }
    }
    ActionResult::err(StatusCode::NOT_FOUND, "label not found")
}

// ---------------------------------------------------------------------------
// WakaTime import
// ---------------------------------------------------------------------------

const KV_LAST_IMPORT: &str = "last_import";
const KV_LAST_IMPORT_SUCCESS: &str = "last_successful_import";

fn parse_import_time(value: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|d| d.with_timezone(&chrono::Utc))
}

/// Go `actionImportWakatime`. Validates synchronously, records the attempt in
/// `key_value`, then imports in a background task.
async fn action_import_wakatime(state: &AppState, user: &User, form: &Form) -> ActionResult {
    if !state.config.app.import_enabled {
        return ActionResult::err(StatusCode::FORBIDDEN, "imports are disabled on this server");
    }
    if crate::services::relay::wakatime_auth_header(user).is_none() {
        return ActionResult::err(StatusCode::FORBIDDEN, "not connected to wakatime");
    }
    let use_legacy = parse_bool_go(&form.value("use_legacy_importer")).unwrap_or(false);

    if let Err(e) = crate::services::imports::validate_import(state, user).await {
        return ActionResult::err(StatusCode::FORBIDDEN, format!("Failed to import – {e}"));
    }

    let now = chrono::Utc::now();
    let last_import_key = format!("{}_{}", KV_LAST_IMPORT, user.id);
    let last_success_key = format!("{}_{}", KV_LAST_IMPORT_SUCCESS, user.id);
    let last_import = state
        .key_values
        .must_get_string(&last_import_key)
        .await
        .value
        .as_deref()
        .and_then(parse_import_time);
    if let Some(last) = last_import {
        let elapsed = now.signed_duration_since(last);
        if elapsed < chrono::Duration::minutes(state.config.app.import_backoff_min) {
            return ActionResult::err(
                StatusCode::TOO_MANY_REQUESTS,
                format!(
                    "Too many data imports - you are only allowed to request an import every {} minutes.",
                    state.config.app.import_backoff_min
                ),
            );
        }
    }
    let last_success = state
        .key_values
        .must_get_string(&last_success_key)
        .await
        .value
        .as_deref()
        .and_then(parse_import_time);
    if let Some(last) = last_success {
        if now.signed_duration_since(last)
            < chrono::Duration::hours(state.config.app.import_max_rate)
        {
            return ActionResult::err(
                StatusCode::TOO_MANY_REQUESTS,
                format!(
                    "Too many data imports - last import ran less than {} hours ago, please wait.",
                    state.config.app.import_max_rate
                ),
            );
        }
    }

    let task_state = state.clone();
    let task_user = user.clone();
    tokio::spawn(async move {
        let started = std::time::Instant::now();
        match crate::services::imports::run_import(&task_state, &task_user, use_legacy).await {
            Ok(count) => {
                tracing::info!(
                    "wakatime import finished for user {} ({} heartbeats)",
                    task_user.id,
                    count
                );
                let success_key = format!("{}_{}", KV_LAST_IMPORT_SUCCESS, task_user.id);
                let value = chrono::Utc::now().to_rfc3339();
                if let Err(e) = task_state.key_values.put_string(&success_key, &value).await {
                    tracing::error!("failed to store last successful import: {}", e);
                }
                if let Err(e) = task_state
                    .mail
                    .send_import_notification(&task_user, started.elapsed().as_secs(), count as i64)
                    .await
                {
                    tracing::error!("failed to send import notification mail: {}", e);
                }
            }
            Err(e) => tracing::error!("wakatime import for user {} failed: {}", task_user.id, e),
        }
    });

    let value = now.to_rfc3339();
    if let Err(e) = state.key_values.put_string(&last_import_key, &value).await {
        tracing::error!("failed to store last import timestamp: {}", e);
    }

    ActionResult::accepted(
        "Import started. This will take several minutes. Please check back later.",
    )
}

// ---------------------------------------------------------------------------
// additional Go settings actions (Fase 9)
// ---------------------------------------------------------------------------

async fn action_change_user_id(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let new_id = form.value("new_userid").trim().to_string();
    if !valid_username(&new_id) || new_id == user.id {
        return ActionResult::err(StatusCode::BAD_REQUEST, "invalid username");
    }
    if let Ok(Some(_)) = state.users.get_user_by_id(&new_id).await {
        return ActionResult::err(StatusCode::CONFLICT, "already taken");
    }
    if state.users.change_user_id(&user.id, &new_id).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, CRITICAL);
    }
    let is_oidc = state
        .config
        .security
        .oidc
        .iter()
        .any(|p| p.name.eq_ignore_ascii_case(user.auth_type.as_deref().unwrap_or("")));
    if is_oidc {
        return ActionResult::ok(format!("Successfully changed your username to {new_id}"));
    }
    ActionResult::redirect_to(
        state.config.cookie_path().to_string(),
        true,
        Some(format!(
            "Successfully changed your username to {new_id}, please log back in."
        )),
    )
}

async fn action_update_leaderboard(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let Some(enabled) = parse_bool_go(&form.value("enable_leaderboard")) else {
        return ActionResult::err(StatusCode::BAD_REQUEST, "invalid input");
    };
    let mut updated = user.clone();
    updated.public_leaderboard = Some(enabled);
    if state.users.update(&updated).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, "internal sever error");
    }
    ActionResult::ok("settings updated")
}

async fn action_update_unknown_projects(
    state: &AppState,
    user: &User,
    form: &Form,
) -> ActionResult {
    let Some(exclude) = parse_bool_go(&form.value("exclude_unknown_projects")) else {
        return ActionResult::err(StatusCode::BAD_REQUEST, "invalid input");
    };
    let mut updated = user.clone();
    updated.exclude_unknown_projects = Some(exclude);
    if state.users.update(&updated).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, "internal sever error");
    }
    if !state.aggregation.try_lock(&updated.id) {
        return ActionResult::err(
            StatusCode::CONFLICT,
            "summary regeneration already in progress, please wait",
        );
    }
    let agg_state = state.clone();
    let agg_user = updated.clone();
    tokio::spawn(async move {
        let res = agg_state.aggregation.regenerate_user(&agg_user).await;
        agg_state.aggregation.unlock(&agg_user.id);
        if let Err(e) = res {
            tracing::error!(
                "failed to regenerate summaries for {}: {}",
                agg_user.id,
                e
            );
        }
    });
    ActionResult::ok("regenerating summaries, this might take a while")
}

async fn action_update_heartbeats_timeout(
    state: &AppState,
    user: &User,
    form: &Form,
) -> ActionResult {
    let Some(mins) = parse_int_go(&form.value("heartbeats_timeout")) else {
        return ActionResult::err(StatusCode::BAD_REQUEST, "invalid input");
    };
    // Go models.MinHeartbeatsTimeout (1m) ..= MaxHeartbeatsTimeout (60m).
    if !(1..=60).contains(&mins) {
        return ActionResult::err(StatusCode::BAD_REQUEST, "invalid input");
    }
    let mut updated = user.clone();
    updated.heartbeats_timeout_sec = Some(mins * 60);
    if state.users.update(&updated).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, "internal sever error");
    }
    ActionResult::ok(
        "Done. To apply this change to already existing data, please regenerate your summaries.",
    )
}

async fn action_update_readme_stats_base_url(
    state: &AppState,
    user: &User,
    form: &Form,
) -> ActionResult {
    let mut updated = user.clone();
    updated.readme_stats_base_url = Some(form.value("readme_stats_base_url"));
    if state.users.update(&updated).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, "internal sever error");
    }
    ActionResult::ok("settings updated")
}

fn parse_checkbox_bool(form: &Form, name: &str) -> Option<bool> {
    let raw = form.value(name);
    if raw.is_empty() {
        return Some(false);
    }
    if raw.eq_ignore_ascii_case("on") {
        return Some(true);
    }
    parse_bool_go(&raw)
}

async fn action_update_sharing(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let share_projects = parse_checkbox_bool(form, "share_projects");
    let share_languages = parse_checkbox_bool(form, "share_languages");
    let share_editors = parse_checkbox_bool(form, "share_editors");
    let share_oss = parse_checkbox_bool(form, "share_oss");
    let share_machines = parse_checkbox_bool(form, "share_machines");
    let share_labels = parse_checkbox_bool(form, "share_labels");
    let share_activity_chart = parse_checkbox_bool(form, "share_activity_chart");
    let max_days_raw = form.value("max_days");
    let max_days = if max_days_raw.is_empty() {
        Some(0)
    } else {
        parse_int_go(&max_days_raw).filter(|d| *d >= 0)
    };

    let (
        Some(share_projects),
        Some(share_languages),
        Some(share_editors),
        Some(share_oss),
        Some(share_machines),
        Some(share_labels),
        Some(share_activity_chart),
        Some(max_days),
    ) = (
        share_projects,
        share_languages,
        share_editors,
        share_oss,
        share_machines,
        share_labels,
        share_activity_chart,
        max_days,
    )
    else {
        return ActionResult::err(StatusCode::BAD_REQUEST, "invalid input");
    };

    let mut updated = user.clone();
    updated.share_projects = Some(share_projects);
    updated.share_languages = Some(share_languages);
    updated.share_editors = Some(share_editors);
    updated.share_oss = Some(share_oss);
    updated.share_machines = Some(share_machines);
    updated.share_labels = Some(share_labels);
    updated.share_activity_chart = Some(share_activity_chart);
    updated.share_data_max_days = Some(max_days);
    if state.users.update(&updated).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, "internal sever error");
    }
    ActionResult::ok("settings updated")
}

async fn action_toggle_wakatime(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let api_key = form.value("api_key").trim().to_string();
    let mut api_url = form.value("api_url").trim().to_string();
    if api_url == crate::services::relay::WAKATIME_API_URL || api_key.is_empty() {
        api_url.clear();
    }
    if !api_key.is_empty()
        && user
            .wakatime_access_token
            .as_deref()
            .is_some_and(|s| !s.is_empty())
    {
        return ActionResult::err(
            StatusCode::CONFLICT,
            "cannot connect via API key while being connected to WakaTime via OAuth - please disconnect first",
        );
    }
    let was_empty = user.wakatime_api_key.as_deref().unwrap_or("").is_empty();
    if was_empty && !api_key.is_empty() {
        let check_url = if api_url.is_empty() {
            crate::services::relay::WAKATIME_API_URL
        } else {
            api_url.as_str()
        };
        if crate::services::relay::validate_wakatime_url(check_url, state)
            .await
            .is_err()
            || !crate::services::relay::validate_wakatime_key(&api_key, check_url).await
        {
            return ActionResult::err(
                StatusCode::BAD_REQUEST,
                "failed to connect to WakaTime, API key or endpoint URL invalid?",
            );
        }
    }
    let mut updated = user.clone();
    updated.wakatime_api_key = if api_key.is_empty() {
        None
    } else {
        Some(api_key)
    };
    updated.wakatime_api_url = if api_url.is_empty() {
        None
    } else {
        Some(api_url)
    };
    if state.users.update(&updated).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, CRITICAL);
    }
    ActionResult::ok("Wakatime API Key updated successfully")
}

async fn action_connect_wakatime(state: &AppState, user: &User) -> ActionResult {
    if state.config.app.wakatime_client_id.is_empty()
        || state.config.app.wakatime_client_secret.is_empty()
    {
        return ActionResult::err(
            StatusCode::FORBIDDEN,
            "WakaTime OAuth is not configured on this server",
        );
    }
    if user
        .wakatime_api_key
        .as_deref()
        .is_some_and(|s| !s.is_empty())
    {
        return ActionResult::err(
            StatusCode::CONFLICT,
            "cannot connect to WakaTime via OAuth while being connected to another instance via API key - please disconnect first",
        );
    }
    let state_tok = uuid_v4();
    let _ = state
        .key_values
        .put_string(&format!("wakatime_oauth_state_{}", user.id), &state_tok)
        .await;
    let redirect_uri = format!(
        "{}{}/settings/oauth/wakatime/callback",
        state.config.public_url(),
        state.config.base_path()
    );
    let url = format!(
        "https://wakatime.com/oauth/authorize?client_id={}&response_type=code&redirect_uri={}&scope=email,read_logged_time,read_heartbeats,write_heartbeats&state={}",
        state.config.app.wakatime_client_id,
        urlencoding_simple(&redirect_uri),
        state_tok
    );
    ActionResult::redirect_to(url, false, None)
}

async fn action_disconnect_wakatime(state: &AppState, user: &User) -> ActionResult {
    let token = user.wakatime_access_token.as_deref().unwrap_or("");
    if token.is_empty() {
        return ActionResult::err(
            StatusCode::BAD_REQUEST,
            "not connected to WakaTime via OAuth",
        );
    }
    if !state.config.app.wakatime_client_id.is_empty()
        && !state.config.app.wakatime_client_secret.is_empty()
    {
        let client = http_client();
        let res = client
            .post("https://wakatime.com/oauth/revoke")
            .form(&[
                ("client_id", state.config.app.wakatime_client_id.as_str()),
                (
                    "client_secret",
                    state.config.app.wakatime_client_secret.as_str(),
                ),
                ("token", token),
            ])
            .send()
            .await;
        if let Ok(r) = res {
            let status = r.status().as_u16();
            if !(200..300).contains(&status) && !matches!(status, 400 | 401 | 403) {
                return ActionResult::err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "failed to revoke WakaTime token - please try again later",
                );
            }
        }
    }
    let mut updated = user.clone();
    updated.wakatime_access_token = None;
    updated.wakatime_refresh_token = None;
    if state.users.update(&updated).await.is_err() {
        return ActionResult::err(StatusCode::INTERNAL_SERVER_ERROR, CRITICAL);
    }
    ActionResult::ok("Successfully disconnected your WakaTime account")
}

async fn action_check_wakatime(state: &AppState, user: &User) -> ActionResult {
    let token = user.wakatime_access_token.as_deref().unwrap_or("");
    if token.is_empty() {
        return ActionResult::err(
            StatusCode::BAD_REQUEST,
            "not connected to WakaTime via OAuth",
        );
    }
    let client = http_client();
    let res = match client
        .get(format!(
            "{}/users/current",
            crate::services::relay::WAKATIME_API_URL
        ))
        .bearer_auth(token)
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => {
            return ActionResult::err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "WakaTime connection failed due to unknown error",
            );
        }
    };
    let status = res.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        let mut updated = user.clone();
        updated.wakatime_access_token = None;
        updated.wakatime_refresh_token = None;
        let _ = state.users.update(&updated).await;
        return ActionResult::err(
            StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::UNAUTHORIZED),
            "WakaTime connection failed, perhaps token was outdated. Please reconnect.",
        );
    }
    if !status.is_success() {
        return ActionResult::err(
            StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY),
            "WakaTime connection failed due to unknown error",
        );
    }
    let body: Value = res.json().await.unwrap_or(Value::Null);
    let email = body
        .pointer("/data/email")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&user.id);
    ActionResult::ok(format!(
        "Connection successful, authenticated against WakaTime as {email}."
    ))
}

async fn action_regenerate_summaries(state: &AppState, user: &User) -> ActionResult {
    if !state.aggregation.try_lock(&user.id) {
        return ActionResult::err(
            StatusCode::CONFLICT,
            "summary regeneration already in progress, please wait",
        );
    }
    let agg_state = state.clone();
    let agg_user = user.clone();
    tokio::spawn(async move {
        let res = agg_state.aggregation.regenerate_user(&agg_user).await;
        agg_state.aggregation.unlock(&agg_user.id);
        if let Err(e) = res {
            tracing::error!("failed to regenerate summaries for {}: {}", agg_user.id, e);
        }
    });
    ActionResult::accepted(
        "summaries are being regenerated - this may take a up to a couple of minutes, please come back later",
    )
}

async fn action_clear_data(state: &AppState, user: &User) -> ActionResult {
    if !state.aggregation.try_lock(&user.id) {
        return ActionResult::err(
            StatusCode::CONFLICT,
            "data deletion for this user is already in progress, try again later",
        );
    }
    let task_state = state.clone();
    let uid = user.id.clone();
    tokio::spawn(async move {
        if let Err(e) = task_state.summaries.delete_by_user(&uid).await {
            tracing::error!("failed to clear summaries for {}: {}", uid, e);
        }
        if let Err(e) = task_state.durations.delete_by_user(&uid).await {
            tracing::error!("failed to clear durations for {}: {}", uid, e);
        }
        if let Err(e) = task_state.heartbeats.delete_by_user(&uid).await {
            tracing::error!("failed to clear heartbeats for {}: {}", uid, e);
        }
        task_state.aggregation.unlock(&uid);
    });
    ActionResult::accepted("deletion in progress, this may take a couple of seconds")
}

async fn action_delete_account(state: &AppState, user: &User) -> ActionResult {
    let task_state = state.clone();
    let uid = user.id.clone();
    tokio::spawn(async move {
        if let Err(e) = task_state.users.delete_user(&uid).await {
            tracing::error!("failed to delete user {}: {}", uid, e);
        } else {
            tracing::info!("successfully deleted user {}", uid);
        }
    });
    ActionResult::redirect_to(
        state.config.cookie_path().to_string(),
        true,
        Some("Your account will be deleted in a few minutes. Sorry to see you go.".to_string()),
    )
}

async fn action_generate_invite(state: &AppState, user: &User) -> ActionResult {
    let code: String = uuid_v4().chars().take(8).collect();
    let kv_key = format!("invite_{code}");
    let kv_val = format!("{},{}", user.id, chrono::Utc::now().to_rfc3339());
    if state.key_values.put_string(&kv_key, &kv_val).await.is_err() {
        return ActionResult::err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "failed to generate invite code",
        );
    }
    let invite_link = format!("{}/signup?invite={code}", state.config.public_url());
    ActionResult::ok_with_data(
        "Successfully generated new invite code (see below)",
        json!({ "invite_code": code, "invite_link": invite_link }),
    )
}

async fn action_webauthn_delete(state: &AppState, user: &User, form: &Form) -> ActionResult {
    if state.config.security.disable_webauthn {
        return ActionResult::err(StatusCode::FORBIDDEN, "webauthn is disabled on this server");
    }
    if user.auth_type.as_deref().unwrap_or("local") != "local" {
        return ActionResult::err(
            StatusCode::BAD_REQUEST,
            "cannot delete webauthn authenticator for non-local user",
        );
    }
    let name = form.value("credential_name");
    match state.webauthn.delete_by_user_and_name(&user.id, &name).await {
        Ok(true) => ActionResult::ok("webauthn authenticator deleted successfully"),
        Ok(false) => ActionResult::err(StatusCode::NOT_FOUND, "webauthn credential not found"),
        Err(_) => ActionResult::err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not delete webauthn credential",
        ),
    }
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

async fn action_delete_mapping(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let id = match parse_int_go(&form.value("mapping_id")) {
        Some(id) => id,
        None => {
            return ActionResult::err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not delete mapping",
            );
        }
    };
    let mapping = match state.language_mappings.get_by_id(id).await {
        Ok(Some(m)) => m,
        _ => return ActionResult::err(StatusCode::NOT_FOUND, "mapping not found"),
    };
    if mapping.user_id != user.id {
        return ActionResult::err(StatusCode::FORBIDDEN, "not allowed to delete mapping");
    }
    if state.language_mappings.delete(&mapping).await.is_err() {
        return ActionResult::err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not delete mapping",
        );
    }
    ActionResult::ok("mapping deleted successfully")
}

async fn action_add_mapping(state: &AppState, user: &User, form: &Form) -> ActionResult {
    let extension = form.value("extension");
    let language = form.value("language");
    // Go indexes `extension[0]` unguarded and panics on an empty extension;
    // chi's Recoverer answers 500 with an empty body. Keep the status but avoid
    // the panic (known gap: body intentionally empty).
    if extension.is_empty() {
        return ActionResult {
            code: StatusCode::INTERNAL_SERVER_ERROR,
            success: None,
            error: None,
            data: None,
            redirect: None,
        };
    }
    let extension = extension
        .strip_prefix('.')
        .unwrap_or(&extension)
        .to_string();
    let mapping = LanguageMapping {
        id: 0,
        user_id: user.id.clone(),
        extension: Some(extension),
        language: Some(language),
    };
    if state.language_mappings.create(&mapping).await.is_err() {
        return ActionResult::err(StatusCode::CONFLICT, "mapping already exists");
    }
    ActionResult::ok("mapping added successfully")
}
