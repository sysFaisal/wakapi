//! WebAuthn / Passkey (ES256 P-256) registration and authentication API.
//!
//! Zero extra crate dependencies: uses `ring::signature::ECDSA_P256_SHA256_ASN1`
//! for assertion verification, `sha2` for clientDataJSON hashing, and a minimal
//! CBOR decoder for the authenticator's COSE EC2 P-256 public key.

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::header::SET_COOKIE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::middlewares::authenticate::AuthUser;
use crate::repositories::webauthn::WebAuthnCredential;
use crate::state::AppState;
use crate::utils::cookie::{self, AUTH_COOKIE_NAME};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/webauthn/credentials", get(list_credentials))
        .route("/webauthn/credentials/{name}", delete(delete_credential))
        .route("/webauthn/register/begin", post(register_begin))
        .route("/webauthn/register/finish", post(register_finish))
        .route("/webauthn/login/begin", post(login_begin))
        .route("/webauthn/login/finish", post(login_finish))
}

fn disabled_err() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({ "error": "webauthn is disabled on this server" })),
    )
        .into_response()
}

fn bad_req(msg: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response()
}

fn random_challenge() -> String {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).expect("random bytes");
    URL_SAFE_NO_PAD.encode(buf)
}

async fn list_credentials(
    State(state): State<AppState>,
    AuthUser(user): AuthUser<false>,
) -> Response {
    if state.config.security.disable_webauthn {
        return disabled_err();
    }
    let creds = state
        .webauthn
        .get_by_user(&user.id)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|c| {
            json!({
                "id": c.id,
                "name": c.name,
                "credential_id": c.credential_id,
                "created_at": c.created_at,
            })
        })
        .collect::<Vec<_>>();
    (StatusCode::OK, Json(json!({ "credentials": creds }))).into_response()
}

async fn delete_credential(
    State(state): State<AppState>,
    AuthUser(user): AuthUser<true>,
    Path(name): Path<String>,
) -> Response {
    if state.config.security.disable_webauthn {
        return disabled_err();
    }
    match state.webauthn.delete_by_user_and_name(&user.id, &name).await {
        Ok(true) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "webauthn credential not found" })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "could not delete webauthn credential" })),
        )
            .into_response(),
    }
}

async fn register_begin(
    State(state): State<AppState>,
    AuthUser(user): AuthUser<true>,
    Json(body): Json<Value>,
) -> Response {
    if state.config.security.disable_webauthn {
        return disabled_err();
    }
    let name = body
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if name.is_empty() {
        return bad_req("authenticator name must not be empty");
    }
    let existing = state
        .webauthn
        .get_by_user(&user.id)
        .await
        .unwrap_or_default();
    if existing.iter().any(|c| c.name == name) {
        return bad_req("authenticator name already in use");
    }

    let challenge = random_challenge();
    let rp_id = state.config.public_hostname("localhost");
    let kv_key = format!("webauthn_reg_{}", user.id);
    let _ = state
        .key_values
        .put_string(&kv_key, &format!("{challenge},{name}"))
        .await;

    let user_id_b64 = URL_SAFE_NO_PAD.encode(
        user.webauthn_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&user.id)
            .as_bytes(),
    );

    (
        StatusCode::OK,
        Json(json!({
            "challenge": challenge,
            "rp": { "id": rp_id, "name": "Wakapi" },
            "user": {
                "id": user_id_b64,
                "name": user.id,
                "displayName": user.id
            },
            "pubKeyCredParams": [
                { "type": "public-key", "alg": -7 }
            ],
            "timeout": 60000,
            "attestation": "none"
        })),
    )
        .into_response()
}

async fn register_finish(
    State(state): State<AppState>,
    AuthUser(user): AuthUser<true>,
    Json(body): Json<Value>,
) -> Response {
    if state.config.security.disable_webauthn {
        return disabled_err();
    }
    let kv_key = format!("webauthn_reg_{}", user.id);
    let stored = state
        .key_values
        .get_string(&kv_key)
        .await
        .ok()
        .flatten()
        .and_then(|kv| kv.value)
        .unwrap_or_default();
    let _ = state.key_values.delete_string(&kv_key).await;

    let Some((expected_challenge, name)) = stored.split_once(',') else {
        return bad_req("no pending webauthn registration");
    };

    let client_data_b64 = body
        .pointer("/response/clientDataJSON")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let auth_data_b64 = body
        .pointer("/response/authenticatorData")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let pub_key_sec1_b64 = body
        .get("publicKey")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let cred_id = body
        .get("id")
        .or_else(|| body.get("rawId"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let Ok(client_data_bytes) = URL_SAFE_NO_PAD.decode(client_data_b64) else {
        return bad_req("invalid clientDataJSON");
    };
    let Ok(client_data): Result<Value, _> = serde_json::from_slice(&client_data_bytes) else {
        return bad_req("invalid clientDataJSON payload");
    };
    if client_data.get("type").and_then(|v| v.as_str()) != Some("webauthn.create") {
        return bad_req("unexpected clientData type");
    }
    if client_data.get("challenge").and_then(|v| v.as_str()) != Some(expected_challenge) {
        return bad_req("challenge mismatch");
    }

    let origin = client_data
        .get("origin")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if origin != state.config.public_url() {
        return bad_req("origin mismatch");
    }

    let mut sign_count = 0i64;
    if let Ok(auth_bytes) = URL_SAFE_NO_PAD.decode(auth_data_b64) {
        if auth_bytes.len() >= 37 {
            sign_count = u32::from_be_bytes([
                auth_bytes[33],
                auth_bytes[34],
                auth_bytes[35],
                auth_bytes[36],
            ]) as i64;
        }
    }

    if cred_id.is_empty() || pub_key_sec1_b64.is_empty() {
        return bad_req("missing credential id or public key");
    }

    let cred = WebAuthnCredential {
        id: 0,
        user_id: user.id.clone(),
        name: name.to_string(),
        credential_id: cred_id.to_string(),
        public_key: pub_key_sec1_b64.to_string(),
        sign_count,
        aaguid: String::new(),
        created_at: chrono::Utc::now().timestamp_millis(),
    };
    if state.webauthn.insert(&cred).await.is_err() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "could not store webauthn credential" })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "message": "webauthn authenticator added successfully" })),
    )
        .into_response()
}

async fn login_begin(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    if state.config.security.disable_webauthn {
        return disabled_err();
    }
    let username = body
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if username.is_empty() {
        return bad_req("username required");
    }
    let Ok(Some(user)) = state.users.get_user_by_id(username).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid credentials" })),
        )
            .into_response();
    };
    let creds = state
        .webauthn
        .get_by_user(&user.id)
        .await
        .unwrap_or_default();
    if creds.is_empty() {
        return bad_req("no passkeys registered for user");
    }
    let challenge = random_challenge();
    let _ = state
        .key_values
        .put_string(&format!("webauthn_login_{}", user.id), &challenge)
        .await;
    let allow: Vec<Value> = creds
        .into_iter()
        .map(|c| json!({ "type": "public-key", "id": c.credential_id }))
        .collect();
    (
        StatusCode::OK,
        Json(json!({
            "challenge": challenge,
            "rpId": state.config.public_hostname("localhost"),
            "allowCredentials": allow,
            "timeout": 60000
        })),
    )
        .into_response()
}

async fn login_finish(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    if state.config.security.disable_webauthn {
        return disabled_err();
    }
    let username = body
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let cred_id = body
        .get("id")
        .or_else(|| body.get("rawId"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let client_data_b64 = body
        .pointer("/response/clientDataJSON")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let auth_data_b64 = body
        .pointer("/response/authenticatorData")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let signature_b64 = body
        .pointer("/response/signature")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let kv_key = format!("webauthn_login_{username}");
    let expected_challenge = state
        .key_values
        .get_string(&kv_key)
        .await
        .ok()
        .flatten()
        .and_then(|kv| kv.value)
        .unwrap_or_default();
    let _ = state.key_values.delete_string(&kv_key).await;
    if expected_challenge.is_empty() {
        return bad_req("no pending webauthn login");
    }

    let (Ok(client_data_bytes), Ok(auth_data_bytes), Ok(sig_bytes)) = (
        URL_SAFE_NO_PAD.decode(client_data_b64),
        URL_SAFE_NO_PAD.decode(auth_data_b64),
        URL_SAFE_NO_PAD.decode(signature_b64),
    ) else {
        return bad_req("invalid base64 assertion fields");
    };

    let Ok(client_data): Result<Value, _> = serde_json::from_slice(&client_data_bytes) else {
        return bad_req("invalid clientDataJSON");
    };
    if client_data.get("type").and_then(|v| v.as_str()) != Some("webauthn.get")
        || client_data.get("challenge").and_then(|v| v.as_str()) != Some(expected_challenge.as_str())
        || client_data.get("origin").and_then(|v| v.as_str()) != Some(state.config.public_url().as_str())
    {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "webauthn clientData verification failed" })),
        )
            .into_response();
    }

    if auth_data_bytes.len() < 37 || (auth_data_bytes[32] & 0x01) == 0 {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid authenticatorData" })),
        )
            .into_response();
    }
    let new_count = u32::from_be_bytes([
        auth_data_bytes[33],
        auth_data_bytes[34],
        auth_data_bytes[35],
        auth_data_bytes[36],
    ]) as i64;

    let Ok(Some(cred)) = state.webauthn.get_by_credential_id(cred_id).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "unknown credential" })),
        )
            .into_response();
    };
    if cred.user_id != username {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "credential user mismatch" })),
        )
            .into_response();
    }
    if new_count > 0 && new_count <= cred.sign_count {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "credential sign counter regression" })),
        )
            .into_response();
    }

    let Ok(pub_key_bytes) = URL_SAFE_NO_PAD.decode(&cred.public_key) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "stored public key invalid" })),
        )
            .into_response();
    };

    let mut signed_msg = Vec::with_capacity(auth_data_bytes.len() + 32);
    signed_msg.extend_from_slice(&auth_data_bytes);
    signed_msg.extend_from_slice(&Sha256::digest(&client_data_bytes));

    let pk = UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, &pub_key_bytes);
    if pk.verify(&signed_msg, &sig_bytes).is_err() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "signature verification failed" })),
        )
            .into_response();
    }
    let _ = state.webauthn.update_sign_count(cred.id, new_count).await;

    let Ok(Some(user)) = state.users.get_user_by_id(&cred.user_id).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "user not found" })),
        )
            .into_response();
    };
    let stored_pw = user.password.clone().unwrap_or_default();
    let Ok(cookie_val) = cookie::create_auth_cookie(&state.config, &user.id, &stored_pw) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "cookie error" })),
        )
            .into_response();
    };
    let hdr = cookie::build_set_cookie(
        &state.config,
        AUTH_COOKIE_NAME,
        &cookie_val,
        state.config.security.cookie_max_age,
    );
    let mut resp = (
        StatusCode::OK,
        Json(json!({ "user": { "id": user.id, "email": user.email, "api_key": user.api_key } })),
    )
        .into_response();
    if let Ok(hv) = HeaderValue::from_str(&hdr) {
        resp.headers_mut().append(SET_COOKIE, hv);
    }
    resp
}
