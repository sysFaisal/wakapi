use std::collections::HashMap;

/// Go `strutil.Capitalize`: upper-case the first rune, lower-case the rest.
pub fn capitalize_go(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first
            .to_uppercase()
            .chain(chars.flat_map(|c| c.to_lowercase()))
            .collect(),
    }
}

/// Matches Go `wildmatch.NewWildMatch(pattern).IsMatch(value)` for the `*`
/// and `?` wildcards used by aliases.
pub fn wildmatch(pattern: &str, value: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let v: Vec<char> = value.chars().collect();
    let (mut pi, mut vi) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);
    while vi < v.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == v[vi]) {
            pi += 1;
            vi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            mark = vi;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            vi = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Mirrors Go `models.CanonicalName`: only languages/editors/os (and ai
/// models, unused in summaries) are canonicalized; others pass through.
pub fn canonical_name(
    value: &str,
    entity_type: i64,
    canonical_language_names: &HashMap<String, String>,
) -> String {
    // SummaryLanguage=1, SummaryEditor=2, SummaryOS=3, SummaryAiModel=9
    match entity_type {
        1 => canonical_language(value, canonical_language_names),
        2 | 3 | 9 => capitalize_go(value),
        _ => value.to_string(),
    }
}

/// Mirrors Go `models.CanonicalName`. Language uses config's
/// canonical_language_names; editors/OSes/AI models have an empty map and fall
/// back to Capitalize. Other summary types are not canonicalized by the caller.
pub fn canonical_language(value: &str, map: &HashMap<String, String>) -> String {
    if value.is_empty() {
        return String::new();
    }
    let lookup: String = value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    if let Some(canonical) = map.get(&lookup) {
        return canonical.clone();
    }
    capitalize_go(value)
}

#[derive(Debug, Clone, Default)]
pub struct ParsedUserAgent {
    pub os: String,
    pub editor: String,
    pub ai_model: String,
}

const AI_TOOLS: &[&str] = &[
    "claude", "claude-code", "chatgpt", "copilot", "github-copilot-cli", "codex", "codex-cli",
    "continue", "cody", "roo-code", "roocode", "opencode", "opencode-cli", "cursor",
    "cursor-agent", "cursor-agent-cli", "windsurf", "qoder", "kiro", "cline", "cline-cli",
    "qwen-code", "qwen-code-cli", "pi", "goose", "amp", "grok-build", "codebuff",
    "codebuff-cli", "codewhale", "codewhale-cli", "crush", "crush-cli", "devin", "droid",
    "droid-cli", "forge", "forge-cli", "hermes", "ibm-bob", "ibm-bob-cli", "kilo-code",
    "kilo-code-cli", "kimi-code", "kimi-code-cli", "lingtai-tui", "mistral-vibe",
    "mistral-vibe-cli", "mux", "omp", "omp-cli", "openclaw", "openclaw-cli", "open-design",
    "quickdesk", "warp", "zcode", "zed", "zerostack",
];

const KNOWN_OS: &[&str] = &["linux", "windows", "macos", "darwin", "win", "mac", "wsl"];

/// Port of Go `utils.ParseUserAgent` for WakaTime-style / browser-prefixed
/// user agents. ponytail: browser UA fallback parsing (mileusna/useragent) is
/// not ported yet; unrecognized UAs yield an empty parsed result, matching Go
/// for non-browser UAs like "curl/..." and "Python-urllib/...".
pub fn parse_user_agent(ua: &str) -> ParsedUserAgent {
    let trimmed = ua.trim();
    if trimmed.is_empty() {
        return ParsedUserAgent::default();
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() >= 2 {
        let first = parts[0].to_lowercase();
        if first.starts_with("wakatime/")
            || first.starts_with("chrome/")
            || first.starts_with("firefox/")
            || first.starts_with("edge/")
        {
            let ai_model = extract_ai_model(&parts);
            let mut editor = extract_editor(&parts, &ai_model);
            if editor == "KTextEditor" {
                editor = "kate".to_string();
            }
            if editor == "claude-code" {
                editor = "Claude".to_string();
            }
            let mut os = extract_os(&parts);
            if os.is_empty() && first.starts_with("wakatime/") {
                return ParsedUserAgent::default();
            }
            if os == "win" {
                os = "windows".to_string();
            } else if os == "darwin" {
                os = "macos".to_string();
            }
            let mut os_all_caps = false;
            if trimmed.contains("-WSL2-") {
                os = "wsl".to_string();
                os_all_caps = true;
            }
            os = if os_all_caps {
                os.to_uppercase()
            } else {
                capitalize_go(&os)
            };
            return ParsedUserAgent {
                os,
                editor,
                ai_model,
            };
        }
    }
    ParsedUserAgent::default()
}

fn is_digit(b: u8) -> bool {
    b.is_ascii_digit()
}

fn is_runtime(lower_name: &str) -> bool {
    if lower_name == "python" || lower_name == "go" {
        return true;
    }
    let bytes = lower_name.as_bytes();
    if lower_name.starts_with("python") && bytes.len() > 6 && is_digit(bytes[6]) {
        return true;
    }
    if lower_name.starts_with("go") && bytes.len() > 2 && is_digit(bytes[2]) {
        return true;
    }
    false
}

fn is_ai_harness(lower_name: &str) -> bool {
    lower_name.ends_with("-cli")
        || lower_name.ends_with("-tui")
        || lower_name.starts_with("antigravity-")
        || lower_name.starts_with("codex-")
        || AI_TOOLS.contains(&lower_name)
}

/// Returns (is_plugin, editor). Mirrors Go extractPluginEditor.
fn extract_plugin_editor(name: &str) -> (bool, String) {
    let lower = name.to_lowercase();
    if let Some(stripped) = name.strip_suffix("-wakatime") {
        let _ = stripped; // candidate keeps original casing, suffix is ASCII
        let candidate = &name[..name.len() - "-wakatime".len()];
        if !KNOWN_OS.contains(&candidate.to_lowercase().as_str()) {
            return (true, candidate.to_string());
        }
        return (true, String::new());
    }
    if lower.ends_with("-wakatime") {
        // case-insensitive suffix where strip_suffix missed; preserve candidate
        let candidate = &name[..name.len() - "-wakatime".len()];
        if !KNOWN_OS.contains(&candidate.to_lowercase().as_str()) {
            return (true, candidate.to_string());
        }
        return (true, String::new());
    }
    if lower == "wakatime.nvim" {
        return (true, "neovim".to_string());
    }
    (false, String::new())
}

fn extract_ai_model(parts: &[&str]) -> String {
    let mut candidates: Vec<&str> = Vec::new();
    for p in &parts[1..] {
        if !p.contains('/') {
            continue;
        }
        let name = p.split('/').next().unwrap_or("").to_lowercase();
        if name == "wakatime" || name == "wakatime-ls" || name == "wakatime-cli" {
            continue;
        }
        if is_runtime(&name) {
            continue;
        }
        let (is_plugin, _) = extract_plugin_editor(&name);
        if is_plugin {
            continue;
        }
        candidates.push(p);
    }
    if candidates.len() < 2 {
        return String::new();
    }
    let c0_name = candidates[0].split('/').next().unwrap_or("");
    if is_ai_harness(&c0_name.to_lowercase()) {
        return String::new();
    }
    c0_name.to_string()
}

fn extract_editor(parts: &[&str], ai_model: &str) -> String {
    let mut primary = String::new();
    let mut plugin = String::new();
    let mut harness = String::new();
    for p in &parts[1..] {
        if !p.contains('/') {
            continue;
        }
        let name = p.split('/').next().unwrap_or("");
        let lower = name.to_lowercase();
        if lower == "wakatime" || lower == "wakatime-ls" || lower == "wakatime-cli" {
            continue;
        }
        if is_runtime(&lower) {
            continue;
        }
        let (is_plugin, plugin_editor) = extract_plugin_editor(name);
        if is_plugin {
            if !plugin_editor.is_empty() {
                plugin = plugin_editor;
            }
            continue;
        }
        if !ai_model.is_empty() && lower == ai_model.to_lowercase() {
            continue;
        }
        if is_ai_harness(&lower) {
            if harness.is_empty() {
                harness = name.to_string();
            }
            continue;
        }
        if primary.is_empty() {
            primary = name.to_string();
        }
    }
    if !harness.is_empty() {
        harness
    } else if !primary.is_empty() {
        primary
    } else {
        plugin
    }
}

fn extract_os(parts: &[&str]) -> String {
    if parts.len() < 2 {
        return String::new();
    }
    let mut os_part = parts[1];
    if let Some(rest) = os_part.strip_prefix('(') {
        let rest = rest.split(')').next().unwrap_or("");
        let rest = rest.split(' ').next().unwrap_or("");
        let os = rest.split('-').next().unwrap_or("");
        let os = os.split('_').next().unwrap_or("");
        return os.to_string();
    }
    if os_part.contains('-') || os_part.contains('_') {
        let cand = os_part.split('-').next().unwrap_or("");
        let cand = cand.split('_').next().unwrap_or("");
        if KNOWN_OS.contains(&cand.to_lowercase().as_str()) {
            return cand.to_string();
        }
    }
    let _ = &mut os_part;
    String::new()
}

/// Parse a Go-style duration string (e.g. "168h", "30m", "1h30m") into milliseconds.
/// ponytail: only simple ns/us/ms/s/m/h units; upgrade to full Go duration grammar if needed.
pub fn parse_go_duration_ms(input: &str) -> Result<i64, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("empty duration".to_string());
    }
    let mut total: f64 = 0.0;
    let mut num = String::new();
    let mut unit = String::new();
    let mut chars = s.chars().peekable();
    let mut parsed_any = false;

    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() || c == '.' {
            if !unit.is_empty() {
                total += apply_unit(&num, &unit)?;
                parsed_any = true;
                num.clear();
                unit.clear();
            }
            num.push(c);
            chars.next();
        } else {
            unit.push(c);
            chars.next();
        }
    }
    if !num.is_empty() || !unit.is_empty() {
        total += apply_unit(&num, &unit)?;
        parsed_any = true;
    }
    if !parsed_any {
        return Err(format!("invalid duration '{}'", input));
    }
    Ok(total.round() as i64)
}

fn apply_unit(num: &str, unit: &str) -> Result<f64, String> {
    let n: f64 = num
        .parse()
        .map_err(|_| format!("invalid duration number '{}'", num))?;
    let factor_ms = match unit {
        "ns" => 1e-6,
        "us" | "µs" | "μs" => 1e-3,
        "ms" => 1.0,
        "s" => 1_000.0,
        "m" => 60_000.0,
        "h" => 3_600_000.0,
        _ => return Err(format!("unknown duration unit '{}'", unit)),
    };
    Ok(n * factor_ms)
}
