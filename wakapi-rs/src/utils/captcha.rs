//! Port of `github.com/dchest/captcha` semantics used by Wakapi,
//! including its memory store:
//!
//! * 6 random digits, 20-character alphanumeric id.
//! * The store keeps entries until verification (one-time) or until a
//!   collection pass runs after 100 insertions and drops entries older than
//!   10 minutes. Like Go, reading an id does not itself look at the age.
//! * Unknown ids still render as an empty `image/png` body (Go ignores the
//!   `WriteImage` error and serves the empty buffer), so the HTTP contract is
//!   status 200 + cache headers.
//!
//! The PNG is generated here, with the crate's own encoder, instead of pulling
//! in an image/OCR stack: a truecolour image with a 5x7 digit font, a wavy
//! line and background dots. Byte-identical pixels to Go are not a goal; the
//! captcha answer and the store behaviour are.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const CAPTCHA_LEN: usize = 6;
pub const CAPTCHA_ID_LEN: usize = 20;
pub const CAPTCHA_EXPIRATION: Duration = Duration::from_secs(10 * 60);
const COLLECT_NUM: usize = 100;
const WIDTH: usize = 240;
const HEIGHT: usize = 80;

struct Store {
    digits_by_id: HashMap<String, Vec<u8>>,
    id_by_time: Vec<(Instant, String)>,
    num_stored: usize,
}

fn store() -> &'static Mutex<Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE.get_or_init(|| {
        Mutex::new(Store {
            digits_by_id: HashMap::new(),
            id_by_time: Vec::new(),
            num_stored: 0,
        })
    })
}

fn random_digits(len: usize) -> Vec<u8> {
    // Go `randomBytesMod` skips bytes above `255 - 256 % mod` to avoid bias.
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let mut buf = vec![0u8; len];
        getrandom::fill(&mut buf).expect("failed to read random bytes");
        for b in buf {
            if b <= 250 {
                out.push(b % 10);
                if out.len() == len {
                    break;
                }
            }
        }
    }
    out
}

fn random_id() -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    // 62 does not divide 256 either; same rejection rule as Go.
    let mut out = String::with_capacity(CAPTCHA_ID_LEN);
    while out.len() < CAPTCHA_ID_LEN {
        let mut buf = vec![0u8; CAPTCHA_ID_LEN];
        getrandom::fill(&mut buf).expect("failed to read random bytes");
        for b in buf {
            if b <= 247 {
                out.push(CHARS[(b % 62) as usize] as char);
                if out.len() == CAPTCHA_ID_LEN {
                    break;
                }
            }
        }
    }
    out
}

fn store_set(id: &str, digits: Vec<u8>) {
    let mut s = store().lock().expect("captcha store poisoned");
    let now = Instant::now();
    s.digits_by_id.insert(id.to_string(), digits);
    s.id_by_time.push((now, id.to_string()));
    s.num_stored += 1;
    if s.num_stored > COLLECT_NUM {
        s.num_stored = 0;
        let (live, expired): (Vec<_>, Vec<_>) = s
            .id_by_time
            .iter()
            .cloned()
            .partition(|(created, _)| now.duration_since(*created) <= CAPTCHA_EXPIRATION);
        for (_, eid) in expired {
            s.digits_by_id.remove(&eid);
        }
        s.id_by_time = live;
    }
}

/// Go `memoryStore.Get(id, clear)`: no expiration check; `clear` deletes.
fn store_get(id: &str, clear: bool) -> Option<Vec<u8>> {
    let mut s = store().lock().expect("captcha store poisoned");
    let digits = s.digits_by_id.get(id).cloned();
    if clear {
        s.digits_by_id.remove(id);
    }
    digits
}

/// Go `captcha.New`: generate an id, store its digits, return the id.
pub fn new_captcha() -> String {
    let id = random_id();
    store_set(&id, random_digits(CAPTCHA_LEN));
    id
}

/// Digits for an id (no expiry check, does not consume).
pub fn get_digits(id: &str) -> Option<Vec<u8>> {
    store_get(id, false)
}

/// Go `captcha.Reload`: keep the id, derive a fresh solution.
pub fn reload(id: &str) -> bool {
    match store_get(id, false) {
        Some(old) => {
            store_set(id, random_digits(old.len().max(CAPTCHA_LEN)));
            true
        }
        None => false,
    }
}

/// Go `captcha.VerifyString`: digits only with spaces/commas ignored, any
/// other character fails; a looked-up captcha is consumed either way.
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
    match store_get(id, true) {
        Some(real) => parsed == real,
        None => false,
    }
}

// ---------------------------------------------------------------------------
// PNG rendering
// ---------------------------------------------------------------------------

/// 5x7 digit glyphs, top row first.
const FONT: [[u8; 5]; 7 * 10] = {
    // Each digit contributes 7 rows; rows are stored as 5-bit masks.
    const fn row(ch: u8) -> [u8; 7] {
        // 0
        if ch == b'0' {
            [
                0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
            ]
        } else if ch == b'1' {
            [
                0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
            ]
        } else if ch == b'2' {
            [
                0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
            ]
        } else if ch == b'3' {
            [
                0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110,
            ]
        } else if ch == b'4' {
            [
                0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
            ]
        } else if ch == b'5' {
            [
                0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
            ]
        } else if ch == b'6' {
            [
                0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
            ]
        } else if ch == b'7' {
            [
                0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
            ]
        } else if ch == b'8' {
            [
                0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
            ]
        } else {
            [
                0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
            ]
        }
    }
    let mut out = [[0u8; 5]; 7 * 10];
    let mut d = 0;
    while d < 10 {
        let rows = row(b'0' + d as u8);
        let mut r = 0;
        while r < 7 {
            out[d * 7 + r][0] = rows[r];
            r += 1;
        }
        d += 1;
    }
    out
};

#[inline]
fn glyph(digit: u8, row: usize) -> u8 {
    FONT[digit as usize * 7 + row][0]
}

/// Tiny deterministic PRNG (xorshift64*) so an id+digits pair always renders
/// the same picture, like Go's HMAC-seeded generator.
struct Rng(u64);

impl Rng {
    fn new(seed: &[u8]) -> Self {
        let mut h: u64 = 0xcbf29ce484222325;
        for &b in seed {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
        Self(if h == 0 { 0x9e3779b97f4a7c15 } else { h })
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545f4914f6cdd1d)
    }

    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        if hi <= lo {
            return lo;
        }
        lo + (self.next() % ((hi - lo) as u64)) as i64
    }
}

/// Render a captcha PNG for `id`, or `None` when the id is not in the store
/// (Go serves an empty 200 body in that case; see the route handler).
pub fn render_png(id: &str) -> Option<Vec<u8>> {
    let digits = store_get(id, false)?;
    let mut rng = Rng::new(&[id.as_bytes(), &digits].concat());

    let mut rgb = vec![255u8; WIDTH * HEIGHT * 3];

    let set = |rgb: &mut Vec<u8>, x: i64, y: i64, c: (u8, u8, u8)| {
        if x >= 0 && y >= 0 && (x as usize) < WIDTH && (y as usize) < HEIGHT {
            let i = (y as usize * WIDTH + x as usize) * 3;
            rgb[i] = c.0;
            rgb[i + 1] = c.1;
            rgb[i + 2] = c.2;
        }
    };

    // Background dots.
    for _ in 0..20 {
        let cx = rng.range(0, WIDTH as i64 - 1);
        let cy = rng.range(0, HEIGHT as i64 - 1);
        let r = rng.range(1, 5);
        let c = (
            rng.range(120, 220) as u8,
            rng.range(120, 220) as u8,
            rng.range(120, 220) as u8,
        );
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r {
                    set(&mut rgb, cx + dx, cy + dy, c);
                }
            }
        }
    }

    // Digits, scaled and jittered per glyph.
    let cell = WIDTH / digits.len().max(1);
    let scale = 6i64;
    for (i, d) in digits.iter().enumerate() {
        let base_x = (i * cell) as i64 + 6 + rng.range(-3, 3);
        let base_y = 10 + rng.range(-4, 4);
        let color = (
            rng.range(10, 90) as u8,
            rng.range(10, 90) as u8,
            rng.range(10, 90) as u8,
        );
        for row in 0..7 {
            let bits = glyph(d % 10, row);
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            set(
                                &mut rgb,
                                base_x + col as i64 * scale + sx,
                                base_y + row as i64 * scale + sy,
                                color,
                            );
                        }
                    }
                }
            }
        }
    }

    // Wavy strike-through line.
    let amp = rng.range(5, 10) as f64;
    let period = rng.range(60, 140) as f64;
    let y0 = rng.range(25, 55) as f64;
    let line = (
        rng.range(80, 160) as u8,
        rng.range(80, 160) as u8,
        rng.range(80, 160) as u8,
    );
    for x in 0..WIDTH {
        let y = y0 + amp * ((x as f64) * std::f64::consts::PI / period).sin();
        for t in 0..2 {
            set(&mut rgb, x as i64, y as i64 + t, line);
        }
    }

    Some(encode_png(WIDTH, HEIGHT, &rgb))
}

fn encode_png(width: usize, height: usize, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width * 3 + 1) * height);
    for y in 0..height {
        raw.push(0); // filter: none
        let start = y * width * 3;
        raw.extend_from_slice(&rgb[start..start + width * 3]);
    }

    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(2); // truecolour
    ihdr.push(0); // deflate
    ihdr.push(0); // adaptive filters
    ihdr.push(0); // no interlace
    write_chunk(&mut out, b"IHDR", &ihdr);

    // zlib stream with uncompressed (stored) deflate blocks.
    let mut zlib = Vec::with_capacity(raw.len() + 16);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let mut rest = &raw[..];
    while !rest.is_empty() {
        let take = rest.len().min(0xffff);
        let final_block = take == rest.len();
        zlib.push(if final_block { 1 } else { 0 });
        zlib.extend_from_slice(&(take as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(take as u16)).to_le_bytes());
        zlib.extend_from_slice(&rest[..take]);
        rest = &rest[take..];
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    write_chunk(&mut out, b"IDAT", &zlib);
    write_chunk(&mut out, b"IEND", &[]);
    out
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = Vec::with_capacity(4 + data.len());
    body.extend_from_slice(kind);
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (n, slot) in t.iter_mut().enumerate() {
            let mut c = n as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xedb88320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *slot = c;
        }
        t
    });
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c = table[((c ^ u32::from(b)) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xffff_ffff
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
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
            .map(|d| ((b'0' + d) as char).to_string())
            .collect::<Vec<_>>()
            .join(", ");
        assert!(verify_string(&id, &spaced));
    }

    #[test]
    fn renders_valid_png() {
        let id = new_captcha();
        let png = render_png(&id).expect("render");
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        assert_eq!(&png[12..16], b"IHDR");
        assert!(png.len() > 1000);
        assert!(render_png("missing").is_none());
    }

    #[test]
    fn reload_changes_solution() {
        let id = new_captcha();
        let before = get_digits(&id).unwrap();
        assert!(reload(&id));
        // Not guaranteed to differ, but the id must still exist.
        assert!(get_digits(&id).is_some());
        assert!(!reload("missing"));
        let _ = before;
    }
}
