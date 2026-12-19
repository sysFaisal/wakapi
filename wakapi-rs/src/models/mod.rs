use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, FromRow)]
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

#[derive(Debug, Clone, FromRow)]
pub struct Alias {
    pub id: i64,
    #[sqlx(rename = "type")]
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

#[derive(Debug, Clone, FromRow)]
pub struct ProjectLabel {
    pub id: i64,
    pub user_id: String,
    pub project_key: Option<String>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ApiKey {
    pub api_key: String,
    pub user_id: String,
    #[sqlx(rename = "read_only")]
    pub readonly: bool,
    pub label: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Heartbeat {
    pub id: i64,
    pub user_id: String,
    pub entity: String,
    #[sqlx(rename = "type")]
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
    #[sqlx(rename = "line_no")]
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
            Some(v) => parse_custom_time(&v).ok_or_else(|| "invalid heartbeat object".to_string())?,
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
        let language = clear(self.language);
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
            editor: if editor.is_empty() { None } else { Some(editor) },
            ai_model: if ai_model.is_empty() { None } else { Some(ai_model) },
            operating_system: if op_sys.is_empty() { None } else { Some(op_sys) },
            machine: if machine.is_empty() { None } else { Some(machine) },
            user_agent: if user_agent.is_empty() { None } else { Some(user_agent) },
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
        let cat_empty = self.category.as_deref().map(|s| s.is_empty()).unwrap_or(true);
        if cat_empty {
            let ty = self.r#type.as_deref();
            if matches!(ty, Some("domain") | Some("url")) {
                self.category = Some("browsing".to_string());
            } else if ty == Some("file")
                && self.language.as_deref().map(|s| !s.is_empty()).unwrap_or(false)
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

fn compute_hash(hb: &Heartbeat) -> String {
    let mut hasher = DefaultHasher::new();
    hb.user_id.hash(&mut hasher);
    hb.entity.hash(&mut hasher);
    hb.r#type.hash(&mut hasher);
    hb.category.hash(&mut hasher);
    hb.project.hash(&mut hasher);
    hb.branch.hash(&mut hasher);
    hb.language.hash(&mut hasher);
    hb.is_write.hash(&mut hasher);
    hb.time.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

#[derive(Debug, Clone, Serialize)]
pub struct SummaryItem {
    pub key: String,
    pub total: i64,
}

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
