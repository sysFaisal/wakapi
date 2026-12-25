//! JSON auth API for the Vue frontend (`frontend/`).
//!
//! The Go-compatible form endpoints in `routes/web/auth.rs` stay untouched
//! (they are parity-tested against Go). This module is an additive,
//! JSON-speaking surface consumed by the SPA: login, signup, logout,
//! current user, and a captcha image endpoint.

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::header::{CONTENT_TYPE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine;
use serde_json::{Value, json};

use crate::middlewares::cookie_auth::Principal;
use crate::models::User;
use crate::state::AppState;
use crate::utils::cookie::{
    self, AUTH_COOKIE_NAME, OIDC_ID_TOKEN_COOKIE_NAME, OIDC_PROVIDER_COOKIE_NAME,
    OIDC_REFRESH_TOKEN_COOKIE_NAME, SESSION_COOKIE_NAME,
};
use crate::utils::{password, uuid_v4};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/config", get(auth_config))
        .route("/auth/login", post(login))
        .route("/auth/signup", post(signup))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
        .route("/auth/captcha", get(captcha))
        .route("/auth/reset-password", post(reset_password))
        .route("/auth/set-password", post(set_password))
}

fn json_err(status: StatusCode, message: &str) -> Response {
    (
        status,
        [(CONTENT_TYPE, "application/json")],
        json!({"error": message}).to_string(),
    )
        .into_response()
}

fn user_json(u: &User) -> Value {
    json!({
        "id": u.id,
        "email": u.email,
        "api_key": u.api_key,
        "is_admin": u.is_admin,
        "location": u.location,
        "public_leaderboard": u.public_leaderboard,
    })
}

/// Resolves the client IP for rate-limiting, trusting proxy headers only when
/// the direct TCP peer matches `security.trust_reverse_proxy_ips`.
fn client_ip(state: &AppState, headers: &HeaderMap, peer: Option<std::net::IpAddr>) -> String {
    if let Some(peer_ip) = peer {
        if state.config.is_trusted_proxy(peer_ip) {
            for name in ["x-real-ip", "x-forwarded-for"] {
                if let Some(v) = headers.get(name).and_then(|v| v.to_str().ok()) {
                    let first = v.split(',').next().unwrap_or("").trim();
                    if !first.is_empty() {
                        return first.to_string();
                    }
                }
            }
        }
        return peer_ip.to_string();
    }
    "local".to_string()
}

fn auth_cookie_header(state: &AppState, user: &User) -> Option<String> {
    let stored = user.password.clone().unwrap_or_default();
    let value = cookie::create_auth_cookie(&state.config, &user.id, &stored).ok()?;
    Some(cookie::build_set_cookie(
        &state.config,
        AUTH_COOKIE_NAME,
        &value,
        state.config.security.cookie_max_age,
    ))
}

// ---------------------------------------------------------------------------
// GET /api/auth/config
// ---------------------------------------------------------------------------

async fn auth_config(State(state): State<AppState>) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "allow_signup": state.config.security.allow_signup,
            "disable_local_auth": state.config.security.disable_local_auth,
            "invite_codes": state.config.security.invite_codes,
            "signup_captcha": state.config.security.signup_captcha,
        })),
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// POST /api/auth/login
// ---------------------------------------------------------------------------

async fn login(
    State(state): State<AppState>,
    crate::middlewares::authenticate::PeerIp(peer): crate::middlewares::authenticate::PeerIp,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let (limit, window) = state.config.login_rate();
    let key = format!("login:{}", client_ip(&state, &headers, peer));
    if !state.rate_limiter.allow(&key, limit, window) {
        return json_err(StatusCode::TOO_MANY_REQUESTS, "too many requests");
    }
    let username = body.get("username").and_then(|v| v.as_str()).unwrap_or("");
    let plain = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
    if username.is_empty() || plain.is_empty() {
        return json_err(StatusCode::BAD_REQUEST, "missing parameters");
    }
    if state.config.security.disable_local_auth {
        return json_err(
            StatusCode::FORBIDDEN,
            "local authentication is disabled on this server",
        );
    }

    let user = match state.users.get_user_by_id(username).await {
        Ok(Some(u)) => Some(u),
        _ => state.users.get_user_by_email(username).await.ok().flatten(),
    };
    let Some(user) = user else {
        return json_err(StatusCode::UNAUTHORIZED, "invalid credentials");
    };
    let stored = user.password.clone().unwrap_or_default();
    if !password::compare_password(&stored, plain, &state.config.security.password_salt) {
        return json_err(StatusCode::UNAUTHORIZED, "invalid credentials");
    }

    let mut user = user;
    let cookie = match auth_cookie_header(&state, &user) {
        Some(c) => c,
        None => return json_err(StatusCode::INTERNAL_SERVER_ERROR, "internal server error"),
    };
    user.last_logged_in_at = Some(chrono::Utc::now().timestamp_millis());
    let _ = state.users.update(&user).await;

    let mut resp = (StatusCode::OK, Json(json!({"user": user_json(&user)}))).into_response();
    if let Ok(hv) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().append(SET_COOKIE, hv);
    }
    resp
}

// ---------------------------------------------------------------------------
// POST /api/auth/signup
// ---------------------------------------------------------------------------

async fn signup(
    State(state): State<AppState>,
    crate::middlewares::authenticate::PeerIp(peer): crate::middlewares::authenticate::PeerIp,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let (limit, window) = state.config.signup_rate();
    let key = format!("signup:{}", client_ip(&state, &headers, peer));
    if !state.rate_limiter.allow(&key, limit, window) {
        return json_err(StatusCode::TOO_MANY_REQUESTS, "too many requests");
    }

    let s = |name: &str| -> String {
        body.get(name)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let username = s("username");
    let email = s("email");
    let plain = s("password");
    let repeat = {
        let r = s("password_repeat");
        if r.is_empty() { plain.clone() } else { r }
    };
    let location = s("location");
    let captcha_id = s("captcha_id");
    let captcha = s("captcha");
    let invite_code = s("invite_code");

    if !state.config.security.allow_signup
        && (!state.config.security.invite_codes || invite_code.is_empty())
    {
        return json_err(
            StatusCode::FORBIDDEN,
            "registration is disabled on this server",
        );
    }
    if state.config.security.disable_local_auth {
        return json_err(
            StatusCode::FORBIDDEN,
            "local authentication is disabled on this server",
        );
    }

    // Invite code: consume the key, then reject when older than 24h.
    let mut invited_by = String::new();
    if !invite_code.is_empty() {
        let kv_key = format!("invite_{invite_code}");
        let mut expired = true;
        if let Ok(Some(kv)) = state.key_values.get_string(&kv_key).await {
            if let Some(value) = kv.value.as_deref().filter(|v| !v.is_empty()) {
                if let Some((user, date)) = value.split_once(',') {
                    invited_by = user.to_string();
                    if let Some(at) = chrono::DateTime::parse_from_rfc3339(date).ok() {
                        expired = chrono::Utc::now().signed_duration_since(at)
                            > chrono::Duration::hours(24);
                    }
                }
                let _ = state.key_values.delete_string(&kv_key).await;
            }
        }
        if expired {
            return json_err(StatusCode::FORBIDDEN, "invite code invalid or expired");
        }
    }

    if !crate::utils::valid_username(&username)
        || !crate::utils::valid_email(&email)
        || !crate::utils::valid_password(&plain)
        || plain != repeat
        || (state.config.security.signup_captcha
            && !crate::utils::captcha::verify_string(&captcha_id, &captcha))
    {
        let message = if !crate::utils::valid_username(&username) {
            "User name is invalid"
        } else {
            "invalid parameters"
        };
        return json_err(StatusCode::BAD_REQUEST, message);
    }

    let num_users = state.users.count().await.unwrap_or(0);
    let hash = match password::hash_password(&plain, &state.config.security.password_salt) {
        Ok(h) => h,
        Err(_) => {
            return json_err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to create new user",
            );
        }
    };
    let user = User {
        id: username.clone(),
        api_key: Some(uuid_v4()),
        email: if email.is_empty() { None } else { Some(email) },
        location: Some(location),
        is_admin: Some(num_users == 0),
        invited_by: if invited_by.is_empty() {
            None
        } else {
            Some(invited_by)
        },
        webauthn_id: Some(uuid_v4()),
        auth_type: Some("local".to_string()),
        ..Default::default()
    };
    match state.users.create_or_get(&user, &hash).await {
        Ok((created, true)) => {
            let mut resp = (
                StatusCode::CREATED,
                Json(json!({"user": user_json(&created)})),
            )
                .into_response();
            if let Some(c) = auth_cookie_header(&state, &created) {
                if let Ok(hv) = HeaderValue::from_str(&c) {
                    resp.headers_mut().append(SET_COOKIE, hv);
                }
            }
            resp
        }
        Ok((_, false)) => json_err(StatusCode::CONFLICT, "user already existing"),
        Err(e) => {
            tracing::error!("signup create_or_get failed: {e}");
            json_err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to create new user",
            )
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/auth/me
// ---------------------------------------------------------------------------

async fn me(
    State(state): State<AppState>,
    headers: HeaderMap,
    connect: axum::extract::ConnectInfo<std::net::SocketAddr>,
    principal: Option<axum::extract::Extension<Principal>>,
) -> Response {
    if let Some(axum::extract::Extension(Principal(user))) = principal {
        return (StatusCode::OK, Json(json!({"user": user_json(&user)}))).into_response();
    }
    if let Some(user) = crate::middlewares::authenticate::try_trusted_header_user_with_ip(
        &state,
        &headers,
        Some(connect.0.ip()),
    )
    .await
    {
        return (StatusCode::OK, Json(json!({"user": user_json(&user)}))).into_response();
    }
    json_err(StatusCode::UNAUTHORIZED, "401 unauthorized")
}

// ---------------------------------------------------------------------------
// POST /api/auth/logout
// ---------------------------------------------------------------------------

async fn logout(State(state): State<AppState>) -> Response {
    let mut resp = (StatusCode::OK, Json(json!({"ok": true}))).into_response();
    for name in [
        AUTH_COOKIE_NAME,
        SESSION_COOKIE_NAME,
        OIDC_ID_TOKEN_COOKIE_NAME,
        OIDC_REFRESH_TOKEN_COOKIE_NAME,
        OIDC_PROVIDER_COOKIE_NAME,
    ] {
        if let Ok(hv) = HeaderValue::from_str(&cookie::build_clear_cookie(&state.config, name)) {
            resp.headers_mut().append(SET_COOKIE, hv);
        }
    }
    resp
}

// ---------------------------------------------------------------------------
// GET /api/auth/captcha
// ---------------------------------------------------------------------------

async fn captcha(State(state): State<AppState>) -> Response {
    let id = crate::utils::captcha::new_captcha();
    let image = crate::utils::captcha::render_png(&id).unwrap_or_default();
    let mut resp = (
        StatusCode::OK,
        Json(json!({
            "id": id,
            "image": format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(image)
            ),
            "required": state.config.security.signup_captcha,
        })),
    )
        .into_response();
    // No-store so a fresh captcha id is always fetched with the form.
    resp.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    resp
}

// ---------------------------------------------------------------------------
// POST /api/auth/reset-password
// ---------------------------------------------------------------------------

async fn reset_password(
    State(state): State<AppState>,
    crate::middlewares::authenticate::PeerIp(peer): crate::middlewares::authenticate::PeerIp,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let (limit, window) = state.config.password_reset_rate();
    let key = format!("reset:{}", client_ip(&state, &headers, peer));
    if !state.rate_limiter.allow(&key, limit, window) {
        return json_err(StatusCode::TOO_MANY_REQUESTS, "too many requests");
    }
    if state.config.security.disable_local_auth {
        return json_err(
            StatusCode::FORBIDDEN,
            "local authentication is disabled on this server",
        );
    }
    if !state.mail.is_enabled() {
        return json_err(
            StatusCode::FORBIDDEN,
            "mail delivery is disabled on this server",
        );
    }
    let email = body
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if !crate::utils::valid_email(email) || email.is_empty() {
        return json_err(StatusCode::BAD_REQUEST, "invalid e-mail address");
    }

    if let Ok(Some(mut user)) = state.users.get_user_by_email(email).await {
        if user.auth_type.as_deref().unwrap_or("local") == "local" {
            let token = uuid_v4();
            user.reset_token = Some(token.clone());
            if state.users.update(&user).await.is_ok() {
                if let Err(e) = state.mail.send_password_reset(&user, &token).await {
                    tracing::error!("failed to send password reset mail to {}: {}", user.id, e);
                }
            }
        }
    }

    // Always return 200 to prevent account enumeration.
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "message": "If an account with that e-mail exists, a reset link has been sent."
        })),
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// POST /api/auth/set-password
// ---------------------------------------------------------------------------

async fn set_password(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let token = body
        .get("token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let plain = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
    let repeat = body
        .get("password_repeat")
        .and_then(|v| v.as_str())
        .unwrap_or(plain);

    if token.is_empty() || !crate::utils::valid_password(plain) || plain != repeat {
        return json_err(StatusCode::BAD_REQUEST, "invalid parameters");
    }
    let Some(mut user) = state
        .users
        .get_user_by_reset_token(token)
        .await
        .ok()
        .flatten()
    else {
        return json_err(StatusCode::UNAUTHORIZED, "invalid or expired reset token");
    };
    let hash = match password::hash_password(plain, &state.config.security.password_salt) {
        Ok(h) => h,
        Err(_) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, "failed to update password"),
    };
    user.password = Some(hash);
    user.reset_token = None;
    if state.users.update(&user).await.is_err() {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, "failed to update password");
    }
    (
        StatusCode::OK,
        Json(json!({"ok": true, "message": "password was updated successfully"})),
    )
        .into_response()
}
