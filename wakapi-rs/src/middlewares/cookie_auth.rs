//! Cookie (`wakapi_auth`) authentication — port of Go
//! `middlewares/authenticate.go` `tryGetUserByCookie` plus the cookie part of
//! `AuthenticateMiddleware.ServeHTTP` (flash + cookie clearing on rejection).

use axum::extract::{Request, State};
use axum::http::header::{CONTENT_TYPE, LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::models::User;
use crate::state::AppState;
use crate::utils::cookie::{
    self, AUTH_COOKIE_NAME, OIDC_ID_TOKEN_COOKIE_NAME, OIDC_PROVIDER_COOKIE_NAME,
    OIDC_REFRESH_TOKEN_COOKIE_NAME, SESSION_COOKIE_NAME,
};

/// Resolves the `wakapi_auth` cookie to a principal, mirroring Go
/// `AuthenticateMiddleware.tryGetUserByCookie`. Any failure yields `None`
/// (the caller falls through to the next auth modality, like Go does).
pub async fn try_user_by_cookie(state: &AppState, headers: &HeaderMap) -> Option<User> {
    let value = cookie::read_cookie(headers, AUTH_COOKIE_NAME)?;
    let data = cookie::extract_auth_cookie_data(&state.config, &value).ok()?;
    let user = state
        .users
        .get_user_by_id(&data.username)
        .await
        .ok()
        .flatten()?;
    // Go guards against "stale login cookie account takeover": an empty
    // password never matches, see muety/wakapi#1020.
    let stored = user.password.clone().unwrap_or_default();
    if !cookie::verify_auth_binding(&stored, &data.password) {
        return None;
    }
    Some(user)
}

/// Inserted into request extensions by [`cookie_auth_middleware`]; read by the
/// `WebUser` / `AuthUser` extractors (Go `SetPrincipal` / `GetPrincipal`).
#[derive(Clone, Debug)]
pub struct Principal(pub User);

impl Principal {
    pub fn user(&self) -> &User {
        &self.0
    }
}

/// Go `AuthenticateMiddleware.ServeHTTP` failure path with `redirectTarget`
/// set: flash "unauthorized" into the session, clear the auth/OIDC cookies and
/// 302 to `basePath + "/"`.
pub fn unauthorized_web_response(
    state: &AppState,
    headers: &HeaderMap,
    method: &Method,
) -> Response {
    let cfg = &state.config;
    let mut set_cookies: Vec<String> = Vec::new();

    // 1. flash into the session cookie (Go `session.AddFlash` + `session.Save`)
    let mut session = cookie::read_cookie(headers, SESSION_COOKIE_NAME)
        .and_then(|v| cookie::decode_session_cookie(cfg, &v).ok())
        .unwrap_or_default();
    session.add_flash("error", "unauthorized");
    if let Ok(value) = cookie::encode_session_cookie(cfg, &session) {
        set_cookies.push(cookie::build_set_cookie(
            cfg,
            SESSION_COOKIE_NAME,
            &value,
            cfg.security.cookie_max_age,
        ));
    }

    // 2. clear auth + OIDC cookies (same order as Go)
    for name in [
        AUTH_COOKIE_NAME,
        OIDC_PROVIDER_COOKIE_NAME,
        OIDC_ID_TOKEN_COOKIE_NAME,
        OIDC_REFRESH_TOKEN_COOKIE_NAME,
    ] {
        set_cookies.push(cookie::build_clear_cookie(cfg, name));
    }

    // 3. redirect (Go `defaultErrorRedirectTarget` = basePath + "/")
    let target = format!("{}/", cfg.base_path());

    let mut resp_headers = HeaderMap::new();
    for v in set_cookies {
        if let Ok(hv) = HeaderValue::from_str(&v) {
            resp_headers.append(SET_COOKIE, hv);
        }
    }
    resp_headers.insert(
        LOCATION,
        HeaderValue::from_str(&hex_escape_non_ascii(&target))
            .unwrap_or_else(|_| HeaderValue::from_static("/")),
    );
    if *method == Method::GET || *method == Method::HEAD {
        resp_headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
    }

    // Go `net/http.Redirect` body: only for GET, and `Fprintln` adds a
    // trailing newline on top of the one already in the literal.
    let body = if *method == Method::GET {
        format!("<a href=\"{}\">Found</a>.\n\n", html_escape(&target))
    } else {
        String::new()
    };

    (axum::http::StatusCode::FOUND, resp_headers, body).into_response()
}

/// Go `net/http.hexEscapeNonASCII`.
fn hex_escape_non_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b >= 0x80 {
            out.push_str(&format!("%{:02X}", b));
        } else {
            out.push(b as char);
        }
    }
    out
}

/// Go `net/http.htmlEscape`.
fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Global layer: resolves `wakapi_auth` into a [`Principal`] and refreshes the
/// cookie when half its TTL has elapsed (Go `ShouldRefreshCookie`).
///
/// Requests without a (valid) cookie pass through untouched, so the existing
/// API-key auth paths are unaffected.
pub async fn cookie_auth_middleware(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Response {
    if !req.headers().contains_key(axum::http::header::COOKIE) {
        return next.run(req).await;
    }

    let Some(value) = cookie::read_cookie(req.headers(), AUTH_COOKIE_NAME) else {
        return next.run(req).await;
    };
    let Ok(data) = cookie::extract_auth_cookie_data(&state.config, &value) else {
        return next.run(req).await;
    };
    let Some(user) = state
        .users
        .get_user_by_id(&data.username)
        .await
        .ok()
        .flatten()
    else {
        return next.run(req).await;
    };
    let stored_hash = user.password.clone().unwrap_or_default();
    if !cookie::verify_auth_binding(&stored_hash, &data.password) {
        return next.run(req).await;
    }

    let refresh = cookie::should_refresh_cookie(data.expiry, &state.config);
    // captured before `req` is moved into the inner service
    let session_cookie = cookie::read_cookie(req.headers(), SESSION_COOKIE_NAME);
    req.extensions_mut().insert(Principal(user.clone()));

    let mut resp = next.run(req).await;
    if refresh {
        let mut set_cookies: Vec<String> = Vec::new();
        if let Ok(v) = cookie::create_auth_cookie(&state.config, &user.id, &stored_hash) {
            set_cookies.push(cookie::build_set_cookie(
                &state.config,
                AUTH_COOKIE_NAME,
                &v,
                state.config.security.cookie_max_age,
            ));
        }
        // Go `routeutils.RefreshSession`: re-save the session cookie when the
        // request carried one.
        if let Some(existing) = session_cookie {
            if let Ok(session) = cookie::decode_session_cookie(&state.config, &existing) {
                if let Ok(v) = cookie::encode_session_cookie(&state.config, &session) {
                    set_cookies.push(cookie::build_set_cookie(
                        &state.config,
                        SESSION_COOKIE_NAME,
                        &v,
                        state.config.security.cookie_max_age,
                    ));
                }
            }
        }
        let headers = resp.headers_mut();
        for c in set_cookies {
            if let Ok(hv) = HeaderValue::from_str(&c) {
                headers.append(SET_COOKIE, hv);
            }
        }
    }
    resp
}
