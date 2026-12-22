use std::collections::HashMap;

use axum::extract::{FromRequestParts, Query};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::response::Response;
use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::errors::AppError;
use crate::middlewares::cookie_auth::{Principal, try_user_by_cookie, unauthorized_web_response};
use crate::models::User;
use crate::state::AppState;

/// Authenticated user extracted from the cookie (`wakapi_auth`) or the API key
/// (Authorization Basic/Bearer or ?api_key=), in Go's order:
/// `NewApiAuthenticateMiddleware` = Cookie | OIDC | ApiKey | TrustedHeader.
/// `FULL_ACCESS = true` rejects readonly keys from `api_keys` (heartbeat routes).
pub struct AuthUser<const FULL_ACCESS: bool>(pub User);

impl<const FULL_ACCESS: bool> FromRequestParts<AppState> for AuthUser<FULL_ACCESS> {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        // 1. cookie modality (principal resolved by the global cookie layer)
        if let Some(principal) = parts.extensions.get::<Principal>() {
            return Ok(AuthUser(principal.0.clone()));
        }
        if let Some(user) = try_user_by_cookie(state, &parts.headers).await {
            return Ok(AuthUser(user));
        }

        // 2. API key modalities (header, then query) — unchanged Fase 0-3 path.
        let key = extract_header_key(parts).or_else(|| extract_query_key(parts));

        let key = match key {
            Some(k) if !k.is_empty() => k,
            _ => return Err(AppError::Unauthorized),
        };

        match state.users.get_user_by_key(&key, FULL_ACCESS).await {
            Ok(user) => Ok(AuthUser(user)),
            Err(_) => Err(AppError::Unauthorized),
        }
    }
}

/// Principal for browser routes (`/settings`, `/summary`, ...): mirrors Go
/// `NewWebAuthenticateMiddleware` — cookie only, no API key — and reproduces
/// its failure behaviour (flash + cookie clearing + 302 to `basePath + "/"`).
pub struct WebUser(pub User);

impl FromRequestParts<AppState> for WebUser {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(principal) = parts.extensions.get::<Principal>() {
            return Ok(WebUser(principal.0.clone()));
        }
        if let Some(user) = try_user_by_cookie(state, &parts.headers).await {
            return Ok(WebUser(user));
        }
        Err(unauthorized_web_response(
            state,
            &parts.headers,
            &parts.method,
        ))
    }
}

/// Optional principal lookup for public routes (`/api/badge/`, compat APIs):
/// returns the user when a valid API key is presented, else None. Mirrors the
/// Go optional-auth middleware used by the badge handler.
pub async fn try_optional_user(state: &AppState, headers: &axum::http::HeaderMap) -> Option<User> {
    // Go optional auth tries the cookie modality first.
    if let Some(user) = try_user_by_cookie(state, headers).await {
        return Some(user);
    }
    let key = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|h| {
            let split: Vec<&str> = h.split(' ').collect();
            if split.len() == 2 && (split[0] == "Basic" || split[0] == "Bearer") {
                STANDARD
                    .decode(split[1])
                    .ok()
                    .and_then(|b| String::from_utf8(b).ok())
                    // Mirror Go r.BasicAuth(): use the username part of
                    // "key:password"-style credentials.
                    .map(|s| s.split(':').next().unwrap_or("").trim().to_string())
            } else {
                None
            }
        })
        .filter(|k| !k.is_empty())?;
    state.users.get_user_by_key(&key, false).await.ok()
}

/// Mirrors Go routes/utils.CheckEffectiveUser: resolves `{user}` against the
/// authorized principal. Returns Err(Response) with the Go error body
/// (`401 unauthorized`) on failure — note the Go helper always replies 401,
/// even for unknown users (its `code` parameter is ignored).
pub async fn check_effective_user(
    state: &AppState,
    headers: &axum::http::HeaderMap,
    uri: &axum::http::Uri,
    user_param: &str,
) -> Result<User, axum::response::Response> {
    use axum::response::IntoResponse;

    let param = if user_param.is_empty() {
        "current"
    } else {
        user_param
    };
    // Go middleware order: cookie/OIDC (skipped), API-key header, API-key
    // query (?api_key=), trusted header (off by default in parity configs).
    let authorized = try_optional_user(state, headers).await.or_else(|| {
        // query fallback handled synchronously below via uri parse
        None
    });
    let authorized = match authorized {
        Some(u) => Some(u),
        None => {
            let query_key = extract_query_key_from_uri(uri);
            match query_key {
                Some(k) if !k.is_empty() => state.users.get_user_by_key(&k, false).await.ok(),
                _ => None,
            }
        }
    };
    let Some(authorized) = authorized else {
        return Err((axum::http::StatusCode::UNAUTHORIZED, "401 unauthorized").into_response());
    };
    if param == "current" {
        return Ok(authorized);
    }
    let is_admin = authorized.is_admin.unwrap_or(false);
    if authorized.id != param && !is_admin {
        return Err((axum::http::StatusCode::UNAUTHORIZED, "401 unauthorized").into_response());
    }
    match state.users.get_user_by_id(param).await {
        Ok(Some(u)) => Ok(u),
        _ => Err((axum::http::StatusCode::UNAUTHORIZED, "401 unauthorized").into_response()),
    }
}

fn extract_query_key_from_uri(uri: &axum::http::Uri) -> Option<String> {
    let query = uri.query()?;
    for pair in query.split('&') {
        if let Some(v) = pair.strip_prefix("api_key=") {
            // percent-decode minimally (api keys rarely need it)
            return Some(v.replace("%20", " ").replace("%2B", "+"));
        }
    }
    None
}

fn extract_header_key(parts: &Parts) -> Option<String> {
    let header = parts.headers.get(AUTHORIZATION)?.to_str().ok()?;
    let split: Vec<&str> = header.split(' ').collect();
    if split.len() != 2 || (split[0] != "Basic" && split[0] != "Bearer") {
        return None;
    }
    let decoded = STANDARD.decode(split[1]).ok()?;
    let key = String::from_utf8(decoded).ok()?;
    // Go r.BasicAuth(): credentials are "username:password" where wakatime
    // clients put the API key in the username slot — take the part before
    // the colon when one is present.
    let key = key.split(':').next().unwrap_or("").trim().to_string();
    Some(key)
}

fn extract_query_key(parts: &Parts) -> Option<String> {
    let Query(params) = Query::<HashMap<String, String>>::try_from_uri(&parts.uri).ok()?;
    params
        .get("api_key")
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
}
