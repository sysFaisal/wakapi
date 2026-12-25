//! WebAuthn / Passkey (ES256 P-256) registration and authentication API.
//!
//! Zero extra crate dependencies: uses a bounds-checked CBOR decoder for
//! browser-standard `attestationObject` / COSE EC2 P-256 public keys, `sha2`
//! for `rpIdHash` and `clientDataJSON` digests, and
//! `ring::signature::ECDSA_P256_SHA256_ASN1` for assertion verification.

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

fn decode_b64url(input: &str) -> Option<Vec<u8>> {
    let trimmed = input.trim().trim_end_matches('=');
    URL_SAFE_NO_PAD.decode(trimmed).ok()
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
                "aaguid": c.aaguid,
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
        Ok(true) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "message": "webauthn authenticator deleted successfully" })),
        )
            .into_response(),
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

    let exclude: Vec<Value> = existing
        .iter()
        .map(|c| json!({ "type": "public-key", "id": c.credential_id }))
        .collect();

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
            "excludeCredentials": exclude,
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
    let Some(client_data_bytes) = decode_b64url(client_data_b64) else {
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

    let rp_id = state.config.public_hostname("localhost");
    let attestation_b64 = body
        .pointer("/response/attestationObject")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let (cred_id, pub_key_sec1_b64, sign_count, aaguid) = if !attestation_b64.is_empty() {
        let Some(att_bytes) = decode_b64url(attestation_b64) else {
            return bad_req("invalid attestationObject base64");
        };
        match parse_attestation_object(&att_bytes, &rp_id) {
            Ok(parsed) => (
                URL_SAFE_NO_PAD.encode(parsed.credential_id),
                URL_SAFE_NO_PAD.encode(parsed.public_key_sec1),
                parsed.sign_count as i64,
                parsed.aaguid,
            ),
            Err(e) => return bad_req(&format!("invalid attestationObject: {e}")),
        }
    } else {
        // Fallback for non-browser API clients supplying pre-extracted SEC1 key.
        let auth_data_b64 = body
            .pointer("/response/authenticatorData")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let pub_key_sec1_b64 = body
            .get("publicKey")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let cred_id = body
            .get("id")
            .or_else(|| body.get("rawId"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut sign_count = 0i64;
        if let Some(auth_bytes) = decode_b64url(auth_data_b64) {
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
            return bad_req("missing attestationObject or credential public key");
        }
        (cred_id, pub_key_sec1_b64, sign_count, String::new())
    };

    let cred = WebAuthnCredential {
        id: 0,
        user_id: user.id.clone(),
        name: name.to_string(),
        credential_id: cred_id,
        public_key: pub_key_sec1_b64,
        sign_count,
        aaguid,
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

    let (Some(client_data_bytes), Some(auth_data_bytes), Some(sig_bytes)) = (
        decode_b64url(client_data_b64),
        decode_b64url(auth_data_b64),
        decode_b64url(signature_b64),
    ) else {
        return bad_req("invalid base64 assertion fields");
    };

    let Ok(client_data): Result<Value, _> = serde_json::from_slice(&client_data_bytes) else {
        return bad_req("invalid clientDataJSON");
    };
    if client_data.get("type").and_then(|v| v.as_str()) != Some("webauthn.get")
        || client_data.get("challenge").and_then(|v| v.as_str())
            != Some(expected_challenge.as_str())
        || client_data.get("origin").and_then(|v| v.as_str())
            != Some(state.config.public_url().as_str())
    {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "webauthn clientData verification failed" })),
        )
            .into_response();
    }

    let rp_id = state.config.public_hostname("localhost");
    let expected_rp_hash = Sha256::digest(rp_id.as_bytes());
    if auth_data_bytes.len() < 37
        || auth_data_bytes[0..32] != expected_rp_hash[..]
        || (auth_data_bytes[32] & 0x01) == 0
    {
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

    let Some(pub_key_bytes) = decode_b64url(&cred.public_key) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "stored public key invalid" })),
        )
            .into_response();
    };

    if !verify_assertion_es256(&pub_key_bytes, &auth_data_bytes, &client_data_bytes, &sig_bytes) {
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

pub fn verify_assertion_es256(
    pub_key_sec1: &[u8],
    auth_data: &[u8],
    client_data_json: &[u8],
    signature_asn1: &[u8],
) -> bool {
    let mut signed_msg = Vec::with_capacity(auth_data.len() + 32);
    signed_msg.extend_from_slice(auth_data);
    signed_msg.extend_from_slice(&Sha256::digest(client_data_json));
    let pk = UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, pub_key_sec1);
    pk.verify(&signed_msg, signature_asn1).is_ok()
}

// ---------------------------------------------------------------------------
// Minimal bounds-checked CBOR & WebAuthn attestationObject parser (ES256)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedAttestation {
    pub credential_id: Vec<u8>,
    pub public_key_sec1: [u8; 65],
    pub sign_count: u32,
    pub aaguid: String,
}

#[derive(Debug)]
enum CborVal {
    Uint(u64),
    Neg(i128),
    Bytes(Vec<u8>),
    Text(String),
    Array(#[allow(dead_code)] Vec<CborVal>),
    Map(Vec<(CborVal, CborVal)>),
    Other,
}

impl CborVal {
    fn as_int(&self) -> Option<i128> {
        match self {
            CborVal::Uint(u) => Some(*u as i128),
            CborVal::Neg(n) => Some(*n),
            _ => None,
        }
    }

    fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            CborVal::Bytes(b) => Some(b.as_slice()),
            _ => None,
        }
    }

    fn map_get_text(&self, key: &str) -> Option<&CborVal> {
        let CborVal::Map(entries) = self else {
            return None;
        };
        entries.iter().find_map(|(k, v)| match k {
            CborVal::Text(s) if s == key => Some(v),
            _ => None,
        })
    }

    fn map_get_int(&self, key: i128) -> Option<&CborVal> {
        let CborVal::Map(entries) = self else {
            return None;
        };
        entries
            .iter()
            .find_map(|(k, v)| (k.as_int() == Some(key)).then_some(v))
    }
}

struct CborReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> CborReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        let b = *self.buf.get(self.pos).ok_or("cbor unexpected EOF")?;
        self.pos += 1;
        Ok(b)
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(len).ok_or("cbor length overflow")?;
        let slice = self.buf.get(self.pos..end).ok_or("cbor unexpected EOF")?;
        self.pos = end;
        Ok(slice)
    }

    fn read_arg(&mut self, info: u8) -> Result<u64, String> {
        match info {
            0..=23 => Ok(info as u64),
            24 => Ok(self.read_u8()? as u64),
            25 => {
                let b = self.read_exact(2)?;
                Ok(u16::from_be_bytes([b[0], b[1]]) as u64)
            }
            26 => {
                let b = self.read_exact(4)?;
                Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64)
            }
            27 => {
                let b = self.read_exact(8)?;
                Ok(u64::from_be_bytes([
                    b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
                ]))
            }
            _ => Err("unsupported cbor additional info".to_string()),
        }
    }

    fn read_value(&mut self, depth: u8) -> Result<CborVal, String> {
        if depth > 16 {
            return Err("cbor nesting too deep".to_string());
        }
        let header = self.read_u8()?;
        let major = header >> 5;
        let info = header & 0x1f;
        match major {
            0 => Ok(CborVal::Uint(self.read_arg(info)?)),
            1 => Ok(CborVal::Neg(-1 - self.read_arg(info)? as i128)),
            2 => {
                let len = self.read_arg(info)? as usize;
                Ok(CborVal::Bytes(self.read_exact(len)?.to_vec()))
            }
            3 => {
                let len = self.read_arg(info)? as usize;
                let s = std::str::from_utf8(self.read_exact(len)?)
                    .map_err(|_| "invalid utf8 in cbor text")?;
                Ok(CborVal::Text(s.to_string()))
            }
            4 => {
                let len = self.read_arg(info)? as usize;
                if len > 1024 {
                    return Err("cbor array too large".to_string());
                }
                let mut arr = Vec::with_capacity(len);
                for _ in 0..len {
                    arr.push(self.read_value(depth + 1)?);
                }
                Ok(CborVal::Array(arr))
            }
            5 => {
                let len = self.read_arg(info)? as usize;
                if len > 1024 {
                    return Err("cbor map too large".to_string());
                }
                let mut entries = Vec::with_capacity(len);
                for _ in 0..len {
                    let k = self.read_value(depth + 1)?;
                    let v = self.read_value(depth + 1)?;
                    entries.push((k, v));
                }
                Ok(CborVal::Map(entries))
            }
            6 => {
                let _tag = self.read_arg(info)?;
                self.read_value(depth + 1)
            }
            7 => match info {
                20..=23 => Ok(CborVal::Other),
                24 => {
                    let _ = self.read_u8()?;
                    Ok(CborVal::Other)
                }
                25 => {
                    let _ = self.read_exact(2)?;
                    Ok(CborVal::Other)
                }
                26 => {
                    let _ = self.read_exact(4)?;
                    Ok(CborVal::Other)
                }
                27 => {
                    let _ = self.read_exact(8)?;
                    Ok(CborVal::Other)
                }
                _ => Err("unsupported cbor simple value".to_string()),
            },
            _ => Err("invalid cbor major type".to_string()),
        }
    }
}

pub fn parse_attestation_object(
    attestation_bytes: &[u8],
    rp_id: &str,
) -> Result<ParsedAttestation, String> {
    let mut reader = CborReader::new(attestation_bytes);
    let root = reader.read_value(0)?;
    let auth_data = root
        .map_get_text("authData")
        .and_then(|v| v.as_bytes())
        .ok_or("missing authData in attestationObject")?;

    if auth_data.len() < 55 {
        return Err("authData too short".to_string());
    }
    let expected_rp_hash = Sha256::digest(rp_id.as_bytes());
    if auth_data[0..32] != expected_rp_hash[..] {
        return Err("rpIdHash mismatch".to_string());
    }
    let flags = auth_data[32];
    if (flags & 0x01) == 0 {
        return Err("user present flag not set".to_string());
    }
    if (flags & 0x40) == 0 {
        return Err("attested credential data flag not set".to_string());
    }
    let sign_count = u32::from_be_bytes([auth_data[33], auth_data[34], auth_data[35], auth_data[36]]);
    let aaguid = hex::encode(&auth_data[37..53]);
    let cred_len = u16::from_be_bytes([auth_data[53], auth_data[54]]) as usize;
    let cred_end = 55usize
        .checked_add(cred_len)
        .ok_or("credential length overflow")?;
    if auth_data.len() <= cred_end {
        return Err("authData truncated before public key".to_string());
    }
    let credential_id = auth_data[55..cred_end].to_vec();

    let mut cose_reader = CborReader::new(&auth_data[cred_end..]);
    let cose_key = cose_reader.read_value(0)?;
    let kty = cose_key.map_get_int(1).and_then(|v| v.as_int());
    let alg = cose_key.map_get_int(3).and_then(|v| v.as_int());
    let crv = cose_key.map_get_int(-1).and_then(|v| v.as_int());
    if kty != Some(2) || alg != Some(-7) || crv != Some(1) {
        return Err("only COSE ES256 (EC2 P-256) passkeys are supported".to_string());
    }
    let x = cose_key
        .map_get_int(-2)
        .and_then(|v| v.as_bytes())
        .filter(|b| b.len() == 32)
        .ok_or("invalid P-256 x coordinate")?;
    let y = cose_key
        .map_get_int(-3)
        .and_then(|v| v.as_bytes())
        .filter(|b| b.len() == 32)
        .ok_or("invalid P-256 y coordinate")?;

    let mut sec1 = [0u8; 65];
    sec1[0] = 0x04;
    sec1[1..33].copy_from_slice(x);
    sec1[33..65].copy_from_slice(y);

    Ok(ParsedAttestation {
        credential_id,
        public_key_sec1: sec1,
        sign_count,
        aaguid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};

    fn cbor_uint(out: &mut Vec<u8>, major: u8, val: u64) {
        let prefix = major << 5;
        if val <= 23 {
            out.push(prefix | val as u8);
        } else if val <= 0xff {
            out.push(prefix | 24);
            out.push(val as u8);
        } else if val <= 0xffff {
            out.push(prefix | 25);
            out.extend_from_slice(&(val as u16).to_be_bytes());
        } else {
            out.push(prefix | 26);
            out.extend_from_slice(&(val as u32).to_be_bytes());
        }
    }

    fn cbor_neg(out: &mut Vec<u8>, val: i64) {
        cbor_uint(out, 1, (-1 - val) as u64);
    }

    fn cbor_bytes(out: &mut Vec<u8>, data: &[u8]) {
        cbor_uint(out, 2, data.len() as u64);
        out.extend_from_slice(data);
    }

    fn cbor_text(out: &mut Vec<u8>, s: &str) {
        cbor_uint(out, 3, s.len() as u64);
        out.extend_from_slice(s.as_bytes());
    }

    #[test]
    fn parses_attestation_and_verifies_es256_assertion() {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let key_pair =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
                .unwrap();
        let pub_sec1 = key_pair.public_key().as_ref();
        assert_eq!(pub_sec1.len(), 65);
        assert_eq!(pub_sec1[0], 0x04);

        // Build COSE EC2 P-256 map: {1:2, 3:-7, -1:1, -2:x, -3:y}
        let mut cose = Vec::new();
        cbor_uint(&mut cose, 5, 5);
        cbor_uint(&mut cose, 0, 1);
        cbor_uint(&mut cose, 0, 2);
        cbor_uint(&mut cose, 0, 3);
        cbor_neg(&mut cose, -7);
        cbor_neg(&mut cose, -1);
        cbor_uint(&mut cose, 0, 1);
        cbor_neg(&mut cose, -2);
        cbor_bytes(&mut cose, &pub_sec1[1..33]);
        cbor_neg(&mut cose, -3);
        cbor_bytes(&mut cose, &pub_sec1[33..65]);

        let rp_id = "localhost";
        let cred_id = b"test-cred-id-1234";
        let mut auth_data = Vec::new();
        auth_data.extend_from_slice(&Sha256::digest(rp_id.as_bytes()));
        auth_data.push(0x41); // UP | AT
        auth_data.extend_from_slice(&7u32.to_be_bytes());
        auth_data.extend_from_slice(&[0xaa; 16]); // aaguid
        auth_data.extend_from_slice(&(cred_id.len() as u16).to_be_bytes());
        auth_data.extend_from_slice(cred_id);
        auth_data.extend_from_slice(&cose);

        let mut att = Vec::new();
        cbor_uint(&mut att, 5, 2);
        cbor_text(&mut att, "fmt");
        cbor_text(&mut att, "none");
        cbor_text(&mut att, "authData");
        cbor_bytes(&mut att, &auth_data);

        let parsed = parse_attestation_object(&att, rp_id).expect("valid attestation");
        assert_eq!(parsed.credential_id, cred_id);
        assert_eq!(&parsed.public_key_sec1[..], pub_sec1);
        assert_eq!(parsed.sign_count, 7);
        assert_eq!(parsed.aaguid, "aa".repeat(16));

        // Verify assertion signature with extracted SEC1 key
        let client_data = br#"{"type":"webauthn.get","challenge":"abc","origin":"http://localhost:3000"}"#;
        let assert_auth_data = &auth_data[..37];
        let mut msg = Vec::new();
        msg.extend_from_slice(assert_auth_data);
        msg.extend_from_slice(&Sha256::digest(client_data));
        let sig = key_pair.sign(&rng, &msg).unwrap();
        assert!(verify_assertion_es256(
            &parsed.public_key_sec1,
            assert_auth_data,
            client_data,
            sig.as_ref()
        ));
        assert!(!verify_assertion_es256(
            &parsed.public_key_sec1,
            assert_auth_data,
            br#"{"type":"webauthn.get","challenge":"wrong"}"#,
            sig.as_ref()
        ));
    }

    #[test]
    fn rejects_wrong_rp_hash() {
        let mut auth_data = vec![0u8; 60];
        auth_data[32] = 0x41;
        let mut att = Vec::new();
        cbor_uint(&mut att, 5, 1);
        cbor_text(&mut att, "authData");
        cbor_bytes(&mut att, &auth_data);
        assert!(parse_attestation_object(&att, "example.com").is_err());
    }
}
