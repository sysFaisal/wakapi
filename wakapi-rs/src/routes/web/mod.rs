//! Web (browser) routes — Go `routes/*.go` mounted on the root router.
//! ponytail: HTML templates arrive in Fase 5; handlers return minimal bodies
//! with Go's status/redirect/cookie behaviour so the auth flow is testable.

pub mod auth;
pub mod settings;
pub mod spa;

use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(auth::router())
        .merge(settings::router())
        .merge(crate::routes::api::oidc::web_router())
        .merge(spa::router())
}
