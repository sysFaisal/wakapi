//! Port of Go `routes/settings.go` (backend only — HTML UI is Fase 5).

use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::header::{CONTENT_TYPE, SET_COOKIE};
use axum::http::HeaderValue;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;

use crate::middlewares::authenticate::WebUser;
use crate::state::AppState;
use crate::utils::cookie::{self, SESSION_COOKIE_NAME};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/settings", get(index))
        .route("/settings/", get(index))
}

/// Go `SettingsHandler.GetIndex`. Fase 4 returns a minimal body instead of the
/// `settings` template (parity compares status + cookies only for these).
///
/// Reproduces `routeutils.WithSessionMessages`: flashes are consumed from the
/// request session and the (possibly empty) session is re-saved on every
/// render — Go's `CookieStore.Save` always writes a `Set-Cookie`.
async fn index(
    State(state): State<AppState>,
    user: WebUser,
    headers: HeaderMap,
) -> Response {
    let mut session = cookie::read_cookie(&headers, SESSION_COOKIE_NAME)
        .and_then(|v| cookie::decode_session_cookie(&state.config, &v).ok())
        .unwrap_or_default();
    let _errors = session.take_flashes("error");
    let _successes = session.take_flashes("success");

    let mut resp = (
        [(CONTENT_TYPE, "text/plain; charset=utf-8")],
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
            resp.headers_mut().append(SET_COOKIE, hv);
        }
    }
    resp
}
