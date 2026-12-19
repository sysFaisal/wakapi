//! Parity helper: builds a `wakapi_auth` cookie with the same
//! gorilla/securecookie-compatible encoding the server uses, so the Fase 4
//! parity harness can send an *identical* request (same cookie value) to both
//! the Go and the Rust implementation.
//!
//! ```text
//! cargo run --bin cookiegen -- \
//!     --key <base64 cookie_key> --username user1 --hash '<argon2id hash>'
//! ```
//!
//! `--hash` is the value stored in `users.password`; the cookie carries
//! `sha256(hash)` (Go `HashPasswordBinding`), never the hash itself.
//! Pass `--binding <hex>` to inject a deliberately wrong binding (parity case
//! "cookie structurally valid but password changed").

use wakapi_rs::config::Config;
use wakapi_rs::utils::cookie;

fn usage() -> ! {
    eprintln!(
        "usage: cookiegen --key <base64> --username <id> (--hash <stored password> | --binding <hex>) [--ttl <secs>] [--now-offset <secs>]\n       cookiegen --key <base64> --decode <cookie-value>"
    );
    std::process::exit(2);
}

fn main() {
    let mut key_b64 = String::new();
    let mut username = String::new();
    let mut hash: Option<String> = None;
    let mut binding: Option<String> = None;
    let mut ttl: i64 = 172_800;
    let mut now_offset: i64 = 0;
    let mut decode: Option<String> = None;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].clone();
        let value = args.get(i + 1).cloned().unwrap_or_else(|| usage());
        match flag.as_str() {
            "--key" => key_b64 = value,
            "--username" => username = value,
            "--hash" => hash = Some(value),
            "--binding" => binding = Some(value),
            "--ttl" => ttl = value.parse().unwrap_or_else(|_| usage()),
            "--now-offset" => now_offset = value.parse().unwrap_or_else(|_| usage()),
            "--decode" => decode = Some(value),
            _ => usage(),
        }
        i += 2;
    }

    use base64::Engine as _;
    let key_bytes = base64::engine::general_purpose::STANDARD
        .decode(key_b64.trim())
        .unwrap_or_else(|e| {
            eprintln!("cookiegen: invalid base64 --key: {e}");
            std::process::exit(1);
        });

    let mut cfg = Config::default();
    cfg.security.cookie_key_bytes = key_bytes;
    cfg.security.cookie_max_age = ttl;

    if let Some(value) = decode {
        // raw payload decode (no expiry check) — mirrors the Go helper's
        // `decode` mode, which only runs securecookie.Decode.
        let (hk, bk) = cookie::auth_keys(&cfg);
        let payload = cookie::decode_secure_cookie(cookie::AUTH_COOKIE_NAME, &value, &hk, &bk)
            .unwrap_or_else(|e| {
                eprintln!("cookiegen: decode failed: {e}");
                std::process::exit(1);
            });
        let data: cookie::AuthCookieData = serde_json::from_slice(&payload).unwrap_or_else(|e| {
            eprintln!("cookiegen: payload is invalid: {e}");
            std::process::exit(1);
        });
        println!("{}", serde_json::to_string(&data).expect("serialize"));
        return;
    }

    if username.is_empty() || (hash.is_none() && binding.is_none()) {
        usage();
    }

    let expiry = chrono::Utc::now().timestamp() + now_offset + ttl;
    let password_hash = hash.unwrap_or_default();

    let value = if let Some(b) = binding {
        // Build the payload directly with a caller-supplied (wrong) binding.
        let data = cookie::AuthCookieData {
            username: username.clone(),
            password: b,
            expiry,
        };
        let payload = serde_json::to_vec(&data).expect("serialize");
        let (hk, bk) = cookie::auth_keys(&cfg);
        cookie::encode_secure_cookie(cookie::AUTH_COOKIE_NAME, &payload, &hk, &bk)
            .expect("encode cookie")
    } else {
        cookie::create_auth_cookie_with_expiry(&cfg, &username, &password_hash, expiry)
            .expect("encode cookie")
    };

    println!("{value}");
}
