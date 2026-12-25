//! Minimal SVG badge renderer mirroring narqo/go-badge's flat template
//! (used by Go `routes/api/badge.go`).
//!
//! ponytail: text widths use a 6px/char estimate + 13px slack instead of
//! VeraSans font metrics, so geometry is not pixel-identical to Go.
//! Upgrade: embed a TTF measurer if pixel parity matters.

pub fn color_scheme(name: &str) -> Option<&'static str> {
    match name {
        "brightgreen" => Some("#4c1"),
        "green" => Some("#97ca00"),
        "yellow" => Some("#dfb317"),
        "yellowgreen" => Some("#a4a61d"),
        "orange" => Some("#fe7d37"),
        "red" => Some("#e05d44"),
        "blue" => Some("#007ec6"),
        "grey" | "gray" => Some("#555"),
        "lightgrey" | "lightgray" => Some("#9f9f9f"),
        _ => None,
    }
}

fn measure(s: &str) -> f64 {
    // ponytail: average glyph width for 11px DejaVu/Verdana.
    s.chars().count() as f64 * 6.0 + 13.0
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{}", v)
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Color may be a scheme name or a raw `#hex` value (Go `badge.Color.String`).
pub fn render_bytes(subject: &str, status: &str, color: &str) -> String {
    let color = color_scheme(color).unwrap_or(color);
    let subject_dx = measure(subject);
    let status_dx = measure(status);
    let dx = subject_dx + status_dx;
    let subject_x = subject_dx / 2.0 + 1.0;
    let status_x = subject_dx + status_dx / 2.0 - 1.0;
    let esc_sub = esc(subject);
    let esc_stat = esc(status);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{}\" height=\"20\">\n  \
         <linearGradient id=\"smooth\" x2=\"0\" y2=\"100%\">\n    \
         <stop offset=\"0\" stop-color=\"#bbb\" stop-opacity=\".1\"/>\n    \
         <stop offset=\"1\" stop-opacity=\".1\"/>\n  \
         </linearGradient>\n\n  \
         <mask id=\"round\">\n    \
         <rect width=\"{}\" height=\"20\" rx=\"3\" fill=\"#fff\"/>\n  \
         </mask>\n\n  \
         <g mask=\"url(#round)\">\n    \
         <rect width=\"{}\" height=\"20\" fill=\"#555\"/>\n    \
         <rect x=\"{}\" width=\"{}\" height=\"20\" fill=\"{}\"/>\n    \
         <rect width=\"{}\" height=\"20\" fill=\"url(#smooth)\"/>\n  \
         </g>\n\n  \
         <g fill=\"#fff\" text-anchor=\"middle\" font-family=\"DejaVu Sans,Verdana,Geneva,sans-serif\" font-size=\"11\">\n    \
         <text x=\"{}\" y=\"15\" fill=\"#010101\" fill-opacity=\".3\">{}</text>\n    \
         <text x=\"{}\" y=\"14\">{}</text>\n    \
         <text x=\"{}\" y=\"15\" fill=\"#010101\" fill-opacity=\".3\">{}</text>\n    \
         <text x=\"{}\" y=\"14\">{}</text>\n  \
         </g>\n\
         </svg>\n",
        fmt_num(dx),
        fmt_num(dx),
        fmt_num(subject_dx),
        fmt_num(subject_dx),
        fmt_num(status_dx),
        color,
        fmt_num(dx),
        fmt_num(subject_x),
        esc_sub,
        fmt_num(subject_x),
        esc_sub,
        fmt_num(status_x),
        esc_stat,
        fmt_num(status_x),
        esc_stat,
    )
}
