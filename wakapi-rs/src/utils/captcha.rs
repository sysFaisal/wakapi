//! Port of `github.com/dchest/captcha` store semantics used by Wakapi:
//! 6 random digits, 20-character alphanumeric id, one-time verification and a
//! 10-minute expiry. The PNG rendering is added in Fase 4.3
//! (`utils::captcha::render_png`).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const CAPTCHA_LEN: usize = 6;
pub const CAPTCHA_ID_LEN: usize = 20;
pub const CAPTCHA_EXPIRATION: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone)]
struct Entry {
    digits: Vec<u8>,
    created: Instant,
}

fn store() -> &'static Mutex<HashMap<String, Entry>> {
    static STORE: OnceLock<Mutex<HashMap<String, Entry>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn random_digits(len: usize) -> Vec<u8> {
    let mut b = vec![0u8; len];
    getrandom::fill(&mut b).expect("failed to read random bytes");
    b.iter().map(|v| v % 10).collect()
}

fn random_id() -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut b = vec![0u8; CAPTCHA_ID_LEN];
    getrandom::fill(&mut b).expect("failed to read random bytes");
    b.iter()
        .map(|v| CHARS[*v as usize % CHARS.len()] as char)
        .collect()
}

/// Go `captcha.New`: generate an id, store its digits, return the id.
pub fn new_captcha() -> String {
    let id = random_id();
    let mut map = store().lock().expect("captcha store poisoned");
    let now = Instant::now();
    // Go's store collects expired entries once it holds more than 100.
    if map.len() > 100 {
        map.retain(|_, e| now.duration_since(e.created) < CAPTCHA_EXPIRATION);
    }
    map.insert(
        id.clone(),
        Entry {
            digits: random_digits(CAPTCHA_LEN),
            created: now,
        },
    );
    id
}

/// Digits for an id, if it exists and has not expired (does not consume).
pub fn get_digits(id: &str) -> Option<Vec<u8>> {
    let mut map = store().lock().expect("captcha store poisoned");
    let now = Instant::now();
    match map.get(id) {
        Some(e) if now.duration_since(e.created) < CAPTCHA_EXPIRATION => Some(e.digits.clone()),
        Some(_) => {
            map.remove(id);
            None
        }
        None => None,
    }
}

/// Go `captcha.Reload`: give an existing id a fresh solution.
pub fn reload(id: &str) -> bool {
    let mut map = store().lock().expect("captcha store poisoned");
    match map.get_mut(id) {
        Some(e) => {
            e.digits = random_digits(CAPTCHA_LEN);
            e.created = Instant::now();
            true
        }
        None => false,
    }
}

/// Go `captcha.VerifyString`: digits only, spaces/commas ignored; the captcha
/// is consumed on verification (successful or not).
pub fn verify_string(id: &str, digits: &str) -> bool {
    if digits.is_empty() {
        return false;
    }
    let mut parsed = Vec::with_capacity(digits.len());
    for ch in digits.bytes() {
        match ch {
            b'0'..=b'9' => parsed.push(ch - b'0'),
            b' ' | b',' => {}
            _ => return false,
        }
    }
    if parsed.is_empty() {
        return false;
    }
    let mut map = store().lock().expect("captcha store poisoned");
    let Some(entry) = map.remove(id) else {
        return false;
    };
    if Instant::now().duration_since(entry.created) >= CAPTCHA_EXPIRATION {
        return false;
    }
    parsed == entry.digits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_and_consumes() {
        let id = new_captcha();
        let digits = get_digits(&id).expect("captcha exists");
        let answer: String = digits.iter().map(|d| (b'0' + d) as char).collect();
        assert!(verify_string(&id, &answer));
        assert!(!verify_string(&id, &answer));
        assert!(!verify_string("missing", "123456"));
        assert!(!verify_string("missing", "12x"));
    }

    #[test]
    fn accepts_spaces_and_commas() {
        let id = new_captcha();
        let digits = get_digits(&id).expect("captcha exists");
        let spaced = digits
            .iter()
            .map(|d| (b'0' + d) as char)
            .collect::<Vec<_>>()
            .join(", ");
        assert!(verify_string(&id, &spaced));
    }
}
