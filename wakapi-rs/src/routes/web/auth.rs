//! Port of Go `routes/login.go` (signup/login/logout), `routes/setup.go`
//! (GET setup instructions) and the first-user admin rule from
//! `services/user.go`.
//!
//! HTML templates are Fase 5. Handlers therefore return minimal
//! `text/html` bodies while preserving Go's status codes, redirect targets,
//! Set-Cookie order/attributes and form validation exactly.

use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::{CONTENT_TYPE, LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};

use crate::middlewares::cookie_auth::{Principal, try_user_by_cookie};
use crate::models::User;
use crate::state::AppState;
use crate::utils::cookie::{
    self, AUTH_COOKIE_NAME, OIDC_ID_TOKEN_COOKIE_NAME, OIDC_PROVIDER_COOKIE_NAME,
    OIDC_REFRESH_TOKEN_COOKIE_NAME, SESSION_COOKIE_NAME,
};
use crate::utils::form::Form;
use crate::utils::rate_limit::too_many_requests;
use crate::utils::{password, uuid_v4};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", get(login_index).post(post_login))
        .route("/signup", get(signup_index).post(post_signup))
        .route("/logout", post(post_logout))
        .route("/logout/", post(post_logout))
        .route("/setup", get(setup_index).post(post_setup))
        .route("/setup/", get(setup_index).post(post_setup))
        .route("/unsubscribe", get(unsubscribe))
}

async fn unsubscribe(
    State(state): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let token = params.get("token").map(|s| s.trim()).unwrap_or("");
    if token.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            [(CONTENT_TYPE, "text/html; charset=utf-8")],
            "missing unsubscribe token\n",
        )
            .into_response();
    }
    if let Ok(Some(mut user)) = state.users.get_user_by_unsubscribe_token(token).await {
        user.reports_weekly = Some(false);
        let _ = state.users.update(&user).await;
    }
    (
        StatusCode::OK,
        [(CONTENT_TYPE, "text/html; charset=utf-8")],
        "You have been unsubscribed from weekly email reports.\n",
    )
        .into_response()
}

/// Go `middleware.GetClientIP` subset used for rate-limit keys: reverse-proxy
/// headers first, then a stable local key (the axum server does not expose
/// peer addresses to handlers here). ponytail: add ConnectInfo once axum's
/// optional extractor supports it ergonomically.
fn client_ip(headers: &HeaderMap) -> String {
    for name in ["x-real-ip", "x-forwarded-for"] {
        if let Some(v) = headers.get(name).and_then(|v| v.to_str().ok()) {
            let first = v.split(',').next().unwrap_or("").trim();
            if !first.is_empty() {
                return first.to_string();
            }
        }
    }
    "local".to_string()
}

/// HTML response helper reproducing Go template rendering: status, HTML
/// content type, and the session cookie. Go writes the status header *before*
/// rendering the template on error paths, so its later `Set-Cookie` is dropped
/// by `net/http`; only successful renders (status 200) carry the cookie.
fn html_with_session(
    state: &AppState,
    headers: &HeaderMap,
    status: StatusCode,
    body: &str,
    flash: Option<(&str, &str)>,
) -> Response {
    let mut session = cookie::read_cookie(headers, SESSION_COOKIE_NAME)
        .and_then(|v| cookie::decode_session_cookie(&state.config, &v).ok())
        .unwrap_or_default();
    if let Some((key, message)) = flash {
        session.add_flash(key, message);
    }
    let mut resp = (
        status,
        [(CONTENT_TYPE, "text/html; charset=utf-8")],
        body.to_string(),
    )
        .into_response();
    if status.is_success() {
        if let Ok(value) = cookie::encode_session_cookie(&state.config, &session) {
            let header = cookie::build_set_cookie(
                &state.config,
                SESSION_COOKIE_NAME,
                &value,
                state.config.security.cookie_max_age,
            );
            if let Ok(hv) = HeaderValue::from_str(&header) {
                resp.headers_mut().append(SET_COOKIE, hv);
            }
        }
    }
    resp
}

/// Go `http.Redirect` for the given status (body only for GET/HEAD, which the
/// parity harness ignores via the auth comparator).
fn redirect(
    _state: &AppState,
    location: &str,
    status: StatusCode,
    cookies: Vec<String>,
) -> Response {
    let mut headers = HeaderMap::new();
    // Go `http.Redirect` resolves an empty URL to "/".
    let location = if location.is_empty() { "/" } else { location };
    headers.insert(
        LOCATION,
        HeaderValue::from_str(location).unwrap_or_else(|_| HeaderValue::from_static("/")),
    );
    for c in cookies {
        if let Ok(hv) = HeaderValue::from_str(&c) {
            headers.append(SET_COOKIE, hv);
        }
    }
    (status, headers, String::new()).into_response()
}

fn session_cookie(state: &AppState, headers: &HeaderMap, flash: Option<(&str, &str)>) -> String {
    let mut session = cookie::read_cookie(headers, SESSION_COOKIE_NAME)
        .and_then(|v| cookie::decode_session_cookie(&state.config, &v).ok())
        .unwrap_or_default();
    if let Some((key, message)) = flash {
        session.add_flash(key, message);
    }
    cookie::encode_session_cookie(&state.config, &session)
        .map(|v| {
            cookie::build_set_cookie(
                &state.config,
                SESSION_COOKIE_NAME,
                &v,
                state.config.security.cookie_max_age,
            )
        })
        .unwrap_or_default()
}

fn has_auth_cookie(headers: &HeaderMap) -> bool {
    cookie::read_cookie(headers, AUTH_COOKIE_NAME)
        .map(|v| !v.is_empty())
        .unwrap_or(false)
}

async fn current_user(state: &AppState, headers: &HeaderMap) -> Option<User> {
    try_user_by_cookie(state, headers).await
}

// ---------------------------------------------------------------------------
// setup
// ---------------------------------------------------------------------------

/// Go `SetupHandler.GetIndex`: optional auth, `setup` template (Fase 5).
async fn setup_index(
    State(state): State<AppState>,
    headers: HeaderMap,
    _principal: Option<axum::extract::Extension<Principal>>,
) -> Response {
    let user = current_user(&state, &headers).await;
    let body = match user {
        Some(u) => format!("setup: {}\n", u.id),
        None => "setup\n".to_string(),
    };
    (
        StatusCode::OK,
        [(CONTENT_TYPE, "text/html; charset=utf-8")],
        body,
    )
        .into_response()
}

/// Rust convenience extension: the Go setup page is read-only and account
/// creation happens through `/signup`. POST /setup accepts the same signup
/// form but only while the instance has no users yet; it creates the first
/// user as admin exactly like `signup` with `count == 0`.
async fn post_setup(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let count = state.users.count().await.unwrap_or(0);
    if count > 0 {
        return html_with_session(
            &state,
            &headers,
            StatusCode::FORBIDDEN,
            "setup already completed\n",
            Some(("error", "setup already completed")),
        );
    }
    // The signup limit applies to the first-user path as well.
    let (limit, window) = state.config.signup_rate();
    let key = format!("signup:{}", client_ip(&headers));
    if !state.rate_limiter.allow(&key, limit, window) {
        return too_many_requests();
    }
    post_signup_inner(state, headers, limit, window, body, true).await
}

// ---------------------------------------------------------------------------
// login
// ---------------------------------------------------------------------------

/// Go `LoginHandler.GetIndex` (login template; Fase 5).
async fn login_index(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if has_auth_cookie(&headers) {
        return redirect(
            &state,
            &format!("{}/summary", state.config.base_path()),
            StatusCode::FOUND,
            vec![],
        );
    }
    html_with_session(&state, &headers, StatusCode::OK, "login\n", None)
}

async fn post_login(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let (limit, window) = state.config.login_rate();
    let key = format!("login:{}", client_ip(&headers));
    if !state.rate_limiter.allow(&key, limit, window) {
        return too_many_requests();
    }
    post_login_inner(state, headers, body).await
}

async fn post_login_inner(state: AppState, headers: HeaderMap, body: Bytes) -> Response {
    if has_auth_cookie(&headers) {
        return redirect(
            &state,
            &format!("{}/summary", state.config.base_path()),
            StatusCode::FOUND,
            vec![],
        );
    }
    if state.config.security.disable_local_auth {
        return html_with_session(
            &state,
            &headers,
            StatusCode::FORBIDDEN,
            "local authentication is disabled on this server\n",
            Some(("error", "local authentication is disabled on this server")),
        );
    }
    let form = Form::parse(&body);
    let username = form.value("username");
    let plain = form.value("password");
    if !form.has_only(&["username", "password"]) || username.is_empty() || plain.is_empty() {
        return html_with_session(
            &state,
            &headers,
            StatusCode::BAD_REQUEST,
            "missing parameters\n",
            Some(("error", "missing parameters")),
        );
    }

    let mut user = match state.users.get_user_by_id(&username).await {
        Ok(Some(u)) => Some(u),
        _ => state
            .users
            .get_user_by_email(&username)
            .await
            .ok()
            .flatten(),
    };
    let Some(ref mut u) = user else {
        return html_with_session(
            &state,
            &headers,
            StatusCode::NOT_FOUND,
            "resource not found\n",
            Some(("error", "resource not found")),
        );
    };
    let stored = u.password.clone().unwrap_or_default();
    if !password::compare_password(&stored, &plain, &state.config.security.password_salt) {
        return html_with_session(
            &state,
            &headers,
            StatusCode::UNAUTHORIZED,
            "invalid credentials\n",
            Some(("error", "invalid credentials")),
        );
    }

    // Go finishUserLogin: issue the auth cookie, then persist LastLoggedInAt.
    let auth_cookie = match cookie::create_auth_cookie(&state.config, &u.id, &stored) {
        Ok(v) => cookie::build_set_cookie(
            &state.config,
            AUTH_COOKIE_NAME,
            &v,
            state.config.security.cookie_max_age,
        ),
        Err(_) => {
            return html_with_session(
                &state,
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal server error\n",
                Some(("error", "internal server error")),
            );
        }
    };
    u.last_logged_in_at = Some(chrono::Utc::now().timestamp_millis());
    let _ = state.users.update(u).await;

    redirect(
        &state,
        &format!("{}/summary", state.config.base_path()),
        StatusCode::FOUND,
        vec![auth_cookie],
    )
}

// ---------------------------------------------------------------------------
// signup
// ---------------------------------------------------------------------------

async fn signup_index(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if has_auth_cookie(&headers) {
        return redirect(
            &state,
            &format!("{}/summary", state.config.base_path()),
            StatusCode::FOUND,
            vec![],
        );
    }
    if state.config.security.signup_captcha {
        // Fase 5 renders the captcha widget; Phase 4 exposes the id via the
        // minimal body so the flow is testable.
        let id = crate::utils::captcha::new_captcha();
        return html_with_session(
            &state,
            &headers,
            StatusCode::OK,
            &format!("signup captcha_id={id}\n"),
            None,
        );
    }
    html_with_session(&state, &headers, StatusCode::OK, "signup\n", None)
}

async fn post_signup(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let (limit, window) = state.config.signup_rate();
    let key = format!("signup:{}", client_ip(&headers));
    if !state.rate_limiter.allow(&key, limit, window) {
        return too_many_requests();
    }
    post_signup_inner(state, headers, limit, window, body, false).await
}

async fn post_signup_inner(
    state: AppState,
    headers: HeaderMap,
    _limit: u32,
    _window: Duration,
    body: Bytes,
    _force_first_admin: bool,
) -> Response {
    let form = Form::parse(&body);
    let username = form.value("username");
    let email = form.value("email");
    let plain = form.value("password");
    let repeat = form.value("password_repeat");
    let location = form.value("location");
    let captcha_id = form.value("captcha_id");
    let captcha = form.value("captcha");
    let invite_code = form.value("invite_code");

    // Go decodes the sign-up form with gorilla/schema, which rejects unknown
    // keys ("missing parameters") before any other check.
    if !form.has_only(&[
        "username",
        "email",
        "password",
        "password_repeat",
        "location",
        "captcha_id",
        "captcha",
        "invite_code",
    ]) {
        return html_with_session(
            &state,
            &headers,
            StatusCode::BAD_REQUEST,
            "missing parameters\n",
            Some(("error", "missing parameters")),
        );
    }

    // Go: registration disabled check happens before everything else.
    if !state.config.security.allow_signup
        && (!state.config.security.invite_codes || invite_code.is_empty())
    {
        return html_with_session(
            &state,
            &headers,
            StatusCode::FORBIDDEN,
            "registration is disabled on this server\n",
            Some(("error", "registration is disabled on this server")),
        );
    }
    if state.config.security.disable_local_auth {
        return html_with_session(
            &state,
            &headers,
            StatusCode::FORBIDDEN,
            "local authentication is disabled on this server. Registration is not available\n",
            Some((
                "error",
                "local authentication is disabled on this server. Registration is not available",
            )),
        );
    }
    if has_auth_cookie(&headers) {
        return redirect(
            &state,
            &format!("{}/summary", state.config.base_path()),
            StatusCode::FOUND,
            vec![],
        );
    }

    // Invite code: consume the key, then reject when older than 24h.
    let mut invited_by = String::new();
    let mut invited_at: Option<chrono::DateTime<chrono::FixedOffset>> = None;
    if !invite_code.is_empty() {
        let key = format!("invite_{invite_code}");
        if let Ok(Some(kv)) = state.key_values.get_string(&key).await {
            if let Some(value) = kv.value.as_deref().filter(|v| !v.is_empty()) {
                if let Some((user, date)) = value.split_once(',') {
                    invited_by = user.to_string();
                    invited_at = chrono::DateTime::parse_from_rfc3339(date).ok();
                }
                let _ = state.key_values.delete_string(&key).await;
            }
        }
    }
    if !invite_code.is_empty() {
        let expired = match invited_at {
            Some(at) => chrono::Utc::now().signed_duration_since(at) > chrono::Duration::hours(24),
            None => true,
        };
        if expired {
            return html_with_session(
                &state,
                &headers,
                StatusCode::FORBIDDEN,
                "invite code invalid or expired\n",
                Some(("error", "invite code invalid or expired")),
            );
        }
    }

    // Go models.Signup.IsValid (captcha included when enabled).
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
        return html_with_session(
            &state,
            &headers,
            StatusCode::BAD_REQUEST,
            &format!("{message}\n"),
            Some(("error", message)),
        );
    }

    let num_users = state.users.count().await.unwrap_or(0);
    let hash = match password::hash_password(&plain, &state.config.security.password_salt) {
        Ok(h) => h,
        Err(_) => {
            return html_with_session(
                &state,
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to create new user (username or e-mail already existing?)\n",
                Some((
                    "error",
                    "failed to create new user (username or e-mail already existing?)",
                )),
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
        Ok((_, true)) => {
            let c = session_cookie(
                &state,
                &headers,
                Some(("success", "account created successfully")),
            );
            redirect(
                &state,
                state.config.base_path(),
                StatusCode::FOUND,
                if c.is_empty() { vec![] } else { vec![c] },
            )
        }
        Ok((_, false)) => html_with_session(
            &state,
            &headers,
            StatusCode::CONFLICT,
            "user already existing\n",
            Some(("error", "user already existing")),
        ),
        Err(_) => html_with_session(
            &state,
            &headers,
            StatusCode::INTERNAL_SERVER_ERROR,
            "failed to create new user (username or e-mail already existing?)\n",
            Some((
                "error",
                "failed to create new user (username or e-mail already existing?)",
            )),
        ),
    }
}

// ---------------------------------------------------------------------------
// logout
// ---------------------------------------------------------------------------

/// Go `LoginHandler.PostLogout`: optional auth, clear session + auth/OIDC
/// cookies, redirect to `basePath + "/"`.
async fn post_logout(
    State(state): State<AppState>,
    _headers: HeaderMap,
    _principal: Option<axum::extract::Extension<Principal>>,
) -> Response {
    let session = cookie::SessionData::default();
    let mut cookies = Vec::new();
    if let Ok(value) = cookie::encode_session_cookie(&state.config, &session) {
        cookies.push(cookie::build_set_cookie(
            &state.config,
            SESSION_COOKIE_NAME,
            &value,
            state.config.security.cookie_max_age,
        ));
    }
    for name in [
        AUTH_COOKIE_NAME,
        OIDC_ID_TOKEN_COOKIE_NAME,
        OIDC_REFRESH_TOKEN_COOKIE_NAME,
        OIDC_PROVIDER_COOKIE_NAME,
    ] {
        cookies.push(cookie::build_clear_cookie(&state.config, name));
    }
    redirect(
        &state,
        &format!("{}/", state.config.base_path()),
        StatusCode::FOUND,
        cookies,
    )
}
