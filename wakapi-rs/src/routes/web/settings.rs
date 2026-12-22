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
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::middlewares::authenticate::WebUser;
use crate::models::{ApiKey, LanguageMapping, ProjectLabel, User};
use crate::state::AppState;
use crate::utils::cookie::{self, SESSION_COOKIE_NAME};
use crate::utils::form::Form;
use crate::utils::{parse_bool_go, parse_int_go, password, uuid_v4, valid_email, valid_timezone};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/settings", get(index).post(post_index))
        .route("/settings/", get(index).post(post_index))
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

/// Go `actionResult`: `code` -1 means "responded itself" (unused in Fase 4).
struct ActionResult {
    code: StatusCode,
    success: Option<String>,
    error: Option<String>,
}

impl ActionResult {
    fn ok(msg: impl Into<String>) -> Self {
        Self {
            code: StatusCode::OK,
            success: Some(msg.into()),
            error: None,
        }
    }

    fn err(code: StatusCode, msg: impl Into<String>) -> Self {
        Self {
            code,
            success: None,
            error: Some(msg.into()),
        }
    }
}

const CRITICAL: &str = "a critical error has occurred, sorry";

/// Go `PostIndex`: dispatch `action` (removed from the form first).
async fn post_index(State(state): State<AppState>, user: WebUser, body: Bytes) -> Response {
    let form = Form::parse(&body);
    let action = form.value("action");
    let result = match action.as_str() {
        "update_user" => action_update_user(&state, &user.0, &form).await,
        "change_password" => action_change_password(&state, &user.0, &form).await,
        "reset_apikey" => action_reset_api_key(&state, &user.0).await,
        "add_api_key" => action_add_api_key(&state, &user.0, &form).await,
        "delete_api_key" => action_delete_api_key(&state, &user.0, &form).await,
        "add_alias" => action_add_alias(&state, &user.0, &form).await,
        "delete_alias" => action_delete_alias(&state, &user.0, &form).await,
        "add_label" => action_add_label(&state, &user.0, &form).await,
        "delete_label" => action_delete_label(&state, &user.0, &form).await,
        "add_mapping" => action_add_mapping(&state, &user.0, &form).await,
        "delete_mapping" => action_delete_mapping(&state, &user.0, &form).await,
        "import_wakatime" => action_import_wakatime(&state, &user.0, &form).await,
        _ => ActionResult::err(StatusCode::BAD_REQUEST, "unknown action requests"),
    };

    let message = result
        .success
        .clone()
        .or(result.error.clone())
        .unwrap_or_default();
    (
        result.code,
        [(CONTENT_TYPE, "text/html; charset=utf-8")],
        format!("{message}\n"),
    )
        .into_response()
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
        return ActionResult {
            code: StatusCode::ACCEPTED,
            success: Some(
                "user updated successfully, your summaries are being regenerated to match \
                 your new time zone - this may take up to a couple of minutes"
                    .to_string(),
            ),
            error: None,
        };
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
            }
            Err(e) => tracing::error!("wakatime import for user {} failed: {}", task_user.id, e),
        }
    });

    let value = now.to_rfc3339();
    if let Err(e) = state.key_values.put_string(&last_import_key, &value).await {
        tracing::error!("failed to store last import timestamp: {}", e);
    }

    ActionResult {
        code: StatusCode::ACCEPTED,
        success: Some(
            "Import started. This will take several minutes. Please check back later.".to_string(),
        ),
        error: None,
    }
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
