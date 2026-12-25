//! Port of Go `services/imports` (WakaTime data import).
//!
//! Two importers mirror Go: the JSON data-dump importer (official WakaTime
//! default) and the legacy per-day heartbeats importer. Both are triggered from
//! the settings `import_wakatime` action and run in a background task.

use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;

use crate::models::{Heartbeat, User};
use crate::services::relay::{
    WAKATIME_API_URL, validate_wakatime_url, wakatime_auth_header, wakatime_url,
};
use crate::state::AppState;

pub const ORIGIN_WAKATIME: &str = "wakatime";
const WAKATIME_API_ALL_TIME_URL: &str = "/users/current/all_time_since_today";
const WAKATIME_API_HEARTBEATS_URL: &str = "/users/current/heartbeats";
const WAKATIME_API_USER_AGENTS_URL: &str = "/users/current/user_agents";
const WAKATIME_API_MACHINE_NAMES_URL: &str = "/users/current/machine_names";
const WAKATIME_API_DATA_DUMP_URL: &str = "/users/current/data_dumps";
const HEARTBEATS_MIN_DATE: &str = "2013-07-06";

// ---------------------------------------------------------------------------
// API models (Go `models/compat/wakatime/v1`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Default)]
struct HeartbeatEntry {
    id: Option<String>,
    #[serde(default)]
    branch: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    entity: String,
    #[serde(default)]
    is_write: bool,
    #[serde(default)]
    language: String,
    #[serde(default)]
    project: String,
    #[serde(default)]
    time: f64,
    #[serde(default, rename = "type")]
    r#type: String,
    #[serde(default)]
    machine_name_id: String,
    #[serde(default)]
    user_agent_id: String,
    #[serde(default)]
    lines: i64,
    #[serde(default, rename = "lineno")]
    line_no: i64,
    #[serde(default)]
    cursorpos: i64,
    #[serde(default)]
    line_deletions: i64,
    #[serde(default)]
    line_additions: i64,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    ai_line_changes: i64,
    #[serde(default)]
    ai_session: String,
    #[serde(default)]
    ai_input_tokens: i64,
    #[serde(default)]
    ai_output_tokens: i64,
    #[serde(default)]
    ai_cached_input_tokens: i64,
    #[serde(default)]
    ai_prompt_length: i64,
    #[serde(default)]
    human_line_changes: i64,
    #[serde(default)]
    ai_model: String,
}

#[derive(Debug, Deserialize, Default)]
struct HeartbeatsViewModel {
    #[serde(default)]
    data: Vec<HeartbeatEntry>,
}

#[derive(Debug, Deserialize, Default)]
struct UserAgentsViewModel {
    #[serde(default)]
    data: Vec<UserAgentEntry>,
    #[serde(default)]
    total_pages: i64,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct UserAgentEntry {
    #[serde(default)]
    id: String,
    #[serde(default)]
    editor: String,
    #[serde(default)]
    ai_model: String,
    #[serde(default)]
    os: String,
    #[serde(default)]
    value: String,
}

#[derive(Debug, Deserialize, Default)]
struct MachineViewModel {
    #[serde(default)]
    data: Vec<MachineEntry>,
    #[serde(default)]
    total_pages: i64,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct MachineEntry {
    #[serde(default)]
    id: String,
    #[serde(default)]
    value: String,
}

#[derive(Debug, Deserialize, Default)]
struct DataDumpViewModel {
    #[serde(default)]
    data: Vec<DataDumpData>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct DataDumpData {
    #[serde(default)]
    id: String,
    #[serde(default, rename = "type")]
    dump_type: String,
    #[serde(default)]
    download_url: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    percent_complete: f64,
}

#[derive(Debug, Deserialize, Default)]
struct DataDumpError {
    #[serde(default)]
    error: String,
}

#[derive(Debug, Deserialize, Default)]
struct JsonExportViewModel {
    #[serde(default)]
    days: Vec<JsonExportDay>,
}

#[derive(Debug, Deserialize, Default)]
struct JsonExportDay {
    #[serde(default)]
    heartbeats: Vec<HeartbeatEntry>,
}

#[derive(Debug, Deserialize, Default)]
struct AllTimeViewModel {
    #[serde(default)]
    data: AllTimeData,
}

#[derive(Debug, Deserialize, Default)]
struct AllTimeData {
    #[serde(default)]
    range: AllTimeRange,
}

#[derive(Debug, Deserialize, Default)]
struct AllTimeRange {
    #[serde(default)]
    start_date: String,
    #[serde(default)]
    end_date: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("wakatime authorization failed")]
    Auth,
    #[error("{0}")]
    Other(String),
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

/// Go `WakatimeImporter.Validate`: resolve/validate the configured WakaTime URL
/// and enforce `app.import_hosts_whitelist`.
pub async fn validate_import(state: &AppState, user: &User) -> Result<(), String> {
    let base = wakatime_url(user);
    validate_wakatime_url(&base, state).await?;
    let parsed = reqwest::Url::parse(&base).map_err(|e| e.to_string())?;
    let host = parsed.host_str().unwrap_or("");
    if !host_whitelisted(&state.config.app.import_hosts_whitelist, host) {
        return Err(format!("import from host '{}' is not allowed", host));
    }
    Ok(())
}

/// Go `WakatimeImporter.Import`: dump importer for wakatime.com unless legacy
/// was forced, heartbeat importer otherwise.
pub async fn run_import(
    state: &AppState,
    user: &User,
    use_legacy: bool,
) -> Result<i64, ImportError> {
    let auth = wakatime_auth_header(user).ok_or(ImportError::Auth)?;
    let base = wakatime_url(user);

    let latest = state
        .heartbeats
        .repo()
        .get_latest_by_origin_and_user(ORIGIN_WAKATIME, &user.id)
        .await
        .map_err(|e| ImportError::Other(e.to_string()))?;
    let min_from = latest
        .map(|h| h.time)
        .unwrap_or_else(|| beginning_of_wakatime_ms());
    let max_to = chrono::Utc::now().timestamp_millis();

    let is_official = base.contains("wakatime.com");
    if is_official && !use_legacy {
        import_dump(state, user, &auth, min_from, max_to).await
    } else {
        import_heartbeats(state, user, &auth, &base, min_from, max_to).await
    }
}

// ---------------------------------------------------------------------------
// Data dump importer
// ---------------------------------------------------------------------------

async fn import_dump(
    state: &AppState,
    user: &User,
    auth: &str,
    min_from: i64,
    max_to: i64,
) -> Result<i64, ImportError> {
    tracing::info!("running wakatime dump import for user {}", user.id);
    let url = format!("{}{}", WAKATIME_API_URL, WAKATIME_API_DATA_DUMP_URL);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| ImportError::Other(e.to_string()))?;

    let response = client
        .post(&url)
        .header(reqwest::header::AUTHORIZATION, auth)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::ACCEPT, "application/json")
        .body(r#"{"type":"heartbeats","email_when_finished":false}"#)
        .send()
        .await
        .map_err(|e| ImportError::Other(format!("failed to request data dump: {}", e)))?;
    let status = response.status();
    if status == reqwest::StatusCode::BAD_REQUEST {
        let body = response.text().await.unwrap_or_default();
        let parsed: DataDumpError = serde_json::from_str(&body).unwrap_or_default();
        if parsed.error != "Wait for your current export to finish before creating another." {
            return Err(ImportError::Other(format!(
                "data dump request failed: {}",
                parsed.error
            )));
        }
        tracing::info!("using existing non-expired wakatime data dump");
    } else if status == reqwest::StatusCode::UNAUTHORIZED
        || status == reqwest::StatusCode::FORBIDDEN
    {
        return Err(ImportError::Auth);
    } else if !status.is_success() {
        return Err(ImportError::Other(format!(
            "data dump request returned status {}",
            status.as_u16()
        )));
    }

    // Poll every ten seconds (Go DispatchEvery(10s)).
    let mut dump: Option<DataDumpData> = None;
    for _ in 0..120 {
        let response = client
            .get(&url)
            .header(reqwest::header::AUTHORIZATION, auth)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|e| ImportError::Other(format!("failed to check data dump: {}", e)))?;
        if response.status() == reqwest::StatusCode::UNAUTHORIZED
            || response.status() == reqwest::StatusCode::FORBIDDEN
        {
            return Err(ImportError::Auth);
        }
        if !response.status().is_success() {
            return Err(ImportError::Other(format!(
                "data dump check returned status {}",
                response.status().as_u16()
            )));
        }
        let view: DataDumpViewModel = response
            .json()
            .await
            .map_err(|e| ImportError::Other(format!("failed to decode data dumps: {}", e)))?;
        let found = view.data.into_iter().find(|d| d.dump_type == "heartbeats");
        match found {
            Some(d) if d.status == "Completed" => {
                dump = Some(d);
                break;
            }
            Some(d) => {
                tracing::info!(
                    "waiting for wakatime data dump: user {} dump {} ({}%)",
                    user.id,
                    d.id,
                    d.percent_complete
                );
            }
            None => return Err(ImportError::Other("no dumps available".to_string())),
        }
        tokio::time::sleep(Duration::from_secs(10)).await;
    }
    let dump =
        dump.ok_or_else(|| ImportError::Other("data dump did not become ready".to_string()))?;

    let download_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| ImportError::Other(e.to_string()))?;
    let response = download_client
        .get(&dump.download_url)
        .send()
        .await
        .map_err(|e| ImportError::Other(format!("failed to download data dump: {}", e)))?;
    if !response.status().is_success() {
        return Err(ImportError::Other(format!(
            "data dump download returned status {}",
            response.status().as_u16()
        )));
    }
    let data: JsonExportViewModel = response
        .json()
        .await
        .map_err(|e| ImportError::Other(format!("failed to decode data dump: {}", e)))?;

    // Official dump requires user agents / machine names.
    let user_agents = fetch_user_agents(WAKATIME_API_URL, auth)
        .await
        .map_err(|e| ImportError::Other(format!("failed to fetch user agents: {}", e)))?;
    let machines = fetch_machine_names(WAKATIME_API_URL, auth)
        .await
        .map_err(|e| ImportError::Other(format!("failed to fetch machine names: {}", e)))?;

    let mut heartbeats = Vec::new();
    for day in data.days {
        for entry in day.heartbeats {
            let hb = map_heartbeat(&entry, &user_agents, &machines, user);
            if hb.time < min_from || hb.time > max_to {
                continue;
            }
            heartbeats.push(hb);
        }
    }
    let imported = insert_heartbeats(state, user, heartbeats).await;
    tracing::info!(
        "downloaded heartbeats for user {} (imported {})",
        user.id,
        imported
    );
    Ok(imported)
}

// ---------------------------------------------------------------------------
// Legacy per-day heartbeats importer
// ---------------------------------------------------------------------------

async fn import_heartbeats(
    state: &AppState,
    user: &User,
    auth: &str,
    base: &str,
    min_from: i64,
    max_to: i64,
) -> Result<i64, ImportError> {
    tracing::info!("running wakatime import for user {}", user.id);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| ImportError::Other(e.to_string()))?;

    let (mut start_date, mut end_date) = fetch_range(&client, base, auth)
        .await
        .map_err(|e| ImportError::Other(format!("failed to fetch date range: {}", e)))?;
    if start_date < min_from {
        start_date = min_from;
    }
    if end_date > max_to {
        end_date = max_to;
    }

    let is_official = base.contains("wakatime.com");
    let user_agents = match fetch_user_agents(base, auth).await {
        Ok(v) => v,
        Err(e) if is_official => {
            return Err(ImportError::Other(format!(
                "failed to fetch user agents: {}",
                e
            )));
        }
        Err(_) => HashMap::new(),
    };
    let machines = match fetch_machine_names(base, auth).await {
        Ok(v) => v,
        Err(e) if is_official => {
            return Err(ImportError::Other(format!(
                "failed to fetch machine names: {}",
                e
            )));
        }
        Err(_) => HashMap::new(),
    };

    let days = generate_days(start_date, end_date);
    let mut total = 0i64;
    // Go uses a five-worker pond pool with a 550 ms throttle per request.
    for chunk in days.chunks(5) {
        let mut tasks = tokio::task::JoinSet::new();
        for day in chunk {
            let client = client.clone();
            let base = base.to_string();
            let auth = auth.to_string();
            let day = *day;
            let user_agents = user_agents.clone();
            let machines = machines.clone();
            let user = user.clone();
            tasks.spawn(async move {
                let date = chrono::DateTime::from_timestamp_millis(day)
                    .map(|d| d.format("%Y-%m-%d").to_string())
                    .unwrap_or_default();
                let entries = fetch_day(&client, &base, &auth, &date).await;
                tokio::time::sleep(Duration::from_millis(550)).await;
                entries
                    .into_iter()
                    .map(|e| map_heartbeat(&e, &user_agents, &machines, &user))
                    .filter(|hb| hb.time >= min_from && hb.time <= max_to)
                    .collect::<Vec<_>>()
            });
        }
        while let Some(joined) = tasks.join_next().await {
            let Ok(batch) = joined else { continue };
            total += insert_heartbeats(state, user, batch).await;
        }
    }
    tracing::info!(
        "downloaded heartbeats for user {} (imported {})",
        user.id,
        total
    );
    Ok(total)
}

fn generate_days(from_ms: i64, to_ms: i64) -> Vec<i64> {
    let Some(from) = chrono::DateTime::from_timestamp_millis(from_ms) else {
        return Vec::new();
    };
    let Some(to) = chrono::DateTime::from_timestamp_millis(to_ms) else {
        return Vec::new();
    };
    let start = from.date_naive().and_hms_opt(0, 0, 0).unwrap();
    let end = (to.date_naive() + chrono::Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .unwrap();
    let mut days = Vec::new();
    let mut d = start;
    while d < end {
        days.push(d.and_utc().timestamp_millis());
        d += chrono::Duration::days(1);
    }
    days
}

async fn fetch_range(
    client: &reqwest::Client,
    base: &str,
    auth: &str,
) -> Result<(i64, i64), String> {
    let url = format!(
        "{}{}",
        base.trim_end_matches('/'),
        WAKATIME_API_ALL_TIME_URL
    );
    let response = client
        .get(url)
        .header(reqwest::header::AUTHORIZATION, auth)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("status {}", response.status().as_u16()));
    }
    // WakaTime may return a "text" key with a non-string value; drop it.
    let text = response.text().await.map_err(|e| e.to_string())?;
    let mut value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if let Some(obj) = value.get_mut("data").and_then(|d| d.as_object_mut()) {
        obj.remove("text");
    }
    let view: AllTimeViewModel = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let parse = |s: &str| {
        chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .ok()
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|dt| dt.and_utc().timestamp_millis())
    };
    let start = parse(&view.data.range.start_date).ok_or("invalid start_date")?;
    let end = parse(&view.data.range.end_date).ok_or("invalid end_date")?;
    Ok((start, end))
}

async fn fetch_day(
    client: &reqwest::Client,
    base: &str,
    auth: &str,
    date: &str,
) -> Vec<HeartbeatEntry> {
    let url = format!(
        "{}{}?date={}",
        base.trim_end_matches('/'),
        WAKATIME_API_HEARTBEATS_URL,
        date
    );
    let Ok(response) = client
        .get(url)
        .header(reqwest::header::AUTHORIZATION, auth)
        .send()
        .await
    else {
        return Vec::new();
    };
    // 402 = outside the free-plan range -> empty data, like Go.
    if response.status().as_u16() == 402 || !response.status().is_success() {
        return Vec::new();
    }
    match response.json::<HeartbeatsViewModel>().await {
        Ok(v) => v.data,
        Err(_) => Vec::new(),
    }
}

async fn fetch_user_agents(
    base: &str,
    auth: &str,
) -> Result<HashMap<String, UserAgentEntry>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let mut result = HashMap::new();
    for page in 1..=10_000 {
        let url = format!(
            "{}{}?page={}",
            base.trim_end_matches('/'),
            WAKATIME_API_USER_AGENTS_URL,
            page
        );
        let response = client
            .get(url)
            .header(reqwest::header::AUTHORIZATION, auth)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("status {}", response.status().as_u16()));
        }
        let view: UserAgentsViewModel = response.json().await.map_err(|e| e.to_string())?;
        for agent in view.data {
            result.insert(agent.id.clone(), agent);
        }
        if page >= view.total_pages.max(1) {
            break;
        }
    }
    Ok(result)
}

async fn fetch_machine_names(
    base: &str,
    auth: &str,
) -> Result<HashMap<String, MachineEntry>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let mut result = HashMap::new();
    for page in 1..=10_000 {
        let url = format!(
            "{}{}?page={}",
            base.trim_end_matches('/'),
            WAKATIME_API_MACHINE_NAMES_URL,
            page
        );
        let response = client
            .get(url)
            .header(reqwest::header::AUTHORIZATION, auth)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("status {}", response.status().as_u16()));
        }
        let view: MachineViewModel = response.json().await.map_err(|e| e.to_string())?;
        for machine in view.data {
            result.insert(machine.id.clone(), machine);
        }
        if page >= view.total_pages.max(1) {
            break;
        }
    }
    Ok(result)
}

fn map_heartbeat(
    entry: &HeartbeatEntry,
    user_agents: &HashMap<String, UserAgentEntry>,
    machines: &HashMap<String, MachineEntry>,
    user: &User,
) -> Heartbeat {
    let parsed_ua = crate::utils::parse_user_agent(&entry.user_agent_id);
    let (editor, os, ua_ai_model, ua_value) = match user_agents.get(&entry.user_agent_id) {
        Some(ua) => (
            ua.editor.clone(),
            ua.os.clone(),
            ua.ai_model.clone(),
            ua.value.clone(),
        ),
        None => {
            let editor = if parsed_ua.editor.is_empty() {
                "unknown".to_string()
            } else {
                parsed_ua.editor
            };
            let os = if parsed_ua.os.is_empty() {
                "unknown".to_string()
            } else {
                parsed_ua.os
            };
            (editor, os, parsed_ua.ai_model, String::new())
        }
    };
    let machine = machines
        .get(&entry.machine_name_id)
        .map(|m| m.value.clone())
        .unwrap_or_else(|| entry.machine_name_id.clone());
    let ai_model = if entry.ai_model.is_empty() {
        ua_ai_model
    } else {
        entry.ai_model.clone()
    };
    let created_at = chrono::DateTime::parse_from_rfc3339(&entry.created_at)
        .map(|d| d.timestamp_millis())
        .unwrap_or_else(|_| chrono::Utc::now().timestamp_millis());
    let opt = |v: &str| {
        if v.is_empty() {
            None
        } else {
            Some(v.to_string())
        }
    };
    let mut hb = Heartbeat {
        id: 0,
        user_id: user.id.clone(),
        entity: entry.entity.clone(),
        r#type: opt(&entry.r#type),
        category: opt(&entry.category),
        project: opt(&entry.project),
        branch: opt(&entry.branch),
        language: opt(&entry.language),
        is_write: Some(entry.is_write),
        editor: opt(&editor),
        ai_model: opt(&ai_model),
        operating_system: opt(&os),
        machine: opt(&machine),
        user_agent: opt(&ua_value),
        time: (entry.time * 1000.0).round() as i64,
        hash: None,
        origin: Some(ORIGIN_WAKATIME.to_string()),
        origin_id: entry.id.clone(),
        created_at,
        lines: Some(entry.lines),
        lineno: Some(entry.line_no),
        cursorpos: Some(entry.cursorpos),
        line_deletions: Some(entry.line_deletions),
        line_additions: Some(entry.line_additions),
        project_root_count: None,
        ai_line_changes: Some(entry.ai_line_changes),
        ai_session: opt(&entry.ai_session),
        ai_input_tokens: Some(entry.ai_input_tokens),
        ai_output_tokens: Some(entry.ai_output_tokens),
        ai_cached_input_tokens: Some(entry.ai_cached_input_tokens),
        ai_prompt_length: Some(entry.ai_prompt_length),
        human_line_changes: Some(entry.human_line_changes),
    };
    hb.refresh_hash();
    hb
}

async fn insert_heartbeats(state: &AppState, user: &User, heartbeats: Vec<Heartbeat>) -> i64 {
    if heartbeats.is_empty() {
        return 0;
    }
    let batch_size = state.config.app.import_batch_size.max(1) as usize;
    let mut imported = 0;
    for chunk in heartbeats.chunks(batch_size) {
        match state.heartbeats.insert_batch(chunk).await {
            Ok(()) => imported += chunk.len() as i64,
            Err(e) => tracing::warn!(
                "failed to insert imported heartbeat, already existing? {}",
                e
            ),
        }
    }
    if !user.has_data {
        if let Err(e) = state.users.set_has_data(&user.id).await {
            tracing::error!("failed to set 'has_data' flag for user {}: {}", user.id, e);
        }
    }
    if let Err(e) = state.summaries.repo().delete_by_user(&user.id).await {
        tracing::error!("failed to clear summaries for {}: {}", user.id, e);
    }
    if let Err(e) = state.aggregation.aggregate_user_full(user).await {
        tracing::error!("failed to regenerate summaries for user {}: {}", user.id, e);
    }
    imported
}

fn beginning_of_wakatime_ms() -> i64 {
    chrono::NaiveDate::parse_from_str(HEARTBEATS_MIN_DATE, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|dt| dt.and_utc().timestamp_millis())
        .unwrap_or(0)
}

/// Go `appConfig.IsImportHostWhitelisted`: simple `*` glob match, empty list
/// allows every host.
fn host_whitelisted(patterns: &[String], host: &str) -> bool {
    if patterns.is_empty() {
        return true;
    }
    patterns.iter().any(|p| glob_match(p, host))
}

fn glob_match(pattern: &str, value: &str) -> bool {
    fn matches(p: &[char], v: &[char]) -> bool {
        match (p.first(), v.first()) {
            (None, None) => true,
            (Some('*'), _) => matches(&p[1..], v) || (!v.is_empty() && matches(p, &v[1..])),
            (Some(pc), Some(vc)) if pc == vc => matches(&p[1..], &v[1..]),
            _ => false,
        }
    }
    matches(
        &pattern.chars().collect::<Vec<_>>(),
        &value.chars().collect::<Vec<_>>(),
    )
}
