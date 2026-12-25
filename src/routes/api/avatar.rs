use axum::extract::Path;
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};

use crate::errors::go_not_found_response;

/// Go route is `/avatar/{hash}.svg`; a wildcard + suffix check reproduces its
/// 404 for missing `.svg`, empty hash, or multi-segment paths.
pub async fn get(Path(rest): Path<String>) -> Response {
    let hash = match rest.strip_suffix(".svg") {
        Some(h) if !h.is_empty() && !h.contains('/') => h,
        _ => return go_not_found_response(),
    };
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, "image/svg+xml"),
            (CACHE_CONTROL, "max-age=2592000"),
        ],
        make_identicon(hash),
    )
        .into_response()
}

/// ponytail: minimal deterministic identicon seeded like Go's
/// avatars.generateSeed (rotate-left-8 xor), instead of porting the full
/// codeberg/avatars DiceBear sprite tables. Upgrade: port avatars.go if
/// byte-identical avatars are required.
fn make_identicon(seed_str: &str) -> String {
    let mut seed: u64 = 0;
    for &b in seed_str.as_bytes() {
        seed = seed.rotate_left(8) ^ u64::from(b);
    }
    let mut next = move || {
        seed = (25214903917u64.wrapping_mul(seed).wrapping_add(11)) % 281474976710656;
        seed as u32
    };
    const COLORS: [&str; 8] = [
        "#5bc0de", "#5cb85c", "#428bca", "#03396c", "#005b96", "#6497b1", "#1b85b8", "#ae5a41",
    ];
    let color = COLORS[(next() as usize) % COLORS.len()];
    let mut s = String::from(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20' version='1.1' \
         shape-rendering='crispEdges'>",
    );
    s.push_str("<rect width='20' height='20' fill='#eeeeee'/>");
    for row in 0..5 {
        for col in 0..3 {
            if next() % 2 == 0 {
                for c in [col, 4 - col] {
                    s.push_str(&format!(
                        "<path d='M{} {}h4v4h-4z' fill='{}'/>",
                        c * 4,
                        row * 4,
                        color
                    ));
                }
            }
        }
    }
    s.push_str("</svg>");
    s
}
