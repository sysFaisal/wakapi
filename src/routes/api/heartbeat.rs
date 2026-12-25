use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::USER_AGENT;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::errors::AppError;
use crate::middlewares::authenticate::AuthUser;
use crate::models::HeartbeatInput;
use crate::state::AppState;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn is_unknown_language(lang: Option<&str>) -> bool {
    match lang.map(str::trim) {
        None | Some("") => true,
        Some(s) => s.eq_ignore_ascii_case("unknown"),
    }
}

pub async fn post(
    State(state): State<AppState>,
    AuthUser(user): AuthUser<true>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, AppError> {
    let parsed: Value = serde_json::from_slice(&body)
        .map_err(|e| AppError::BadRequest(format!("invalid JSON: {}", e)))?;

    // Avoid cloning the entire JSON payload unless the user actually relays to WakaTime.
    let should_relay = crate::services::relay::wakatime_auth_header(&user).is_some();
    let relay_payload = should_relay.then(|| parsed.clone());
    let items: Vec<Value> = match parsed {
        Value::Array(items) => items,
        Value::Object(_) => vec![parsed],
        _ => return Err(AppError::BadRequest("invalid heartbeat object".to_string())),
    };

    // Go `WakatimeRelayMiddleware` runs before the local store handler.
    if let Some(ref payload) = relay_payload {
        state
            .relay
            .maybe_relay(&state, &user, &headers, payload)
            .await;
    }

    let user_agent_header = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let machine_header = headers
        .get("x-machine-name")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    let max_age_ms = state.config.app.heartbeat_max_age_ms;
    let ignore_unknown_languages = state.config.app.ignore_unknown_languages;
    let now = now_ms();

    let mut responses: Vec<Value> = Vec::with_capacity(items.len());
    let mut valid = Vec::new();
    let mut has_invalid = false;
    let mut has_outdated = false;

    for item in items {
        match serde_json::from_value::<HeartbeatInput>(item) {
            Ok(input) => match input.into_heartbeat(
                &user.id,
                &user_agent_header,
                &machine_header,
                max_age_ms,
                now,
            ) {
                Ok(mut hb) => {
                    hb.sanitize(&state.config.app.canonical_language_names);
                    if ignore_unknown_languages && is_unknown_language(hb.language.as_deref()) {
                        // Return 201 so wakatime-cli does not queue/retry it forever.
                        responses.push(json!([{"data": null, "error": null}, 201]));
                        continue;
                    }
                    valid.push(hb);
                    responses.push(json!([{"data": null, "error": null}, 201]));
                }
                Err(msg) => {
                    if msg.starts_with("outdated heartbeat object") {
                        has_outdated = true;
                    } else {
                        has_invalid = true;
                    }
                    responses.push(json!([{"data": null, "error": msg}, 400]));
                }
            },
            Err(_) => {
                has_invalid = true;
                responses.push(json!([{"data": null, "error": "invalid heartbeat object"}, 400]));
            }
        }
    }

    if !valid.is_empty() {
        state.heartbeats.insert_batch(&valid).await?;
        if !user.has_data {
            state.users.set_has_data(&user.id).await?;
        }
        // Mirrors Go heartbeat-created listeners; synchronous so cache/summary
        // state is deterministic immediately after the request.
        if let Err(e) = state
            .summaries
            .on_heartbeats_created(&user.id, &valid)
            .await
        {
            tracing::error!("failed to invalidate summaries for {}: {}", user.id, e);
        }
        if let Err(e) = state.durations.on_heartbeats_created(&user, &valid).await {
            tracing::error!("failed to regenerate durations for {}: {}", user.id, e);
        }
    }

    let all_invalid = responses
        .iter()
        .all(|r| r.get(1).and_then(|s| s.as_i64()) != Some(201));
    if all_invalid {
        let hint = format!(
            "(older than server's heartbeat_max_age setting of {} hours)",
            max_age_ms / 3_600_000
        );
        let msg = match (has_invalid, has_outdated) {
            (true, true) => format!(
                "no valid heartbeat object given, some are invalid and some are outdated {}",
                hint
            ),
            (false, true) => format!("no valid heartbeat object given, all are outdated {}", hint),
            _ => "no valid heartbeat object given (invalid input)".to_string(),
        };
        return Err(AppError::BadRequest(msg));
    }

    Ok((StatusCode::CREATED, Json(json!({ "responses": responses }))).into_response())
}
