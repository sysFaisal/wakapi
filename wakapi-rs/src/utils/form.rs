//! Minimal `application/x-www-form-urlencoded` parser mirroring Go
//! `r.ParseForm` for the fields Fase 4 needs. Keeps every value (repeated
//! fields like `key` in project-label forms) and decodes `+` as space and
//! `%XX` escapes.

#[derive(Debug, Clone, Default)]
pub struct Form {
    pairs: Vec<(String, String)>,
}

impl Form {
    pub fn parse(bytes: &[u8]) -> Self {
        let raw = String::from_utf8_lossy(bytes);
        let mut pairs = Vec::new();
        for part in raw.split('&') {
            if part.is_empty() {
                continue;
            }
            let (k, v) = part.split_once('=').unwrap_or((part, ""));
            pairs.push((decode(k), decode(v)));
        }
        Self { pairs }
    }

    /// Go `r.PostFormValue` / `r.FormValue` (first occurrence).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn value(&self, key: &str) -> String {
        self.get(key).unwrap_or("").to_string()
    }

    /// True when every supplied key is in `allowed`. Go's gorilla/schema
    /// `Decoder` (used for login/signup) rejects unknown keys with
    /// `UnknownKeyError`, which handlers turn into "missing parameters".
    pub fn has_only(&self, allowed: &[&str]) -> bool {
        self.pairs
            .iter()
            .all(|(k, _)| allowed.contains(&k.as_str()))
    }

    /// All values for a repeated key (Go `r.Form[key]`).
    pub fn get_all(&self, key: &str) -> Vec<String> {
        self.pairs
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .collect()
    }
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hi = hex(bytes[i + 1]);
                let lo = hex(bytes[i + 2]);
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    out.push(hi * 16 + lo);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_decodes() {
        let f = Form::parse(b"action=add_label&key=a+b&key=c%2Fd&empty=");
        assert_eq!(f.value("action"), "add_label");
        assert_eq!(f.get_all("key"), vec!["a b", "c/d"]);
        assert_eq!(f.value("empty"), "");
        assert_eq!(f.value("missing"), "");
    }

    #[test]
    fn rejects_unknown_keys() {
        let f = Form::parse(b"username=a&password=b&extra=c");
        assert!(!f.has_only(&["username", "password"]));
        assert!(Form::parse(b"username=a&password=b").has_only(&["username", "password"]));
    }
}
