//! JSON Settings API for the Vue SPA (`frontend/src/pages/SettingsView.vue`).
//!
//! Keeps the Go-parity HTML form handler (`routes/web/settings.rs`) untouched
//! while exposing a typed JSON read surface (`GET /api/settings`) and a JSON
//! action dispatcher (`POST /api/settings/action`).

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::http::HeaderValue;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

use crate::middlewares::authenticate::AuthUser;
use crate::models::User;
use crate::routes::web::settings::{ActionOutcome, execute_action};
use crate::state::AppState;
use crate::utils::cookie::{self, AUTH_COOKIE_NAME};
use crate::utils::form::Form;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/settings", get(get_settings))
        .route("/settings/action", post(post_action))
}

fn user_settings_json(u: &User) -> Value {
    json!({
        "id": u.id,
        "email": u.email.clone().unwrap_or_default(),
        "api_key": u.api_key.clone().unwrap_or_default(),
        "is_admin": u.is_admin.unwrap_or(false),
        "auth_type": u.auth_type.clone().unwrap_or_else(|| "local".to_string()),
        "location": u.location.clone().unwrap_or_default(),
        "start_of_week": u.start_of_week_day(),
        "reports_weekly": u.reports_weekly.unwrap_or(false),
        "public_leaderboard": u.public_leaderboard.unwrap_or(false),
        "exclude_unknown_projects": u.exclude_unknown_projects.unwrap_or(false),
        "heartbeats_timeout_sec": u.heartbeats_timeout_sec.unwrap_or(600),
        "heartbeats_timeout_min": u.heartbeats_timeout_sec.unwrap_or(600) / 60,
        "readme_stats_base_url": u.readme_stats_base_url.clone().unwrap_or_default(),
        "share_data_max_days": u.share_data_max_days.unwrap_or(0),
        "share_projects": u.share_projects.unwrap_or(false),
        "share_languages": u.share_languages.unwrap_or(false),
        "share_editors": u.share_editors.unwrap_or(false),
        "share_oss": u.share_oss.unwrap_or(false),
        "share_machines": u.share_machines.unwrap_or(false),
        "share_labels": u.share_labels.unwrap_or(false),
        "share_activity_chart": u.share_activity_chart.unwrap_or(false),
        "wakatime_connected": crate::services::relay::wakatime_auth_header(u).is_some(),
        "wakatime_api_url": u.wakatime_api_url.clone().unwrap_or_default(),
        "wakatime_oauth": u.wakatime_access_token.as_deref().is_some_and(|s| !s.is_empty()),
        "wakatime_has_api_key": u.wakatime_api_key.as_deref().is_some_and(|s| !s.is_empty()),
        "has_data": u.has_data,
        "subscribed_until": u.subscribed_until,
    })
}

/// `GET /api/settings`: return the authenticated user's full settings state.
async fn get_settings(State(state): State<AppState>, AuthUser(user): AuthUser<false>) -> Response {
    let api_keys = state
        .api_keys
        .get_by_user(&user.id)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|k| {
            json!({
                "api_key": k.api_key,
                "label": k.label.unwrap_or_default(),
                "read_only": k.readonly,
            })
        })
        .collect::<Vec<_>>();

    let aliases = state
        .aliases
        .get_by_user(&user.id)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|a| {
            json!({
                "id": a.id,
                "type": a.r#type,
                "key": a.key,
                "value": a.value,
            })
        })
        .collect::<Vec<_>>();

    let labels = state
        .project_labels
        .get_by_user(&user.id)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|l| {
            json!({
                "id": l.id,
                "project_key": l.project_key.unwrap_or_default(),
                "label": l.label.unwrap_or_default(),
            })
        })
        .collect::<Vec<_>>();

    let mappings = state
        .language_mappings
        .get_by_user(&user.id)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id,
                "extension": m.extension.unwrap_or_default(),
                "language": m.language.unwrap_or_default(),
            })
        })
        .collect::<Vec<_>>();

    let mut projects = state
        .heartbeats
        .distinct_projects(&user.id)
        .await
        .unwrap_or_default();
    projects.sort();

    let first_data_ms = state
        .heartbeats
        .get_first_by_user(&user.id)
        .await
        .ok()
        .flatten();

    let oidc_providers = state
        .config
        .security
        .oidc
        .iter()
        .map(|p| {
            json!({
                "name": p.name,
                "display_name": if p.display_name.is_empty() { &p.name } else { &p.display_name },
            })
        })
        .collect::<Vec<_>>();

    (
        StatusCode::OK,
        Json(json!({
            "user": user_settings_json(&user),
            "api_keys": api_keys,
            "aliases": aliases,
            "labels": labels,
            "mappings": mappings,
            "projects": projects,
            "first_data_ms": first_data_ms,
            "features": {
                "mail_enabled": state.config.mail.enabled,
                "webauthn_enabled": !state.config.security.disable_webauthn,
                "wakatime_oauth_enabled": !state.config.app.wakatime_client_id.is_empty()
                    && !state.config.app.wakatime_client_secret.is_empty(),
                "import_enabled": state.config.app.import_enabled,
                "invite_codes": state.config.security.invite_codes,
                "leaderboard_enabled": state.config.app.leaderboard_enabled,
                "data_retention_months": state.config.app.data_retention_months,
                "support_contact": state.config.app.support_contact,
                "oidc_providers": oidc_providers,
            },
        })),
    )
        .into_response()
}

/// Converts a JSON object (string/bool/number/array values) into the `Form`
/// representation shared with `routes/web/settings.rs`.
fn json_to_form(body: &Value) -> Form {
    let mut pairs: Vec<(String, String)> = Vec::new();
    if let Some(map) = body.as_object() {
        for (k, v) in map {
            match v {
                Value::String(s) => pairs.push((k.clone(), s.clone())),
                Value::Bool(b) => pairs.push((k.clone(), b.to_string())),
                Value::Number(n) => pairs.push((k.clone(), n.to_string())),
                Value::Array(arr) => {
                    for item in arr {
                        match item {
                            Value::String(s) => pairs.push((k.clone(), s.clone())),
                            Value::Number(n) => pairs.push((k.clone(), n.to_string())),
                            Value::Bool(b) => pairs.push((k.clone(), b.to_string())),
                            _ => {}
                        }
                    }
                }
                Value::Null => {}
                other => pairs.push((k.clone(), other.to_string())),
            }
        }
    }
    let encoded = pairs
        .iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                url_encode(k),
                url_encode(v)
            )
        })
        .collect::<Vec<_>>()
        .join("&");
    Form::parse(encoded.as_bytes())
}

fn url_encode(s: &str) -> String {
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

/// `POST /api/settings/action`: execute any settings action via JSON.
async fn post_action(
    State(state): State<AppState>,
    AuthUser(user): AuthUser<true>,
    Json(body): Json<Value>,
) -> Response {
    let form = json_to_form(&body);
    let outcome = execute_action(&state, &user, &form).await;
    match outcome {
        ActionOutcome::Result {
            code,
            success,
            error,
            data,
        } => {
            let ok = code.is_success() || code == StatusCode::ACCEPTED;
            let message = success.or(error).unwrap_or_default();
            let mut payload = json!({
                "ok": ok,
                "message": message,
            });
            if let Some(extra) = data {
                if let (Some(obj), Some(extra_obj)) = (payload.as_object_mut(), extra.as_object()) {
                    for (k, v) in extra_obj {
                        obj.insert(k.clone(), v.clone());
                    }
                }
            }
            (code, Json(payload)).into_response()
        }
        ActionOutcome::Redirect {
            location,
            clear_auth,
            flash,
        } => {
            let mut resp = (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "message": flash.unwrap_or_default(),
                    "redirect": location,
                    "logged_out": clear_auth,
                })),
            )
                .into_response();
            if clear_auth {
                if let Ok(hv) =
                    HeaderValue::from_str(&cookie::build_clear_cookie(&state.config, AUTH_COOKIE_NAME))
                {
                    resp.headers_mut().append(SET_COOKIE, hv);
                }
            }
            resp
        }
    }
}
