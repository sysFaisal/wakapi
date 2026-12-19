//! Port of Go `utils/auth.go` password hashing (Argon2id + pepper, with legacy
//! bcrypt verification). The PHC string is byte-compatible with
//! `github.com/alexedwards/argon2id`: `$argon2id$v=19$m=65536,t=1,p=N$salt$hash`
//! with a 16-byte salt, 32-byte output and `p` = available CPUs by default.

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};

/// Go `strings.TrimSpace(plain) + pepper` (both hash and compare).
fn peppered(plain: &str, pepper: &str) -> String {
    format!("{}{}", plain.trim(), pepper)
}

/// Go `utils.HashArgon2Id` with `argon2id.DefaultParams`
/// (Memory 64*1024 KiB, Iterations 1, Parallelism NumCPU, Salt 16, Key 32).
pub fn hash_password(plain: &str, pepper: &str) -> Result<String, String> {
    let mut salt_bytes = [0u8; 16];
    getrandom::fill(&mut salt_bytes).map_err(|e| format!("failed to read random salt: {e}"))?;
    let salt = SaltString::encode_b64(&salt_bytes).map_err(|e| e.to_string())?;
    let parallel = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(255) as u32;
    let params = Params::new(64 * 1024, 1, parallel, Some(32))
        .map_err(|e| format!("invalid argon2 params: {e}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    argon
        .hash_password(peppered(plain, pepper).as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| format!("failed to hash password: {e}"))
}

/// Go `utils.ComparePassword`: Argon2id when the hash starts with
/// `$argon2id$`, otherwise bcrypt (legacy hashes).
pub fn compare_password(hashed: &str, plain: &str, pepper: &str) -> bool {
    if hashed.starts_with("$argon2id$") {
        let Ok(parsed) = PasswordHash::new(hashed) else {
            return false;
        };
        return Argon2::default()
            .verify_password(peppered(plain, pepper).as_bytes(), &parsed)
            .is_ok();
    }
    if hashed.is_empty() {
        return false;
    }
    bcrypt::verify(peppered(plain, pepper), hashed).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Produced by Go `utils.HashArgon2Id("password123", "")` (used by the
    /// parity seed as user3's stored password).
    const GO_HASH: &str = "$argon2id$v=19$m=65536,t=1,p=8$oy9X7asLWvK9mvApyMCf9g$l57M3zi2hSnIoSqIWcZQfBmiPVJI3hMqSZ2JacjE2QQ";

    #[test]
    fn verifies_go_argon2id_hash() {
        assert!(compare_password(GO_HASH, "password123", ""));
        assert!(!compare_password(GO_HASH, "wrong", ""));
    }

    #[test]
    fn pepper_and_trim_match_go() {
        let h = hash_password("  secret  ", "pepper").unwrap();
        assert!(h.starts_with("$argon2id$v=19$m=65536,t=1,p="));
        assert!(compare_password(&h, "secret", "pepper"));
        assert!(!compare_password(&h, "secret", ""));
        assert!(!compare_password(&h, "secret", "other"));
    }

    #[test]
    fn empty_hash_never_matches() {
        assert!(!compare_password("", "", ""));
        assert!(!compare_password("", "x", ""));
    }
}
