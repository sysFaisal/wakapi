//! In-memory per-IP fixed-window rate limiter for `/signup` and `/login`.
//! Mirrors the Go `httprate.LimitBy(limit, window, canonicalize(ip))` guards
//! configured by `security.signup_max_rate` / `security.login_max_rate`
//! (defaults 5/1h and 10/1m).
//!
//! ponytail: fixed window instead of httprate's sliding window, and state is
//! per-process (no shared store). Replace with a shared counter if Wakapi-rs
//! ever runs multiple instances.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct RateLimiter {
    buckets: Arc<Mutex<HashMap<String, (Instant, u32)>>>,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` when the request is allowed. The key is scoped, e.g.
    /// `"signup:127.0.0.1"`, so login and signup budgets are independent.
    pub fn allow(&self, key: &str, limit: u32, window: Duration) -> bool {
        let now = Instant::now();
        let mut buckets = self.buckets.lock().expect("rate limiter poisoned");
        let entry = buckets.entry(key.to_string()).or_insert((now, 0));
        if now.duration_since(entry.0) >= window {
            *entry = (now, 0);
        }
        if entry.1 >= limit {
            return false;
        }
        entry.1 += 1;
        true
    }
}

/// Go `httprate` reject body: `http.Error(w, "Too Many Requests", 429)`.
pub fn too_many_requests() -> axum::response::Response {
    use axum::response::IntoResponse;
    (
        axum::http::StatusCode::TOO_MANY_REQUESTS,
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; charset=utf-8",
        )],
        "Too Many Requests\n",
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_limit_within_window() {
        let limiter = RateLimiter::new();
        let window = Duration::from_secs(3600);
        assert!(limiter.allow("signup:1.2.3.4", 2, window));
        assert!(limiter.allow("signup:1.2.3.4", 2, window));
        assert!(!limiter.allow("signup:1.2.3.4", 2, window));
        assert!(limiter.allow("login:1.2.3.4", 2, window));
    }
}
