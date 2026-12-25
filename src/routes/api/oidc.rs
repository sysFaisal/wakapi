//! OpenID Connect (OIDC) SSO routes (port of Go `routes/login.go` OIDC flow).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::header::{LOCATION, SET_COOKIE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::OidcProviderConfig;
use crate::models::User;
use crate::state::AppState;
use crate::utils::cookie::{
    self, AUTH_COOKIE_NAME, OIDC_ID_TOKEN_COOKIE_NAME, OIDC_PROVIDER_COOKIE_NAME,
    OIDC_REFRESH_TOKEN_COOKIE_NAME,
};
use crate::utils::{password, uuid_v4, valid_username};

#[derive(Debug, Clone, Deserialize, Serialize)]
struct OidcDiscovery {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    #[serde(default)]
    userinfo_endpoint: String,
}

static DISCOVERY_CACHE: Mutex<Option<HashMap<String, OidcDiscovery>>> = Mutex::new(None);

pub fn api_router() -> Router<AppState> {
    Router::new().route("/auth/oidc/providers", get(list_providers))
}

pub fn web_router() -> Router<AppState> {
    Router::new()
        .route("/oidc/{provider}/login", get(oidc_login))
        .route("/oidc/{provider}/callback", get(oidc_callback))
}

async fn list_providers(State(state): State<AppState>) -> Response {
    let providers: Vec<Value> = state
        .config
        .security
        .oidc
        .iter()
        .map(|p| {
            json!({
                "name": p.name,
                "display_name": if p.display_name.is_empty() { &p.name } else { &p.display_name },
                "login_url": format!("{}/oidc/{}/login", state.config.base_path(), p.name),
            })
        })
        .collect();
    (StatusCode::OK, Json(json!({ "providers": providers }))).into_response()
}

fn find_provider<'a>(state: &'a AppState, name: &str) -> Option<&'a OidcProviderConfig> {
    state
        .config
        .security
        .oidc
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))
}

fn build_client(insecure: bool) -> &'static reqwest::Client {
    use std::sync::OnceLock;
    static STRICT: OnceLock<reqwest::Client> = OnceLock::new();
    static INSECURE: OnceLock<reqwest::Client> = OnceLock::new();
    let slot = if insecure { &INSECURE } else { &STRICT };
    slot.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .danger_accept_invalid_certs(insecure)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

async fn fetch_discovery(
    provider: &OidcProviderConfig,
    insecure: bool,
) -> Result<OidcDiscovery, String> {
    {
        if let Ok(guard) = DISCOVERY_CACHE.lock() {
            if let Some(cache) = guard.as_ref() {
                if let Some(doc) = cache.get(&provider.endpoint) {
                    return Ok(doc.clone());
                }
            }
        }
    }
    let url = format!(
        "{}/.well-known/openid-configuration",
        provider.endpoint.trim_end_matches('/')
    );
    let doc: OidcDiscovery = build_client(insecure)
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("discovery request failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("discovery status error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("discovery decode failed: {e}"))?;

    if let Ok(mut guard) = DISCOVERY_CACHE.lock() {
        guard
            .get_or_insert_with(HashMap::new)
            .insert(provider.endpoint.clone(), doc.clone());
    }
    Ok(doc)
}

fn url_enc(s: &str) -> String {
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

async fn oidc_login(State(state): State<AppState>, Path(provider_name): Path<String>) -> Response {
    let Some(provider) = find_provider(&state, &provider_name) else {
        return (StatusCode::NOT_FOUND, "unknown oidc provider").into_response();
    };
    let doc = match fetch_discovery(provider, state.config.security.oidc_insecure).await {
        Ok(d) => d,
        Err(e) => {
            tracing::error!("oidc discovery error for {}: {}", provider.name, e);
            return (StatusCode::BAD_GATEWAY, "oidc provider discovery failed").into_response();
        }
    };
    let state_tok = uuid_v4();
    let nonce = uuid_v4();
    let kv_key = format!("oidc_state_{state_tok}");
    let kv_val = format!(
        "{},{},{}",
        provider.name,
        nonce,
        chrono::Utc::now().timestamp()
    );
    if state.key_values.put_string(&kv_key, &kv_val).await.is_err() {
        return (StatusCode::INTERNAL_SERVER_ERROR, "failed to store oidc state").into_response();
    }
    let redirect_uri = format!(
        "{}{}/oidc/{}/callback",
        state.config.public_url(),
        state.config.base_path(),
        provider.name
    );
    let url = format!(
        "{}?client_id={}&response_type=code&scope={}&redirect_uri={}&state={}&nonce={}",
        doc.authorization_endpoint,
        url_enc(&provider.client_id),
        url_enc("openid email profile"),
        url_enc(&redirect_uri),
        url_enc(&state_tok),
        url_enc(&nonce)
    );
    (StatusCode::FOUND, [(LOCATION, url)], String::new()).into_response()
}

fn decode_jwt_payload(jwt: &str) -> Result<Value, String> {
    let parts: Vec<&str> = jwt.split('.').collect();
    if parts.len() != 3 {
        return Err("invalid jwt format".to_string());
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(parts[1])
        .map_err(|e| format!("invalid jwt base64: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("invalid jwt json: {e}"))
}

fn sanitize_username(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if valid_username(&cleaned) {
        cleaned
    } else {
        format!("oidc_{}", &uuid_v4()[..8])
    }
}

async fn oidc_callback(
    State(state): State<AppState>,
    Path(provider_name): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let Some(provider) = find_provider(&state, &provider_name).cloned() else {
        return (StatusCode::NOT_FOUND, "unknown oidc provider").into_response();
    };
    let code = params.get("code").map(String::as_str).unwrap_or("");
    let state_tok = params.get("state").map(String::as_str).unwrap_or("");
    if code.is_empty() || state_tok.is_empty() {
        return (StatusCode::BAD_REQUEST, "missing code or state").into_response();
    }
    let kv_key = format!("oidc_state_{state_tok}");
    let stored = state
        .key_values
        .get_string(&kv_key)
        .await
        .ok()
        .flatten()
        .and_then(|kv| kv.value)
        .unwrap_or_default();
    let _ = state.key_values.delete_string(&kv_key).await;

    let parts: Vec<&str> = stored.split(',').collect();
    if parts.len() != 3 || !parts[0].eq_ignore_ascii_case(&provider.name) {
        return (StatusCode::BAD_REQUEST, "invalid oidc state").into_response();
    }
    let expected_nonce = parts[1];
    let created_ts: i64 = parts[2].parse().unwrap_or(0);
    if chrono::Utc::now().timestamp() - created_ts > 600 {
        return (StatusCode::BAD_REQUEST, "oidc state expired").into_response();
    }

    let doc = match fetch_discovery(&provider, state.config.security.oidc_insecure).await {
        Ok(d) => d,
        Err(e) => {
            tracing::error!("oidc discovery failed: {e}");
            return (StatusCode::BAD_GATEWAY, "oidc discovery failed").into_response();
        }
    };
    let redirect_uri = format!(
        "{}{}/oidc/{}/callback",
        state.config.public_url(),
        state.config.base_path(),
        provider.name
    );

    let token_resp = match build_client(state.config.security.oidc_insecure)
        .post(&doc.token_endpoint)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri.as_str()),
            ("client_id", provider.client_id.as_str()),
            ("client_secret", provider.client_secret.as_str()),
        ])
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("oidc token exchange failed: {e}");
            return (StatusCode::BAD_GATEWAY, "oidc token exchange failed").into_response();
        }
    };
    if !token_resp.status().is_success() {
        return (StatusCode::UNAUTHORIZED, "oidc token exchange rejected").into_response();
    }
    let tokens: Value = match token_resp.json().await {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_GATEWAY, "invalid oidc token response").into_response(),
    };
    let id_token = tokens
        .get("id_token")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let refresh_token = tokens
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if id_token.is_empty() {
        return (StatusCode::UNAUTHORIZED, "missing id_token").into_response();
    }
    // Token came directly from the IdP token endpoint over TLS (OIDC Core §3.1.3.7).
    let claims = match decode_jwt_payload(id_token) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("oidc id_token decode error: {e}");
            return (StatusCode::UNAUTHORIZED, "invalid id_token").into_response();
        }
    };

    let now = chrono::Utc::now().timestamp();
    if let Some(exp) = claims.get("exp").and_then(|v| v.as_i64()) {
        if exp < now {
            return (StatusCode::UNAUTHORIZED, "id_token expired").into_response();
        }
    }
    let aud_ok = match claims.get("aud") {
        Some(Value::String(s)) => s == &provider.client_id,
        Some(Value::Array(arr)) => arr
            .iter()
            .any(|v| v.as_str() == Some(provider.client_id.as_str())),
        _ => false,
    };
    if !aud_ok {
        return (StatusCode::UNAUTHORIZED, "id_token audience mismatch").into_response();
    }
    if let Some(nonce) = claims.get("nonce").and_then(|v| v.as_str()) {
        if nonce != expected_nonce {
            return (StatusCode::UNAUTHORIZED, "id_token nonce mismatch").into_response();
        }
    }

    let sub = claims
        .get("sub")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if sub.is_empty() {
        return (StatusCode::UNAUTHORIZED, "missing sub claim").into_response();
    }
    let email = claims
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let user = match state.users.get_user_by_sub(&provider.name, &sub).await {
        Ok(Some(u)) => u,
        Ok(None) => {
            if !state.config.security.oidc_allow_signup {
                return (
                    StatusCode::FORBIDDEN,
                    "oidc user registration is disabled on this server",
                )
                    .into_response();
            }
            let claim_name = if provider.username_claim.is_empty() {
                "preferred_username"
            } else {
                provider.username_claim.as_str()
            };
            let raw_name = claims
                .get(claim_name)
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| email.split('@').next().filter(|s| !s.is_empty()))
                .unwrap_or(&sub);
            let username = sanitize_username(raw_name);
            let rand_pw = uuid_v4();
            let pw_hash =
                password::hash_password(&rand_pw, &state.config.security.password_salt)
                    .unwrap_or_default();
            let num_users = state.users.count().await.unwrap_or(0);
            let new_user = User {
                id: username,
                api_key: Some(uuid_v4()),
                email: if email.is_empty() { None } else { Some(email) },
                auth_type: Some(provider.name.clone()),
                sub: Some(sub),
                is_admin: Some(num_users == 0),
                webauthn_id: Some(uuid_v4()),
                ..Default::default()
            };
            match state.users.create_or_get(&new_user, &pw_hash).await {
                Ok((u, _)) => u,
                Err(e) => {
                    tracing::error!("oidc user creation failed: {e}");
                    return (StatusCode::INTERNAL_SERVER_ERROR, "failed to create user")
                        .into_response();
                }
            }
        }
        Err(e) => {
            tracing::error!("oidc user lookup failed: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "user lookup failed").into_response();
        }
    };

    let stored_pw = user.password.clone().unwrap_or_default();
    let auth_val = match cookie::create_auth_cookie(&state.config, &user.id, &stored_pw) {
        Ok(v) => v,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "cookie error").into_response(),
    };
    let target = state.config.cookie_path().to_string();
    let mut resp = (StatusCode::FOUND, [(LOCATION, target)], String::new()).into_response();
    let max_age = state.config.security.cookie_max_age;
    for (name, val) in [
        (AUTH_COOKIE_NAME, auth_val),
        (OIDC_PROVIDER_COOKIE_NAME, provider.name),
        (OIDC_ID_TOKEN_COOKIE_NAME, id_token.to_string()),
        (OIDC_REFRESH_TOKEN_COOKIE_NAME, refresh_token.to_string()),
    ] {
        if val.is_empty() {
            continue;
        }
        if let Ok(hv) = HeaderValue::from_str(&cookie::build_set_cookie(&state.config, name, &val, max_age)) {
            resp.headers_mut().append(SET_COOKIE, hv);
        }
    }
    let _ = Arc::new(()); // keep import note tidy
    resp
}
