pub mod compat_wakatime;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::FromRow;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Diagnostics {
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub architecture: Option<String>,
    #[serde(default)]
    pub plugin: Option<String>,
    #[serde(default)]
    pub cli_version: Option<String>,
    #[serde(default)]
    pub logs: Option<String>,
    #[serde(default)]
    pub stacktrace: Option<String>,
}

pub const SUMMARY_PROJECT: u8 = 0;
pub const SUMMARY_LANGUAGE: u8 = 1;
pub const SUMMARY_EDITOR: u8 = 2;
pub const SUMMARY_OS: u8 = 3;
pub const SUMMARY_MACHINE: u8 = 4;
pub const SUMMARY_LABEL: u8 = 5;
pub const SUMMARY_BRANCH: u8 = 6;
pub const SUMMARY_ENTITY: u8 = 7;
pub const SUMMARY_CATEGORY: u8 = 8;
pub const SUMMARY_AI_MODEL: u8 = 9;
pub const UNKNOWN_SUMMARY_KEY: &str = "unknown";
pub const DEFAULT_PROJECT_LABEL: &str = "default";

/// Go `time.Time{}` as Unix milliseconds (year 1).
pub const ZERO_TIME_MS: i64 = -62_135_596_800_000;

#[derive(Debug, Clone, Default)]
pub struct User {
    pub id: String,
    pub api_key: Option<String>,
    pub email: Option<String>,
    pub password: Option<String>,
    pub location: Option<String>,
    pub start_of_week: Option<i64>,
    pub created_at: Option<i64>,
    pub last_logged_in_at: Option<i64>,
    pub share_data_max_days: Option<i64>,
    pub share_editors: Option<bool>,
    pub share_languages: Option<bool>,
    pub share_projects: Option<bool>,
    pub share_oss: Option<bool>,
    pub share_machines: Option<bool>,
    pub share_labels: Option<bool>,
    pub share_activity_chart: Option<bool>,
    pub is_admin: Option<bool>,
    pub has_data: bool,
    pub wakatime_api_key: Option<String>,
    pub wakatime_api_url: Option<String>,
    pub wakatime_access_token: Option<String>,
    pub wakatime_refresh_token: Option<String>,
    pub reset_token: Option<String>,
    pub unsubscribe_token: Option<String>,
    pub reports_weekly: Option<bool>,
    pub public_leaderboard: Option<bool>,
    pub subscribed_until: Option<i64>,
    pub subscription_renewal: Option<i64>,
    pub stripe_customer_id: Option<String>,
    pub invited_by: Option<String>,
    pub exclude_unknown_projects: Option<bool>,
    pub heartbeats_timeout_sec: Option<i64>,
    pub readme_stats_base_url: Option<String>,
    pub auth_type: Option<String>,
    pub sub: Option<String>,
    pub webauthn_id: Option<String>,
}

impl User {
    pub fn heartbeats_timeout_ms(&self) -> i64 {
        match self.heartbeats_timeout_sec {
            Some(v) if v > 0 => v * 1000,
            _ => 600_000,
        }
    }

    pub fn heartbeats_timeout_ns(&self) -> i64 {
        self.heartbeats_timeout_ms() * 1_000_000
    }

    pub fn location_name(&self) -> &str {
        self.location.as_deref().unwrap_or("")
    }

    pub fn start_of_week_day(&self) -> i64 {
        match self.start_of_week {
            Some(v) if (0..=6).contains(&v) => v,
            _ => 1,
        }
    }

    pub fn exclude_unknown_projects(&self) -> bool {
        self.exclude_unknown_projects.unwrap_or(false)
    }
}

// Manual FromRow: bool/Option<bool> columns decode differently per dialect
// (Postgres native BOOL vs SQLite/MySQL INTEGER 0/1).
impl<'r> sqlx::FromRow<'r, sqlx::any::AnyRow> for User {
    fn from_row(row: &'r sqlx::any::AnyRow) -> Result<Self, sqlx::Error> {
        use sqlx::Row;
        Ok(Self {
            id: row.try_get("id")?,
            api_key: row.try_get("api_key")?,
            email: row.try_get("email")?,
            password: row.try_get("password")?,
            location: row.try_get("location")?,
            start_of_week: row.try_get("start_of_week")?,
            created_at: crate::db::row_opt_ts_ms(row, "created_at")?,
            last_logged_in_at: crate::db::row_opt_ts_ms(row, "last_logged_in_at")?,
            share_data_max_days: row.try_get("share_data_max_days")?,
            share_editors: crate::db::row_opt_bool(row, "share_editors")?,
            share_languages: crate::db::row_opt_bool(row, "share_languages")?,
            share_projects: crate::db::row_opt_bool(row, "share_projects")?,
            share_oss: crate::db::row_opt_bool(row, "share_oss")?,
            share_machines: crate::db::row_opt_bool(row, "share_machines")?,
            share_labels: crate::db::row_opt_bool(row, "share_labels")?,
            share_activity_chart: crate::db::row_opt_bool(row, "share_activity_chart")?,
            is_admin: crate::db::row_opt_bool(row, "is_admin")?,
            has_data: crate::db::row_bool(row, "has_data")?,
            wakatime_api_key: row.try_get("wakatime_api_key")?,
            wakatime_api_url: row.try_get("wakatime_api_url")?,
            wakatime_access_token: row.try_get("wakatime_access_token")?,
            wakatime_refresh_token: row.try_get("wakatime_refresh_token")?,
            reset_token: row.try_get("reset_token")?,
            unsubscribe_token: row.try_get("unsubscribe_token")?,
            reports_weekly: crate::db::row_opt_bool(row, "reports_weekly")?,
            public_leaderboard: crate::db::row_opt_bool(row, "public_leaderboard")?,
            subscribed_until: crate::db::row_opt_ts_ms(row, "subscribed_until")?,
            subscription_renewal: crate::db::row_opt_ts_ms(row, "subscription_renewal")?,
            stripe_customer_id: row.try_get("stripe_customer_id")?,
            invited_by: row.try_get("invited_by")?,
            exclude_unknown_projects: crate::db::row_opt_bool(row, "exclude_unknown_projects")?,
            heartbeats_timeout_sec: row.try_get("heartbeats_timeout_sec")?,
            readme_stats_base_url: row.try_get("readme_stats_base_url")?,
            auth_type: row.try_get("auth_type")?,
            sub: row.try_get("sub")?,
            webauthn_id: row.try_get("webauthn_id")?,
        })
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct Alias {
    pub id: i64,
    pub r#type: i64,
    pub user_id: String,
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct LanguageMapping {
    pub id: i64,
    pub user_id: String,
    pub extension: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct KeyStringValue {
    pub key: String,
    pub value: Option<String>,
}

/// Mirrors Go models.LeaderboardItem (table leaderboard_items).
#[derive(Debug, Clone, FromRow)]
pub struct LeaderboardItem {
    pub id: i64,
    pub user_id: String,
    pub interval: String,
    pub by: Option<i64>,
    pub total: i64,
    pub key: Option<String>,
    pub created_at: i64,
}

/// Ranked leaderboard row (Go windows rank() per key partition).
#[derive(Debug, Clone, FromRow)]
pub struct LeaderboardItemRanked {
    pub id: i64,
    pub user_id: String,
    pub interval: String,
    pub by: Option<i64>,
    pub total: i64,
    pub key: Option<String>,
    pub created_at: i64,
    pub rank: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct ProjectLabel {
    pub id: i64,
    pub user_id: String,
    pub project_key: Option<String>,
    pub label: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ApiKey {
    pub api_key: String,
    pub user_id: String,
    pub readonly: bool,
    pub label: Option<String>,
}

impl<'r> sqlx::FromRow<'r, sqlx::any::AnyRow> for ApiKey {
    fn from_row(row: &'r sqlx::any::AnyRow) -> Result<Self, sqlx::Error> {
        use sqlx::Row;
        Ok(Self {
            api_key: row.try_get("api_key")?,
            user_id: row.try_get("user_id")?,
            readonly: crate::db::row_bool(row, "read_only")?,
            label: row.try_get("label")?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Heartbeat {
    pub id: i64,
    pub user_id: String,
    pub entity: String,
    pub r#type: Option<String>,
    pub category: Option<String>,
    pub project: Option<String>,
    pub branch: Option<String>,
    pub language: Option<String>,
    pub is_write: Option<bool>,
    pub editor: Option<String>,
    pub ai_model: Option<String>,
    pub operating_system: Option<String>,
    pub machine: Option<String>,
    pub user_agent: Option<String>,
    pub time: i64,
    pub hash: Option<String>,
    pub origin: Option<String>,
    pub origin_id: Option<String>,
    pub created_at: i64,
    pub lines: Option<i64>,
    pub lineno: Option<i64>,
    pub cursorpos: Option<i64>,
    pub line_deletions: Option<i64>,
    pub line_additions: Option<i64>,
    pub project_root_count: Option<i64>,
    pub ai_line_changes: Option<i64>,
    pub ai_session: Option<String>,
    pub ai_input_tokens: Option<i64>,
    pub ai_output_tokens: Option<i64>,
    pub ai_cached_input_tokens: Option<i64>,
    pub ai_prompt_length: Option<i64>,
    pub human_line_changes: Option<i64>,
}

impl<'r> sqlx::FromRow<'r, sqlx::any::AnyRow> for Heartbeat {
    fn from_row(row: &'r sqlx::any::AnyRow) -> Result<Self, sqlx::Error> {
        use sqlx::Row;
        Ok(Self {
            id: row.try_get("id")?,
            user_id: row.try_get("user_id")?,
            entity: row.try_get("entity")?,
            r#type: row.try_get("type")?,
            category: row.try_get("category")?,
            project: row.try_get("project")?,
            branch: row.try_get("branch")?,
            language: row.try_get("language")?,
            is_write: crate::db::row_opt_bool(row, "is_write")?,
            editor: row.try_get("editor")?,
            ai_model: row.try_get("ai_model")?,
            operating_system: row.try_get("operating_system")?,
            machine: row.try_get("machine")?,
            user_agent: row.try_get("user_agent")?,
            time: row.try_get("time")?,
            hash: row.try_get("hash")?,
            origin: row.try_get("origin")?,
            origin_id: row.try_get("origin_id")?,
            created_at: crate::db::row_opt_ts_ms(row, "created_at")?.unwrap_or(0),
            lines: row.try_get("lines")?,
            lineno: row.try_get("line_no")?,
            cursorpos: row.try_get("cursorpos")?,
            line_deletions: row.try_get("line_deletions")?,
            line_additions: row.try_get("line_additions")?,
            project_root_count: row.try_get("project_root_count")?,
            ai_line_changes: row.try_get("ai_line_changes")?,
            ai_session: row.try_get("ai_session")?,
            ai_input_tokens: row.try_get("ai_input_tokens")?,
            ai_output_tokens: row.try_get("ai_output_tokens")?,
            ai_cached_input_tokens: row.try_get("ai_cached_input_tokens")?,
            ai_prompt_length: row.try_get("ai_prompt_length")?,
            human_line_changes: row.try_get("human_line_changes")?,
        })
    }
}

/// Heartbeat as sent by WakaTime clients (all fields optional for per-item validation).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct HeartbeatInput {
    pub entity: Option<String>,
    #[serde(rename = "type")]
    pub r#type: Option<String>,
    pub category: Option<String>,
    pub project: Option<String>,
    pub branch: Option<String>,
    pub language: Option<String>,
    pub is_write: Option<bool>,
    pub editor: Option<String>,
    pub ai_model: Option<String>,
    pub operating_system: Option<String>,
    pub machine: Option<String>,
    pub user_agent: Option<String>,
    pub time: Option<serde_json::Value>,
    pub lines: Option<i64>,
    pub lineno: Option<i64>,
    pub cursorpos: Option<i64>,
    pub line_deletions: Option<i64>,
    pub line_additions: Option<i64>,
    pub project_root_count: Option<i64>,
    pub ai_line_changes: Option<i64>,
    pub ai_session: Option<String>,
    pub ai_input_tokens: Option<i64>,
    pub ai_output_tokens: Option<i64>,
    pub ai_cached_input_tokens: Option<i64>,
    pub ai_prompt_length: Option<i64>,
    pub human_line_changes: Option<i64>,
}

impl HeartbeatInput {
    /// Validate and convert to a persisted heartbeat.
    /// Returns Err(message) for invalid/outdated items (per-item result in API).
    /// Mirrors Go routes/api/heartbeat.go: OS/editor/AI model are taken from the
    /// User-Agent header (or item user_agent) rather than the payload fields.
    pub fn into_heartbeat(
        self,
        user_id: &str,
        user_agent_header: &str,
        machine_header: &str,
        max_age_ms: i64,
        now_ms: i64,
    ) -> Result<Heartbeat, String> {
        let entity = self.entity.unwrap_or_default();
        let time = match self.time {
            Some(v) => {
                parse_custom_time(&v).ok_or_else(|| "invalid heartbeat object".to_string())?
            }
            None => return Err("invalid heartbeat object".to_string()),
        };

        // Go Timely(): now.Sub(t) <= maxAge && t.Sub(now) < 1h
        let age = now_ms - time;
        if age > max_age_ms || -age >= 3_600_000 {
            return Err(format!(
                "outdated heartbeat object (older than server's heartbeat_max_age setting of {} hours)",
                max_age_ms / 3_600_000
            ));
        }

        let clear = |v: Option<String>| -> Option<String> {
            v.map(|s| {
                if s.starts_with("<<LAST_") && s.ends_with(">>") {
                    String::new()
                } else {
                    s
                }
            })
        };

        let project = clear(self.project);
        let branch = clear(self.branch);
        let mut language = clear(self.language);
        let lang_missing = language
            .as_deref()
            .map(|s| s.trim().is_empty() || s.eq_ignore_ascii_case(UNKNOWN_SUMMARY_KEY))
            .unwrap_or(true);
        if lang_missing {
            if let Some(inferred) = crate::utils::infer_language_from_entity(&entity) {
                language = Some(inferred.to_string());
            }
        }
        let user_agent = match self.user_agent.as_deref() {
            Some(ua) if !ua.is_empty() => ua.to_string(),
            _ => user_agent_header.to_string(),
        };

        let parsed_header = crate::utils::parse_user_agent(user_agent_header);
        let mut op_sys = parsed_header.os;
        let mut editor = parsed_header.editor;
        let mut ai_model = parsed_header.ai_model;
        if let Some(ua) = self.user_agent.as_deref().filter(|s| !s.is_empty()) {
            let local = crate::utils::parse_user_agent(ua);
            if !local.os.is_empty() {
                op_sys = local.os;
            }
            if !local.editor.is_empty() {
                editor = local.editor;
            }
            if !local.ai_model.is_empty() {
                ai_model = local.ai_model;
            }
        }
        if let Some(m) = self.ai_model.as_deref().filter(|s| !s.is_empty()) {
            ai_model = m.to_string();
        }
        let machine = self
            .machine
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| machine_header.to_string());

        let mut hb = Heartbeat {
            id: 0,
            user_id: user_id.to_string(),
            entity,
            r#type: self.r#type,
            category: self.category,
            project,
            branch,
            language,
            is_write: self.is_write,
            editor: if editor.is_empty() {
                None
            } else {
                Some(editor)
            },
            ai_model: if ai_model.is_empty() {
                None
            } else {
                Some(ai_model)
            },
            operating_system: if op_sys.is_empty() {
                None
            } else {
                Some(op_sys)
            },
            machine: if machine.is_empty() {
                None
            } else {
                Some(machine)
            },
            user_agent: if user_agent.is_empty() {
                None
            } else {
                Some(user_agent)
            },
            time,
            hash: None,
            origin: None,
            origin_id: None,
            created_at: now_ms,
            lines: self.lines,
            lineno: self.lineno,
            cursorpos: self.cursorpos,
            line_deletions: self.line_deletions,
            line_additions: self.line_additions,
            project_root_count: self.project_root_count,
            ai_line_changes: self.ai_line_changes,
            ai_session: self.ai_session,
            ai_input_tokens: self.ai_input_tokens,
            ai_output_tokens: self.ai_output_tokens,
            ai_cached_input_tokens: self.ai_cached_input_tokens,
            ai_prompt_length: self.ai_prompt_length,
            human_line_changes: self.human_line_changes,
        };
        hb.hash = Some(compute_hash(&hb));
        Ok(hb)
    }
}

impl Heartbeat {
    /// Recompute `hash` after constructing a heartbeat outside `HeartbeatInput`
    /// (e.g. the WakaTime importer).
    pub fn refresh_hash(&mut self) {
        self.hash = Some(compute_hash(self));
    }

    /// Mirrors Go `Heartbeat.Sanitize` (canonical names + default category).
    pub fn sanitize(&mut self, canonical_language_names: &HashMap<String, String>) {
        let canon = |v: &Option<String>, map: &HashMap<String, String>| -> Option<String> {
            match v {
                Some(s) if !s.is_empty() => Some(crate::utils::canonical_language(s, map)),
                Some(s) => Some(s.clone()),
                None => None,
            }
        };
        let empty = HashMap::new();
        self.operating_system = canon(&self.operating_system, &empty);
        self.editor = canon(&self.editor, &empty);
        self.language = canon(&self.language, canonical_language_names);
        self.ai_model = canon(&self.ai_model, &empty);
        let cat_empty = self
            .category
            .as_deref()
            .map(|s| s.is_empty())
            .unwrap_or(true);
        if cat_empty {
            let ty = self.r#type.as_deref();
            if matches!(ty, Some("domain") | Some("url")) {
                self.category = Some("browsing".to_string());
            } else if ty == Some("file")
                && self
                    .language
                    .as_deref()
                    .map(|s| !s.is_empty())
                    .unwrap_or(false)
            {
                self.category = Some("coding".to_string());
            }
        }
    }
}

fn parse_custom_time(v: &serde_json::Value) -> Option<i64> {
    match v {
        serde_json::Value::Number(n) => {
            let secs = n.as_f64()?;
            if !secs.is_finite() {
                return None;
            }
            Some((secs * 1000.0).round() as i64)
        }
        serde_json::Value::String(s) => chrono::DateTime::parse_from_rfc3339(s.trim())
            .ok()
            .map(|dt| dt.timestamp_millis()),
        _ => None,
    }
}

fn hash_field(hasher: &mut Sha256, val: &str) {
    hasher.update((val.len() as u64).to_be_bytes());
    hasher.update(val.as_bytes());
}

fn hash_opt_str(hasher: &mut Sha256, val: &Option<String>) {
    match val {
        Some(s) => {
            hasher.update([1u8]);
            hash_field(hasher, s);
        }
        None => hasher.update([0u8]),
    }
}

/// Stable cross-build SHA-256 hash (64 hex chars, fits `CHAR(64)` across SQLite/PG/MySQL).
fn compute_hash(hb: &Heartbeat) -> String {
    let mut hasher = Sha256::new();
    hash_field(&mut hasher, &hb.user_id);
    hash_field(&mut hasher, &hb.entity);
    hash_opt_str(&mut hasher, &hb.r#type);
    hash_opt_str(&mut hasher, &hb.category);
    hash_opt_str(&mut hasher, &hb.project);
    hash_opt_str(&mut hasher, &hb.branch);
    hash_opt_str(&mut hasher, &hb.language);
    hasher.update([match hb.is_write {
        None => 0u8,
        Some(false) => 1u8,
        Some(true) => 2u8,
    }]);
    hasher.update(hb.time.to_be_bytes());
    hex::encode(hasher.finalize())
}

/// Mirrors Go `models.Duration` (sqlite: time in epoch ms, durations in ns).
#[derive(Debug, Clone, FromRow, Default)]
pub struct Duration {
    pub id: i64,
    pub user_id: String,
    pub time_ms: i64,
    pub duration_ns: i64,
    pub project: String,
    pub language: String,
    pub editor: String,
    pub operating_system: String,
    pub machine: String,
    pub category: String,
    pub ai_model: String,
    pub branch: String,
    pub entity: String,
    pub extension: String,
    pub num_heartbeats: i64,
    pub group_hash: String,
    pub timeout_ns: i64,
    #[sqlx(default)]
    pub exclude_entity: bool,
}

impl Duration {
    pub fn time_end_ms(&self) -> i64 {
        self.time_ms + self.duration_ns / 1_000_000
    }

    pub fn with_entity_ignored(mut self) -> Self {
        self.exclude_entity = true;
        self
    }

    pub fn with_timeout(mut self, timeout_ns: i64) -> Self {
        self.timeout_ns = timeout_ns;
        self
    }

    pub fn new_from_heartbeat(h: &Heartbeat, timeout_ns: i64) -> Self {
        let filename = match h.entity.rfind(['/', '\\']) {
            Some(i) => &h.entity[i + 1..],
            None => h.entity.as_str(),
        };
        let parts: Vec<&str> = filename.split('.').collect();
        let extension = if parts.len() > 1 {
            let start = (parts.len() as isize - 2).max(1) as usize;
            parts[start..].join(".")
        } else {
            String::new()
        };
        Duration {
            id: 0,
            user_id: h.user_id.clone(),
            time_ms: h.time,
            duration_ns: 0,
            project: h.project.clone().unwrap_or_default(),
            language: h.language.clone().unwrap_or_default(),
            editor: h.editor.clone().unwrap_or_default(),
            operating_system: h.operating_system.clone().unwrap_or_default(),
            machine: h.machine.clone().unwrap_or_default(),
            category: h.category.clone().unwrap_or_default(),
            ai_model: h.ai_model.clone().unwrap_or_default(),
            branch: h.branch.clone().unwrap_or_default(),
            entity: h.entity.clone(),
            extension,
            num_heartbeats: 1,
            group_hash: String::new(),
            timeout_ns,
            exclude_entity: false,
        }
    }

    /// Stable cross-build SHA-256 prefix (16 hex chars, fits MySQL `VARCHAR(17)`).
    pub fn hashed(mut self) -> Self {
        self.rehash();
        self
    }

    pub fn rehash(&mut self) {
        let mut hasher = Sha256::new();
        hash_field(&mut hasher, &self.user_id);
        hash_field(&mut hasher, &self.project);
        hash_field(&mut hasher, &self.language);
        hash_field(&mut hasher, &self.editor);
        hash_field(&mut hasher, &self.operating_system);
        hash_field(&mut hasher, &self.machine);
        hash_field(&mut hasher, &self.category);
        hash_field(&mut hasher, &self.ai_model);
        hash_field(&mut hasher, &self.branch);
        hash_field(&mut hasher, &self.extension);
        if !self.exclude_entity {
            hasher.update([1u8]);
            hash_field(&mut hasher, &self.entity);
        } else {
            hasher.update([0u8]);
        }
        let digest = hasher.finalize();
        self.group_hash = hex::encode(&digest[..8]);
    }

    pub fn augmented(&mut self, mappings: &HashMap<String, String>) {
        let mut max_prec: i64 = -1;
        let haystack = format!(".{}", self.extension);
        for (ext, target) in mappings {
            let suffix = format!(".{}", ext);
            if haystack.ends_with(&suffix) {
                let prec = ext.matches('.').count() as i64;
                if prec > max_prec {
                    self.language = target.clone();
                    max_prec = prec;
                }
            }
        }
        if max_prec < 0
            && (self.language.trim().is_empty()
                || self.language.eq_ignore_ascii_case(UNKNOWN_SUMMARY_KEY))
        {
            let inferred = crate::utils::infer_language_from_entity(&self.entity).or_else(|| {
                (!self.extension.is_empty())
                    .then(|| format!("file.{}", self.extension))
                    .and_then(|s| crate::utils::infer_language_from_entity(&s))
            });
            if let Some(lang) = inferred {
                self.language = lang.to_string();
            }
        }
    }

    pub fn get_key(&self, t: u8) -> String {
        let key = match t {
            SUMMARY_PROJECT => self.project.as_str(),
            SUMMARY_EDITOR => self.editor.as_str(),
            SUMMARY_LANGUAGE => self.language.as_str(),
            SUMMARY_OS => self.operating_system.as_str(),
            SUMMARY_MACHINE => self.machine.as_str(),
            SUMMARY_BRANCH => self.branch.as_str(),
            SUMMARY_ENTITY => self.entity.as_str(),
            SUMMARY_CATEGORY => self.category.as_str(),
            SUMMARY_AI_MODEL => self.ai_model.as_str(),
            _ => "",
        };
        if key.is_empty() {
            UNKNOWN_SUMMARY_KEY.to_string()
        } else {
            key.to_string()
        }
    }
}

pub fn persisted_summary_types() -> Vec<u8> {
    vec![
        SUMMARY_PROJECT,
        SUMMARY_LANGUAGE,
        SUMMARY_EDITOR,
        SUMMARY_OS,
        SUMMARY_MACHINE,
        SUMMARY_CATEGORY,
    ]
}

pub fn all_summary_types() -> Vec<u8> {
    vec![
        SUMMARY_PROJECT,
        SUMMARY_LANGUAGE,
        SUMMARY_EDITOR,
        SUMMARY_OS,
        SUMMARY_MACHINE,
        SUMMARY_LABEL,
        SUMMARY_BRANCH,
        SUMMARY_ENTITY,
        SUMMARY_CATEGORY,
    ]
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SummaryItem {
    pub key: String,
    pub total: i64,
}

/// Internal summary (timestamps epoch ms; item totals seconds).
#[derive(Debug, Clone, Default)]
pub struct SummaryData {
    pub id: i64,
    pub user_id: String,
    pub from_ms: i64,
    pub to_ms: i64,
    pub num_heartbeats: i64,
    pub projects: Vec<SummaryItem>,
    pub languages: Vec<SummaryItem>,
    pub editors: Vec<SummaryItem>,
    pub operating_systems: Vec<SummaryItem>,
    pub machines: Vec<SummaryItem>,
    pub labels: Vec<SummaryItem>,
    pub branches: Vec<SummaryItem>,
    pub entities: Vec<SummaryItem>,
    pub categories: Vec<SummaryItem>,
}

impl SummaryData {
    pub fn new_empty(user_id: &str) -> Self {
        Self {
            user_id: user_id.to_string(),
            ..Default::default()
        }
    }

    pub fn get_by_type(&self, t: u8) -> &Vec<SummaryItem> {
        match t {
            SUMMARY_PROJECT => &self.projects,
            SUMMARY_LANGUAGE => &self.languages,
            SUMMARY_EDITOR => &self.editors,
            SUMMARY_OS => &self.operating_systems,
            SUMMARY_MACHINE => &self.machines,
            SUMMARY_LABEL => &self.labels,
            SUMMARY_BRANCH => &self.branches,
            SUMMARY_ENTITY => &self.entities,
            SUMMARY_CATEGORY => &self.categories,
            _ => &self.categories,
        }
    }

    pub fn get_by_type_mut(&mut self, t: u8) -> Option<&mut Vec<SummaryItem>> {
        match t {
            SUMMARY_PROJECT => Some(&mut self.projects),
            SUMMARY_LANGUAGE => Some(&mut self.languages),
            SUMMARY_EDITOR => Some(&mut self.editors),
            SUMMARY_OS => Some(&mut self.operating_systems),
            SUMMARY_MACHINE => Some(&mut self.machines),
            SUMMARY_LABEL => Some(&mut self.labels),
            SUMMARY_BRANCH => Some(&mut self.branches),
            SUMMARY_ENTITY => Some(&mut self.entities),
            SUMMARY_CATEGORY => Some(&mut self.categories),
            _ => None,
        }
    }

    pub fn total_time_by(&self, t: u8) -> i64 {
        self.get_by_type(t).iter().map(|i| i.total).sum()
    }

    /// Mirrors Go Summary.TotalTimeByKey.
    pub fn total_time_by_key(&self, t: u8, key: &str) -> i64 {
        self.get_by_type(t)
            .iter()
            .filter(|i| i.key == key)
            .map(|i| i.total)
            .sum()
    }

    pub fn find_first_present_type(&self) -> Option<u8> {
        all_summary_types()
            .into_iter()
            .find(|&t| self.total_time_by(t) != 0)
    }

    pub fn total_time(&self) -> i64 {
        match self.find_first_present_type() {
            Some(t) => self.total_time_by(t),
            None => 0,
        }
    }

    pub fn sort_items(&mut self) {
        fn sort(v: &mut [SummaryItem]) {
            v.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.key.cmp(&b.key)));
        }
        sort(&mut self.projects);
        sort(&mut self.languages);
        sort(&mut self.editors);
        sort(&mut self.operating_systems);
        sort(&mut self.machines);
        sort(&mut self.labels);
        sort(&mut self.branches);
        sort(&mut self.entities);
        sort(&mut self.categories);
    }
}

/// JSON response shape (RFC3339 timestamps formatted by the route).
#[derive(Debug, Serialize)]
pub struct Summary {
    pub user_id: String,
    pub from: String,
    pub to: String,
    pub projects: Vec<SummaryItem>,
    pub languages: Vec<SummaryItem>,
    pub editors: Vec<SummaryItem>,
    pub operating_systems: Vec<SummaryItem>,
    pub machines: Vec<SummaryItem>,
    pub labels: Vec<SummaryItem>,
    pub branches: Option<Vec<SummaryItem>>,
    pub entities: Option<Vec<SummaryItem>>,
    pub categories: Vec<SummaryItem>,
}

#[derive(Default, Clone, Debug)]
pub struct Filters {
    pub project: Vec<String>,
    pub os: Vec<String>,
    pub language: Vec<String>,
    pub editor: Vec<String>,
    pub machine: Vec<String>,
    pub label: Vec<String>,
    pub branch: Vec<String>,
    pub category: Vec<String>,
    pub ai_model: Vec<String>,
}

impl Filters {
    pub fn exists(list: &[String]) -> bool {
        !list.is_empty() && list[0] != ""
    }

    pub fn project_exists(&self) -> bool {
        Self::exists(&self.project)
    }

    pub fn branch_exists(&self) -> bool {
        Self::exists(&self.branch)
    }

    pub fn is_empty(&self) -> bool {
        !(Self::exists(&self.project)
            || Self::exists(&self.os)
            || Self::exists(&self.language)
            || Self::exists(&self.editor)
            || Self::exists(&self.machine)
            || Self::exists(&self.label)
            || Self::exists(&self.branch)
            || Self::exists(&self.category)
            || Self::exists(&self.ai_model))
    }

    /// Go Filters.IsProjectDetails (SelectFilteredOnly is always false for API summary).
    pub fn is_project_details(&self) -> bool {
        self.project_exists()
    }

    pub fn count_distinct_types(&self) -> usize {
        [
            &self.project,
            &self.os,
            &self.language,
            &self.editor,
            &self.machine,
            &self.label,
            &self.branch,
            &self.category,
            &self.ai_model,
        ]
        .into_iter()
        .filter(|l| Self::exists(l))
        .count()
    }

    pub fn matches(list: &[String], value: &str) -> bool {
        list.is_empty()
            || list
                .iter()
                .any(|s| s == value || (s == "-" && value.is_empty()))
    }

    /// Go Filters.MatchDuration (branch/entity/label are not checked there).
    pub fn match_duration(&self, d: &Duration) -> bool {
        Self::matches(&self.project, &d.project)
            && Self::matches(&self.os, &d.operating_system)
            && Self::matches(&self.language, &d.language)
            && Self::matches(&self.editor, &d.editor)
            && Self::matches(&self.machine, &d.machine)
            && Self::matches(&self.category, &d.category)
            && Self::matches(&self.ai_model, &d.ai_model)
    }
}
