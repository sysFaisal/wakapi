//! Port of Go `middlewares/custom/wakatime.go` (WakaTime relay middleware).
//!
//! Conditionally forwards incoming heartbeats to the user's configured
//! WakaTime-compatible downstream, filtering heartbeats this instance already
//! forwarded so two linked instances cannot ping-pong forever.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::HeaderMap;
use serde_json::Value;

use crate::models::User;
use crate::state::AppState;

const HASH_CACHE_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_RELAY_ATTEMPTS: usize = 5;
pub const WAKATIME_API_URL: &str = "https://api.wakatime.com/api/v1";
pub const WAKATIME_HEARTBEATS_BULK_URL: &str = "/users/current/heartbeats.bulk";

#[derive(Clone)]
pub struct RelayService {
    client: reqwest::Client,
    seen: std::sync::Arc<Mutex<HashMap<String, Instant>>>,
}

impl Default for RelayService {
    fn default() -> Self {
        Self::new()
    }
}

impl RelayService {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            client,
            seen: std::sync::Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Go `ServeHTTP`: decide whether to relay and spawn the send task. Never
    /// blocks or fails the incoming heartbeat request.
    pub async fn maybe_relay(
        &self,
        state: &AppState,
        user: &User,
        headers: &HeaderMap,
        raw: &Value,
    ) {
        if !self.is_relay_request(state, headers, user) {
            return;
        }
        let origin_instance = header_str(headers, "x-origin-instance");
        if origin_instance.as_deref() == Some(state.config.instance_id.as_str()) {
            return;
        }
        let auth_header = match wakatime_auth_header(user) {
            Some(v) if !v.is_empty() => v,
            _ => return,
        };
        let base_url = wakatime_url(user);
        if let Err(e) = validate_wakatime_url(&base_url, state).await {
            tracing::error!("failed to validate wakatime url while relaying: {}", e);
            return;
        }
        let Some(body) = self.filter_new(raw) else {
            return;
        };

        let downstream_instance = origin_instance
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| state.config.instance_id.clone());
        let url = format!(
            "{}{}",
            base_url.trim_end_matches('/'),
            WAKATIME_HEARTBEATS_BULK_URL
        );
        let mut request_headers: Vec<(String, String)> = Vec::new();
        for name in ["x-machine-name", "content-type", "accept", "user-agent"] {
            if let Some(v) = header_str(headers, name) {
                request_headers.push((name.to_string(), v));
            }
        }
        request_headers.push((
            "x-origin".to_string(),
            format!("wakapi v{}", env!("CARGO_PKG_VERSION")),
        ));
        request_headers.push(("x-origin-instance".to_string(), downstream_instance));
        request_headers.push(("authorization".to_string(), auth_header));

        let client = self.client.clone();
        let user_id_for_log = user.id.clone();
        tokio::spawn(async move {
            try_send(&client, &url, &body, &request_headers, &user_id_for_log).await;
        });
    }

    fn is_relay_request(&self, _state: &AppState, _headers: &HeaderMap, user: &User) -> bool {
        wakatime_auth_header(user).is_some()
    }

    /// Go `filterByCache`: drop heartbeats already seen within ten minutes.
    /// Returns `None` when nothing new is left (Go `errNoNewHeartbeats`).
    fn filter_new(&self, raw: &Value) -> Option<Vec<Value>> {
        let items: Vec<&Value> = match raw {
            Value::Array(items) => items.iter().collect(),
            Value::Object(_) => vec![raw],
            _ => return None,
        };
        let mut out = Vec::new();
        let mut seen = self.seen.lock().ok()?;
        let now = Instant::now();
        seen.retain(|_, at| now.duration_since(*at) < HASH_CACHE_TTL);
        for item in items {
            if !item.is_object() {
                continue;
            }
            let key = serde_json::to_string(item).unwrap_or_default();
            if key.is_empty() {
                continue;
            }
            if seen.contains_key(&key) {
                continue;
            }
            seen.insert(key, now);
            out.push(item.clone());
        }
        if out.is_empty() { None } else { Some(out) }
    }
}

fn header_str(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.to_string())
        .filter(|v| !v.is_empty())
}

/// Go `User.WakaTimeAuthHeader`.
pub fn wakatime_auth_header(user: &User) -> Option<String> {
    if let Some(key) = user.wakatime_api_key.as_deref().filter(|v| !v.is_empty()) {
        use base64::Engine as _;
        return Some(format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(key)
        ));
    }
    if let Some(token) = user
        .wakatime_access_token
        .as_deref()
        .filter(|v| !v.is_empty())
    {
        return Some(format!("Bearer {}", token));
    }
    None
}

/// Go `User.WakaTimeURL`: configured URL or the official fallback.
pub fn wakatime_url(user: &User) -> String {
    user.wakatime_api_url
        .as_deref()
        .filter(|v| !v.is_empty())
        .map(|v| v.trim_end_matches('/').to_string())
        .unwrap_or_else(|| WAKATIME_API_URL.to_string())
}

async fn try_send(
    client: &reqwest::Client,
    url: &str,
    body: &[Value],
    headers: &[(String, String)],
    user_id: &str,
) {
    let payload = serde_json::to_vec(body).unwrap_or_default();
    for attempt in 1..=MAX_RELAY_ATTEMPTS {
        match send_once(client, url, &payload, headers).await {
            Ok(()) => return,
            Err(SendError::Permanent(msg)) => {
                tracing::warn!(
                    "wakatime heartbeat relay failed permanently and was not retried (user {}): {}",
                    user_id,
                    msg
                );
                return;
            }
            Err(SendError::Temporary(msg)) => {
                if attempt < MAX_RELAY_ATTEMPTS {
                    tracing::warn!(
                        "wakatime heartbeat relay failed, retrying (user {}, attempt {}, max {}): {}",
                        user_id,
                        attempt,
                        MAX_RELAY_ATTEMPTS,
                        msg
                    );
                    let delay = 10u64.saturating_pow((attempt - 1) as u32);
                    tokio::time::sleep(Duration::from_secs(delay)).await;
                } else {
                    tracing::warn!(
                        "wakatime heartbeat relay failed eventually after all retries (user {}): {}",
                        user_id,
                        msg
                    );
                }
            }
        }
    }
}

enum SendError {
    Permanent(String),
    Temporary(String),
}

async fn send_once(
    client: &reqwest::Client,
    url: &str,
    payload: &[u8],
    headers: &[(String, String)],
) -> Result<(), SendError> {
    let mut req = client
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(payload.to_vec());
    for (name, value) in headers {
        req = req.header(name.as_str(), value.as_str());
    }
    let response = req
        .send()
        .await
        .map_err(|e| SendError::Temporary(format!("error executing relayed request: {}", e)))?;
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err(SendError::Permanent(format!(
            "authorization error (status {})",
            status.as_u16()
        )));
    }
    Err(SendError::Temporary(format!(
        "failed to relay wakatime heartbeat (status {})",
        status.as_u16()
    )))
}

/// Mirrors Go `routes/utils.ValidateWakatimeUrl` (https, no self-reference,
/// no private/loopback/raw-IP target). The official API URL is trusted.
pub async fn validate_wakatime_url(base_url: &str, state: &AppState) -> Result<(), String> {
    if base_url == WAKATIME_API_URL || base_url.trim_end_matches('/') == WAKATIME_API_URL {
        return Ok(());
    }
    let parsed = reqwest::Url::parse(base_url).map_err(|e| format!("invalid url: {}", e))?;
    if parsed.scheme() != "https" {
        return Err("https is required for wakatime url".to_string());
    }
    let Some(host) = parsed.host_str() else {
        return Err("wakatime url has no host".to_string());
    };
    let own = state.config.public_hostname("");
    if !own.is_empty() && host.eq_ignore_ascii_case(&own) {
        return Err("cannot use reference to own instance as wakatime url".to_string());
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return Err("cannot use raw ip as wakatime url".to_string());
    }
    let addrs = tokio::net::lookup_host((host, 443))
        .await
        .map_err(|e| format!("failed to resolve ip for wakatime url: {}", e))?;
    for addr in addrs {
        let ip = addr.ip();
        let non_public = match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_private() || v4.is_loopback() || v4.is_multicast() || v4.is_unspecified()
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback() || v6.is_multicast() || v6.is_unspecified()
            }
        };
        if non_public {
            return Err(format!(
                "cannot use private ip as wakatime url (ip: {})",
                ip
            ));
        }
    }
    Ok(())
}

/// Validates a WakaTime API key against `{base_url}/users/current` without
/// following redirects (3xx counts as failure, matching Go issue #986).
pub async fn validate_wakatime_key(api_key: &str, base_url: &str) -> bool {
    use base64::Engine as _;
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    let client = CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    });
    let base = if base_url.is_empty() {
        WAKATIME_API_URL
    } else {
        base_url.trim_end_matches('/')
    };
    let auth = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(api_key)
    );
    let resp = match client
        .get(format!("{base}/users/current"))
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::AUTHORIZATION, auth)
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return false,
    };
    resp.status().is_success()
}
