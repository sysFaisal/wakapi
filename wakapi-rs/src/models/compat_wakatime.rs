//! WakaTime v1 compat view models (mirrors Go `models/compat/wakatime/v1`).

use chrono::{DateTime, Datelike, SecondsFormat, Timelike, Utc};
use serde::Serialize;

use crate::models::{SummaryData, SummaryItem, User};
use crate::routes::api::badge::fmt_wakatime_duration_secs;
use crate::routes::api::summary::{fmt_time_ms, local_zone_abbrev, user_tz};
use crate::utils::UserTz;

pub const DEFAULT_WAKA_USER_DISPLAY_NAME: &str = "Anonymous User";

// ---------------------------------------------------------------------------
// User
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct UserView {
    pub id: String,
    pub display_name: String,
    pub full_name: String,
    pub email: String,
    pub is_email_public: bool,
    pub is_email_confirmed: bool,
    pub timezone: String,
    pub last_heartbeat_at: String,
    pub last_project: String,
    pub last_plugin_name: String,
    pub username: String,
    pub website: String,
    pub created_at: String,
    pub modified_at: String,
    pub photo: String,
}

fn zero_time_str() -> String {
    // Go time.Time{} marshals to "0001-01-01T00:00:00Z".
    "0001-01-01T00:00:00Z".to_string()
}

/// Mirrors Go `User.AvatarURL`: replaces {username}/{email}/{username_hash}/
/// {email_hash} placeholders (md5 hex).
pub fn avatar_url(template: &str, user: &User) -> String {
    let email = user.email.as_deref().unwrap_or("");
    let mut out = template.replace("{username}", &user.id);
    out = out.replace("{email}", email);
    if out.contains("{username_hash}") {
        out = out.replace("{username_hash}", &md5_hex(user.id.as_bytes()));
    }
    if out.contains("{email_hash}") {
        out = out.replace("{email_hash}", &md5_hex(email.as_bytes()));
    }
    out
}

/// MD5 hex digest, implemented inline (only used for avatar URL hashes).
/// ponytail: no new dependency; upgrade to `md-5` crate if more hashing appears.
fn md5_hex(input: &[u8]) -> String {
    // Standard MD5 implementation (RFC 1321).
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut data = input.to_vec();
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_len.to_le_bytes());

    for chunk in data.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let tmp = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(tmp.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = String::with_capacity(32);
    for v in [a0, b0, c0, d0] {
        for byte in v.to_le_bytes() {
            out.push_str(&format!("{:02x}", byte));
        }
    }
    out
}

impl UserView {
    pub fn new_from_user(
        user: &User,
        avatar_template: &str,
        public_url: &str,
        base_path: &str,
    ) -> Self {
        Self::new_from_user_tz(user, avatar_template, public_url, base_path, false)
    }

    /// Like `new_from_user`, but a leader's own entry in the leaders view:
    /// Go reads `entry.User.Location` without ever calling `User.TZ()`, so an
    /// empty Location falls back to `time.Now().Zone()` abbreviation ("UTC"
    /// under TZ=UTC parity env) instead of the mutated "Local" string.
    pub fn new_from_user_leaders(
        user: &User,
        avatar_template: &str,
        public_url: &str,
        base_path: &str,
    ) -> Self {
        Self::new_from_user_tz(user, avatar_template, public_url, base_path, true)
    }

    fn new_from_user_tz(
        user: &User,
        avatar_template: &str,
        public_url: &str,
        base_path: &str,
        leaders: bool,
    ) -> Self {
        let tz = if user.location_name().is_empty() {
            if leaders {
                // Go NewFromUser with untouched Location: Zone() abbreviation.
                local_zone_abbrev()
            } else {
                // Go users endpoint: CheckEffectiveUser touched User.TZ(),
                // which mutates Location="" -> "Local" before NewFromUser.
                "Local".to_string()
            }
        } else {
            user.location_name().to_string()
        };
        let created = ms_time_str(user.created_at.unwrap_or(0), &user_tz(user));
        let mut view = Self::new_user(user, true, avatar_template, public_url, base_path);
        view.timezone = tz;
        view.created_at = created.clone();
        view.modified_at = created;
        view
    }

    pub fn new_public_from_user(
        user: &User,
        avatar_template: &str,
        public_url: &str,
        base_path: &str,
    ) -> Self {
        Self::new_user(user, false, avatar_template, public_url, base_path)
    }

    fn new_user(
        user: &User,
        is_self: bool,
        avatar_template: &str,
        public_url: &str,
        base_path: &str,
    ) -> Self {
        let mut avatar = avatar_url(avatar_template, user);
        if !avatar.starts_with("http") {
            // Go: fmt.Sprintf("%s%s/%s", GetPublicUrl(), BasePath, avatarURL).
            // Go trims one trailing "/" from BasePath at load ("/" -> ""), so
            // the default yields "public_url/api/avatar/...".
            let bp = base_path.trim_end_matches('/');
            avatar = format!("{}{}/{}", public_url.trim_end_matches('/'), bp, avatar);
        }
        let email = user.email.clone().unwrap_or_default();
        if !is_self && !email.is_empty() && avatar.contains(&email) {
            avatar = String::new();
        }
        Self {
            id: user.id.clone(),
            display_name: user.id.clone(),
            full_name: String::new(),
            email: if is_self { email } else { String::new() },
            is_email_public: false,
            is_email_confirmed: false,
            timezone: String::new(),
            last_heartbeat_at: zero_time_str(),
            last_project: String::new(),
            last_plugin_name: String::new(),
            username: user.id.clone(),
            website: String::new(),
            created_at: zero_time_str(),
            modified_at: zero_time_str(),
            photo: avatar,
        }
    }

    pub fn with_latest_heartbeat(mut self, hb: &crate::models::Heartbeat) -> Self {
        let tz = user_tz_from_last_hb(hb);
        self.last_heartbeat_at = fmt_time_ms(hb.time, &tz);
        self.last_project = hb.project.clone().unwrap_or_default();
        self.last_plugin_name = hb.editor.clone().unwrap_or_default();
        self
    }

    pub fn clone_view(&self) -> Self {
        self.clone()
    }

    pub fn empty_public() -> Self {
        Self {
            id: String::new(),
            display_name: String::new(),
            full_name: String::new(),
            email: String::new(),
            is_email_public: false,
            is_email_confirmed: false,
            timezone: String::new(),
            last_heartbeat_at: zero_time_str(),
            last_project: String::new(),
            last_plugin_name: String::new(),
            username: String::new(),
            website: String::new(),
            created_at: zero_time_str(),
            modified_at: zero_time_str(),
            photo: String::new(),
        }
    }
}

/// Format epoch ms as Go CustomTime from DB (Local zone, RFC3339Nano).
pub fn fmt_time_local(ms: i64) -> String {
    fmt_time_ms(ms, &UserTz::Local)
}

fn user_tz_from_last_hb(_hb: &crate::models::Heartbeat) -> crate::utils::UserTz {
    // Go CustomTime from DB (epoch ms): time.UnixMilli yields Local zone.
    UserTz::Local
}

fn ms_time_str(ms: i64, _tz: &crate::utils::UserTz) -> String {
    // Go CustomTime from DB (epoch ms): time.UnixMilli yields Local zone.
    match DateTime::<Utc>::from_timestamp_millis(ms) {
        Some(dt) => {
            crate::utils::fmt_rfc3339_nano_go(dt.with_timezone(&chrono::Local).fixed_offset())
        }
        None => zero_time_str(),
    }
}

// ---------------------------------------------------------------------------
// Summaries
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct SummariesEntry {
    pub digital: String,
    pub hours: i64,
    pub minutes: i64,
    pub name: String,
    pub percent: f64,
    pub seconds: i64,
    pub text: String,
    pub total_seconds: f64,
}

#[derive(Debug, Serialize)]
pub struct SummariesGrandTotal {
    pub digital: String,
    pub hours: i64,
    pub minutes: i64,
    pub text: String,
    pub total_seconds: f64,
}

#[derive(Debug, Serialize)]
pub struct SummariesRange {
    pub date: String,
    pub end: String,
    pub start: String,
    pub text: String,
    pub timezone: String,
}

/// Presence of a nullable slice field as Go marshals it.
/// `Omit` = field dropped (Go omitempty on nil/empty), `Null` = JSON null,
/// `List` = JSON array. Matches Go's pointer-vs-value MarshalJSON quirk:
/// summaries (pointers) omit, statusbar (value struct) emits null.
#[derive(Debug, Clone)]
pub enum FieldPresence<T> {
    Omit,
    Null,
    List(T),
}

impl<T: Serialize> Serialize for FieldPresence<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            FieldPresence::Omit | FieldPresence::Null => serializer.serialize_none(),
            FieldPresence::List(v) => v.serialize(serializer),
        }
    }
}

/// Wrapper whose outer `Option::None` omits the field entirely.
pub type OptField<T> = Option<FieldPresence<T>>;

#[derive(Debug, Serialize)]
pub struct SummariesData {
    pub categories: Vec<SummariesEntry>,
    pub dependencies: Vec<SummariesEntry>,
    pub editors: Vec<SummariesEntry>,
    pub languages: Vec<SummariesEntry>,
    pub machines: Vec<SummariesEntry>,
    pub operating_systems: Vec<SummariesEntry>,
    pub projects: Vec<SummariesEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branches: OptField<Vec<SummariesEntry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entities: OptField<Vec<SummariesEntry>>,
    pub grand_total: SummariesGrandTotal,
    pub range: SummariesRange,
}

pub fn convert_entry(item: &SummaryItem, entity_total_secs: i64) -> SummariesEntry {
    let total_secs = item.total.max(0);
    let hrs = total_secs / 3600;
    let mins = (total_secs - hrs * 3600) / 60;
    let secs = total_secs - hrs * 3600 - mins * 60;
    let mut percentage = if entity_total_secs != 0 {
        (total_secs as f64 / entity_total_secs as f64 * 1e4).round() / 100.0
    } else {
        0.0
    };
    if percentage.is_nan() || percentage.is_infinite() {
        percentage = 0.0;
    }
    SummariesEntry {
        digital: format!("{}:{}:{}", hrs, mins, secs),
        hours: hrs,
        minutes: mins,
        name: item.key.clone(),
        percent: percentage,
        seconds: secs,
        text: fmt_wakatime_duration_secs(total_secs),
        total_seconds: total_secs as f64,
    }
}

pub fn entries_from(items: &[SummaryItem], entity_total_secs: i64) -> Vec<SummariesEntry> {
    items
        .iter()
        .map(|i| convert_entry(i, entity_total_secs))
        .collect()
}

fn grand_total_from(data: &SummaryData) -> SummariesGrandTotal {
    let total = data.total_time();
    let hrs = total / 3600;
    let mins = (total - hrs * 3600) / 60;
    SummariesGrandTotal {
        digital: format!("{}:{}", hrs, mins),
        hours: hrs,
        minutes: mins,
        text: fmt_wakatime_duration_secs(total),
        total_seconds: total as f64,
    }
}

/// `range_tz` is the timezone of `s.FromTime/ToTime` (Go: summary already
/// InTZ'd; summaries handler overrides from/to in the requested zone).
/// `with_details` mirrors Go's non-nil Branches/Entities (project-details);
/// `null_when_absent` reproduces the statusbar value-struct marshaling
/// (nil slices serialize as null instead of being omitted).
pub fn summaries_data_from(
    s: &SummaryData,
    range_tz: &UserTz,
    with_details: bool,
    null_when_absent: bool,
) -> SummariesData {
    let branch_field = |items: &[SummaryItem], ty: u8| -> OptField<Vec<SummariesEntry>> {
        if with_details {
            Some(FieldPresence::List(entries_from(
                items,
                s.total_time_by(ty),
            )))
        } else if null_when_absent {
            Some(FieldPresence::Null)
        } else {
            None
        }
    };
    let branches = branch_field(&s.branches, crate::models::SUMMARY_BRANCH);
    let entities = branch_field(&s.entities, crate::models::SUMMARY_ENTITY);
    SummariesData {
        categories: entries_from(
            &s.categories,
            s.total_time_by(crate::models::SUMMARY_CATEGORY),
        ),
        dependencies: Vec::new(),
        editors: entries_from(&s.editors, s.total_time_by(crate::models::SUMMARY_EDITOR)),
        languages: entries_from(
            &s.languages,
            s.total_time_by(crate::models::SUMMARY_LANGUAGE),
        ),
        machines: entries_from(&s.machines, s.total_time_by(crate::models::SUMMARY_MACHINE)),
        operating_systems: entries_from(
            &s.operating_systems,
            s.total_time_by(crate::models::SUMMARY_OS),
        ),
        projects: entries_from(&s.projects, s.total_time_by(crate::models::SUMMARY_PROJECT)),
        branches,
        entities,
        grand_total: grand_total_from(s),
        range: SummariesRange {
            // Go: date = time.Now().Format(time.RFC3339) — wall clock, drift-tolerated in parity.
            date: chrono::Local::now().to_rfc3339_opts(SecondsFormat::Secs, true),
            end: fmt_time_ms(s.to_ms, range_tz),
            start: fmt_time_ms(s.from_ms, range_tz),
            text: String::new(),
            // Go newDataFrom: zone, _ := time.Now().Zone() (server-local abbrev).
            timezone: local_zone_abbrev(),
        },
    }
}

#[derive(Debug, Serialize)]
pub struct SummariesCumulativeTotal {
    pub decimal: String,
    pub digital: String,
    pub seconds: f64,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct SummariesDailyAverage {
    pub days_including_holidays: i64,
    pub days_minus_holidays: i64,
    pub holidays: i64,
    pub seconds: i64,
    pub seconds_including_other_language: i64,
    pub text: String,
    pub text_including_other_language: String,
}

#[derive(Debug, Serialize)]
pub struct SummariesView {
    pub data: Vec<SummariesData>,
    pub end: String,
    pub start: String,
    pub cumulative_total: SummariesCumulativeTotal,
    pub daily_average: SummariesDailyAverage,
}

pub fn new_summaries_from(
    summaries: &[SummaryData],
    range_tz: &UserTz,
    with_details: bool,
) -> SummariesView {
    let mut data = Vec::with_capacity(summaries.len());
    let mut min_date = i64::MAX;
    let mut max_date = i64::MIN;
    for s in summaries {
        data.push(summaries_data_from(s, range_tz, with_details, false));
        min_date = min_date.min(s.from_ms);
        max_date = max_date.max(s.to_ms);
    }
    if summaries.is_empty() {
        min_date = 0;
        max_date = 0;
    }

    let mut total_time: i64 = 0;
    let mut total_known: i64 = 0;
    for s in summaries {
        let t = s.total_time();
        total_time += t;
        total_known += t - s.total_time_by_key(
            crate::models::SUMMARY_LANGUAGE,
            crate::models::UNKNOWN_SUMMARY_KEY,
        );
    }

    let total_hrs = total_time as f64 / 3600.0;
    let total_mins = (total_time - (total_hrs as i64) * 3600) as f64 / 60.0;
    let total_days =
        crate::routes::api::summary::split_range_by_days_ms(min_date, max_date, range_tz)
            .len()
            .max(1) as i64;
    let avg = total_time / total_days;
    let avg_known = total_known / total_days;

    SummariesView {
        data,
        end: fmt_time_ms(max_date, range_tz),
        start: fmt_time_ms(min_date, range_tz),
        cumulative_total: SummariesCumulativeTotal {
            decimal: format!("{:.2}", total_hrs),
            digital: format!("{}:{}", total_hrs as i64, total_mins as i64),
            seconds: total_time as f64,
            text: fmt_wakatime_duration_secs(total_time),
        },
        daily_average: SummariesDailyAverage {
            days_including_holidays: total_days,
            days_minus_holidays: total_days,
            holidays: 0,
            seconds: avg_known,
            seconds_including_other_language: avg,
            text: fmt_wakatime_duration_secs(avg_known),
            text_including_other_language: fmt_wakatime_duration_secs(avg),
        },
    }
}

// ---------------------------------------------------------------------------
// Stats
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct StatsData {
    pub username: String,
    pub user_id: String,
    pub start: String,
    pub end: String,
    pub status: String,
    pub timezone: String,
    pub total_seconds: f64,
    pub daily_average: f64,
    pub days_including_holidays: i64,
    pub range: String,
    pub human_readable_range: String,
    pub human_readable_total: String,
    pub human_readable_daily_average: String,
    pub is_coding_activity_visible: bool,
    pub is_other_usage_visible: bool,
    pub editors: Vec<SummariesEntry>,
    pub languages: Vec<SummariesEntry>,
    pub machines: Vec<SummariesEntry>,
    pub projects: Vec<SummariesEntry>,
    pub operating_systems: Vec<SummariesEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branches: Option<Vec<SummariesEntry>>,
    pub categories: Vec<SummariesEntry>,
}

/// Go stats Start/End use `Format(time.RFC3339)` (second precision).
fn fmt_rfc3339_ms(ms: i64, tz: &UserTz) -> String {
    match DateTime::<Utc>::from_timestamp_millis(ms) {
        Some(dt) => tz.to_local(dt).to_rfc3339_opts(SecondsFormat::Secs, true),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

pub fn new_stats_from(summary: &SummaryData, user: &User) -> StatsData {
    let total = summary.total_time();
    let num_days = ((summary.to_ms - summary.from_ms) / 3_600_000 / 24) as i64;
    let tz = user_tz(user);
    let iana = crate::routes::api::summary::resolve_iana_zone_name(&tz);
    let mut daily_average = 0.0f64;
    let mut human_daily = String::new();
    if num_days > 0 {
        daily_average = total as f64 / num_days as f64;
        human_daily = fmt_wakatime_duration_secs(total / num_days);
    }
    if daily_average.is_infinite() || daily_average.is_nan() {
        daily_average = 0.0;
    }

    StatsData {
        username: summary.user_id.clone(),
        user_id: summary.user_id.clone(),
        start: fmt_rfc3339_ms(summary.from_ms, &tz),
        end: fmt_rfc3339_ms(summary.to_ms, &tz),
        status: "ok".to_string(),
        timezone: iana,
        total_seconds: total as f64,
        daily_average,
        days_including_holidays: num_days,
        range: String::new(),
        human_readable_range: String::new(),
        human_readable_total: fmt_wakatime_duration_secs(total),
        human_readable_daily_average: human_daily,
        is_coding_activity_visible: false,
        is_other_usage_visible: false,
        editors: entries_from(
            &summary.editors,
            summary.total_time_by(crate::models::SUMMARY_EDITOR),
        ),
        languages: entries_from(
            &summary.languages,
            summary.total_time_by(crate::models::SUMMARY_LANGUAGE),
        ),
        machines: entries_from(
            &summary.machines,
            summary.total_time_by(crate::models::SUMMARY_MACHINE),
        ),
        projects: entries_from(
            &summary.projects,
            summary.total_time_by(crate::models::SUMMARY_PROJECT),
        ),
        operating_systems: entries_from(
            &summary.operating_systems,
            summary.total_time_by(crate::models::SUMMARY_OS),
        ),
        branches: if summary.branches.is_empty() {
            None
        } else {
            Some(entries_from(
                &summary.branches,
                summary.total_time_by(crate::models::SUMMARY_BRANCH),
            ))
        },
        categories: entries_from(
            &summary.categories,
            summary.total_time_by(crate::models::SUMMARY_CATEGORY),
        ),
    }
}

// ---------------------------------------------------------------------------
// All time
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct AllTimeRange {
    pub end: String,
    pub end_date: String,
    pub start: String,
    pub start_date: String,
    pub timezone: String,
}

#[derive(Debug, Serialize)]
pub struct AllTimeData {
    pub total_seconds: f32,
    pub text: String,
    pub is_up_to_date: bool,
    pub range: AllTimeRange,
}

fn format_date_ms(ms: i64, tz: &crate::utils::UserTz) -> String {
    match DateTime::<Utc>::from_timestamp_millis(ms) {
        Some(dt) => tz.to_local(dt).format("%Y-%m-%d").to_string(),
        None => "0001-01-01".to_string(),
    }
}

fn zone_abbrev_ms(ms: i64, tz: &crate::utils::UserTz) -> String {
    // Go: summary.FromTime.T().Zone() name (abbreviation in that zone).
    match DateTime::<Utc>::from_timestamp_millis(ms) {
        Some(dt) => match tz {
            UserTz::Named(named) => dt.with_timezone(named).format("%Z").to_string(),
            UserTz::Local => local_zone_abbrev(),
        },
        None => "UTC".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Projects (Fase 3.4)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct ProjectEntry {
    pub id: String,
    pub name: String,
    pub last_heartbeat_at: String,
    pub human_readable_last_heartbeat_at: String,
    pub urlencoded_name: String,
    pub created_at: String,
}

/// Mirrors Go `url.QueryEscape` (form encoding: space -> '+', unreserved kept).
pub fn url_query_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Go date-format conversion for the default formats
/// ("Mon, 02 Jan 2006 15:04" / "Mon, 02 Jan 2006"). ponytail: only the Go
/// default layouts are translated; custom layouts fall back to the default.
pub fn format_go_datetime_human(ms: i64, tz: &UserTz, datetime_layout: bool) -> String {
    match DateTime::<Utc>::from_timestamp_millis(ms) {
        Some(dt) => {
            let local = tz.to_local(dt);
            if datetime_layout {
                format!(
                    "{}, {:02} {} {} {:02}:{:02}",
                    weekday_abbrev(local.weekday()),
                    local.day(),
                    month_abbrev(local.month()),
                    local.year(),
                    local.hour(),
                    local.minute()
                )
            } else {
                format!(
                    "{}, {:02} {} {}",
                    weekday_abbrev(local.weekday()),
                    local.day(),
                    month_abbrev(local.month()),
                    local.year()
                )
            }
        }
        None => String::new(),
    }
}

fn weekday_abbrev(wd: chrono::Weekday) -> &'static str {
    match wd {
        chrono::Weekday::Mon => "Mon",
        chrono::Weekday::Tue => "Tue",
        chrono::Weekday::Wed => "Wed",
        chrono::Weekday::Thu => "Thu",
        chrono::Weekday::Fri => "Fri",
        chrono::Weekday::Sat => "Sat",
        chrono::Weekday::Sun => "Sun",
    }
}

fn month_abbrev(m: u32) -> &'static str {
    match m {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}

// ---------------------------------------------------------------------------
// Heartbeats GET (Fase 3.4)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct HeartbeatEntryView {
    pub id: String,
    pub branch: String,
    pub category: String,
    pub entity: String,
    pub is_write: bool,
    pub language: String,
    pub project: String,
    pub time: f64,
    pub r#type: String,
    pub user_id: String,
    pub machine_name_id: String,
    pub user_agent_id: String,
    pub lines: i64,
    pub lineno: i64,
    pub cursorpos: i64,
    pub line_deletions: i64,
    pub line_additions: i64,
    pub created_at: String,
    pub ai_line_changes: i64,
    pub ai_session: String,
    pub ai_input_tokens: i64,
    pub ai_output_tokens: i64,
    pub ai_cached_input_tokens: i64,
    pub ai_prompt_length: i64,
    pub human_line_changes: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ai_model: String,
}

pub fn heartbeat_entry_from(hb: &crate::models::Heartbeat) -> HeartbeatEntryView {
    HeartbeatEntryView {
        id: hb.id.to_string(),
        branch: hb.branch.clone().unwrap_or_default(),
        category: hb.category.clone().unwrap_or_default(),
        entity: hb.entity.clone(),
        is_write: hb.is_write.unwrap_or(false),
        language: hb.language.clone().unwrap_or_default(),
        project: hb.project.clone().unwrap_or_default(),
        time: (hb.time / 1000) as f64,
        r#type: hb.r#type.clone().unwrap_or_default(),
        user_id: hb.user_id.clone(),
        machine_name_id: hb.machine.clone().unwrap_or_default(),
        user_agent_id: hb.user_agent.clone().unwrap_or_default(),
        lines: hb.lines.unwrap_or(0),
        lineno: hb.lineno.unwrap_or(0),
        cursorpos: hb.cursorpos.unwrap_or(0),
        line_deletions: hb.line_deletions.unwrap_or(0),
        line_additions: hb.line_additions.unwrap_or(0),
        created_at: fmt_time_ms(hb.created_at, &UserTz::Local),
        ai_line_changes: hb.ai_line_changes.unwrap_or(0),
        ai_session: hb.ai_session.clone().unwrap_or_default(),
        ai_input_tokens: hb.ai_input_tokens.unwrap_or(0),
        ai_output_tokens: hb.ai_output_tokens.unwrap_or(0),
        ai_cached_input_tokens: hb.ai_cached_input_tokens.unwrap_or(0),
        ai_prompt_length: hb.ai_prompt_length.unwrap_or(0),
        human_line_changes: hb.human_line_changes.unwrap_or(0),
        ai_model: hb.ai_model.clone().unwrap_or_default(),
    }
}

// ---------------------------------------------------------------------------
// User agents (Fase 3.4)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct UserAgentEntryView {
    pub id: String,
    pub editor: String,
    pub ai_model: String,
    pub os: String,
    pub value: String,
    pub version: String,
    pub is_browser_extension: bool,
    pub is_desktop_app: bool,
    pub first_seen: String,
    pub last_seen: String,
}

/// Mirrors Go `utils.UUIDFromSeed`: FNV-1a 64 hash of the seed feeds Go's
/// math/rand source; 16 bytes are read and version/variant bits forced.
/// ponytail: reimplements Go's lagged-Fibonacci `rand` algorithm (rngSource,
/// tool's math/rand pre-1.20 `rngSource`) so ids match Go exactly for the
/// same user-agent string. Go `rand.Read` emits Int63 little-endian 7-byte
/// groups (pos starts 0 -> fresh Int63, emits byte(val) then shifts).
pub fn uuid_from_seed(seed: &str) -> String {
    let mut hash: u64 = 0xcbf29ce4_84222325;
    for &b in seed.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let mut rng = GoRandSource::new(hash as i64);
    let mut bytes = [0u8; 16];
    let mut val: i64 = 0;
    let mut pos: i8 = 0;
    for n in 0..16 {
        if pos == 0 {
            val = rng.int63();
            pos = 7;
        }
        bytes[n] = val as u8;
        val >>= 8;
        pos -= 1;
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{}-{}-{}-{}-{}",
        hex(&bytes[0..4]),
        hex(&bytes[4..6]),
        hex(&bytes[6..8]),
        hex(&bytes[8..10]),
        hex(&bytes[10..16])
    )
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

/// Port of Go math/rand rngSource (seeded additive lagged Fibonacci),
/// verified against the Go stdlib source.
struct GoRandSource {
    vec: [i64; 607],
    tap: usize,
    feed: usize,
}

const RNG_LEN: usize = 607;
const RNG_TAP: usize = 273;
const INT32_MAX: i64 = (1 << 31) - 1;

impl GoRandSource {
    fn new(seed: i64) -> Self {
        let mut src = Self {
            vec: [0; RNG_LEN],
            tap: 0,
            feed: RNG_LEN - RNG_TAP,
        };
        // Seed (Go rngSource.Seed): seed mod int32max, 0 -> 89482311,
        // x := int32(seed); for i := -20..rngLen { x = seedrand(x); ... }
        let mut seed = seed % INT32_MAX;
        if seed < 0 {
            seed += INT32_MAX;
        }
        if seed == 0 {
            seed = 89482311;
        }
        let mut x: i64 = seed;
        for i in -20i64..RNG_LEN as i64 {
            x = seedrand(x);
            if i >= 0 {
                let mut u: i64 = x << 40;
                x = seedrand(x);
                u ^= x << 20;
                x = seedrand(x);
                u ^= x;
                u ^= GO_RNG_COOKED[i as usize];
                src.vec[i as usize] = u;
            }
        }
        src
    }

    fn uint64(&mut self) -> u64 {
        self.tap = if self.tap == 0 {
            RNG_LEN - 1
        } else {
            self.tap - 1
        };
        self.feed = if self.feed == 0 {
            RNG_LEN - 1
        } else {
            self.feed - 1
        };
        let x = self.vec[self.feed].wrapping_add(self.vec[self.tap]);
        self.vec[self.feed] = x;
        x as u64
    }

    fn int63(&mut self) -> i64 {
        (self.uint64() & i64::MAX as u64) as i64
    }
}

/// Go seedrand: x[n+1] = 48271 * x[n] mod (2^31 - 1), Schrage decomposition.
fn seedrand(mut x: i64) -> i64 {
    const A: i64 = 48271;
    const Q: i64 = 44488;
    const R: i64 = 3399;
    let hi = x / Q;
    let lo = x % Q;
    x = A * lo - R * hi;
    if x < 0 {
        x += INT32_MAX;
    }
    x
}

const GO_RNG_COOKED: [i64; 607] = [
    -4181792142133755926,
    -4576982950128230565,
    1395769623340756751,
    5333664234075297259,
    -6347679516498800754,
    9033628115061424579,
    7143218595135194537,
    4812947590706362721,
    7937252194349799378,
    5307299880338848416,
    8209348851763925077,
    -7107630437535961764,
    4593015457530856296,
    8140875735541888011,
    -5903942795589686782,
    -603556388664454774,
    -7496297993371156308,
    113108499721038619,
    4569519971459345583,
    -4160538177779461077,
    -6835753265595711384,
    -6507240692498089696,
    6559392774825876886,
    7650093201692370310,
    7684323884043752161,
    -8965504200858744418,
    -2629915517445760644,
    271327514973697897,
    -6433985589514657524,
    1065192797246149621,
    3344507881999356393,
    -4763574095074709175,
    7465081662728599889,
    1014950805555097187,
    -4773931307508785033,
    -5742262670416273165,
    2418672789110888383,
    5796562887576294778,
    4484266064449540171,
    3738982361971787048,
    -4699774852342421385,
    10530508058128498,
    -589538253572429690,
    -6598062107225984180,
    8660405965245884302,
    10162832508971942,
    -2682657355892958417,
    7031802312784620857,
    6240911277345944669,
    831864355460801054,
    -1218937899312622917,
    2116287251661052151,
    2202309800992166967,
    9161020366945053561,
    4069299552407763864,
    4936383537992622449,
    457351505131524928,
    -8881176990926596454,
    -6375600354038175299,
    -7155351920868399290,
    4368649989588021065,
    887231587095185257,
    -3659780529968199312,
    -2407146836602825512,
    5616972787034086048,
    -751562733459939242,
    1686575021641186857,
    -5177887698780513806,
    -4979215821652996885,
    -1375154703071198421,
    5632136521049761902,
    -8390088894796940536,
    -193645528485698615,
    -5979788902190688516,
    -4907000935050298721,
    -285522056888777828,
    -2776431630044341707,
    1679342092332374735,
    6050638460742422078,
    -2229851317345194226,
    -1582494184340482199,
    5881353426285907985,
    812786550756860885,
    4541845584483343330,
    -6497901820577766722,
    4980675660146853729,
    -4012602956251539747,
    -329088717864244987,
    -2896929232104691526,
    1495812843684243920,
    -2153620458055647789,
    7370257291860230865,
    -2466442761497833547,
    4706794511633873654,
    -1398851569026877145,
    8549875090542453214,
    -9189721207376179652,
    -7894453601103453165,
    7297902601803624459,
    1011190183918857495,
    -6985347000036920864,
    5147159997473910359,
    -8326859945294252826,
    2659470849286379941,
    6097729358393448602,
    -7491646050550022124,
    -5117116194870963097,
    -896216826133240300,
    -745860416168701406,
    5803876044675762232,
    -787954255994554146,
    -3234519180203704564,
    -4507534739750823898,
    -1657200065590290694,
    505808562678895611,
    -4153273856159712438,
    -8381261370078904295,
    572156825025677802,
    1791881013492340891,
    3393267094866038768,
    -5444650186382539299,
    2352769483186201278,
    -7930912453007408350,
    -325464993179687389,
    -3441562999710612272,
    -6489413242825283295,
    5092019688680754699,
    -227247482082248967,
    4234737173186232084,
    5027558287275472836,
    4635198586344772304,
    -536033143587636457,
    5907508150730407386,
    -8438615781380831356,
    972392927514829904,
    -3801314342046600696,
    -4064951393885491917,
    -174840358296132583,
    2407211146698877100,
    -1640089820333676239,
    3940796514530962282,
    -5882197405809569433,
    3095313889586102949,
    -1818050141166537098,
    5832080132947175283,
    7890064875145919662,
    8184139210799583195,
    -8073512175445549678,
    -7758774793014564506,
    -4581724029666783935,
    3516491885471466898,
    -8267083515063118116,
    6657089965014657519,
    5220884358887979358,
    1796677326474620641,
    5340761970648932916,
    1147977171614181568,
    5066037465548252321,
    2574765911837859848,
    1085848279845204775,
    -5873264506986385449,
    6116438694366558490,
    2107701075971293812,
    -7420077970933506541,
    2469478054175558874,
    -1855128755834809824,
    -5431463669011098282,
    -9038325065738319171,
    -6966276280341336160,
    7217693971077460129,
    -8314322083775271549,
    7196649268545224266,
    -3585711691453906209,
    -5267827091426810625,
    8057528650917418961,
    -5084103596553648165,
    -2601445448341207749,
    -7850010900052094367,
    6527366231383600011,
    3507654575162700890,
    9202058512774729859,
    1954818376891585542,
    -2582991129724600103,
    8299563319178235687,
    -5321504681635821435,
    7046310742295574065,
    -2376176645520785576,
    -7650733936335907755,
    8850422670118399721,
    3631909142291992901,
    5158881091950831288,
    -6340413719511654215,
    4763258931815816403,
    6280052734341785344,
    -4979582628649810958,
    2043464728020827976,
    -2678071570832690343,
    4562580375758598164,
    5495451168795427352,
    -7485059175264624713,
    553004618757816492,
    6895160632757959823,
    -989748114590090637,
    7139506338801360852,
    -672480814466784139,
    5535668688139305547,
    2430933853350256242,
    -3821430778991574732,
    -1063731997747047009,
    -3065878205254005442,
    7632066283658143750,
    6308328381617103346,
    3681878764086140361,
    3289686137190109749,
    6587997200611086848,
    244714774258135476,
    -5143583659437639708,
    8090302575944624335,
    2945117363431356361,
    -8359047641006034763,
    3009039260312620700,
    -793344576772241777,
    401084700045993341,
    -1968749590416080887,
    4707864159563588614,
    -3583123505891281857,
    -3240864324164777915,
    -5908273794572565703,
    -3719524458082857382,
    -5281400669679581926,
    8118566580304798074,
    3839261274019871296,
    7062410411742090847,
    -8481991033874568140,
    6027994129690250817,
    -6725542042704711878,
    -2971981702428546974,
    -7854441788951256975,
    8809096399316380241,
    6492004350391900708,
    2462145737463489636,
    -8818543617934476634,
    -5070345602623085213,
    -8961586321599299868,
    -3758656652254704451,
    -8630661632476012791,
    6764129236657751224,
    -709716318315418359,
    -3403028373052861600,
    -8838073512170985897,
    -3999237033416576341,
    -2920240395515973663,
    -2073249475545404416,
    368107899140673753,
    -6108185202296464250,
    -6307735683270494757,
    4782583894627718279,
    6718292300699989587,
    8387085186914375220,
    3387513132024756289,
    4654329375432538231,
    -292704475491394206,
    -3848998599978456535,
    7623042350483453954,
    7725442901813263321,
    9186225467561587250,
    -5132344747257272453,
    -6865740430362196008,
    2530936820058611833,
    1636551876240043639,
    -3658707362519810009,
    1452244145334316253,
    -7161729655835084979,
    -7943791770359481772,
    9108481583171221009,
    -3200093350120725999,
    5007630032676973346,
    2153168792952589781,
    6720334534964750538,
    -3181825545719981703,
    3433922409283786309,
    2285479922797300912,
    3110614940896576130,
    -2856812446131932915,
    -3804580617188639299,
    7163298419643543757,
    4891138053923696990,
    580618510277907015,
    1684034065251686769,
    4429514767357295841,
    -8893025458299325803,
    -8103734041042601133,
    7177515271653460134,
    4589042248470800257,
    -1530083407795771245,
    143607045258444228,
    246994305896273627,
    -8356954712051676521,
    6473547110565816071,
    3092379936208876896,
    2058427839513754051,
    -4089587328327907870,
    8785882556301281247,
    -3074039370013608197,
    -637529855400303673,
    6137678347805511274,
    -7152924852417805802,
    5708223427705576541,
    -3223714144396531304,
    4358391411789012426,
    325123008708389849,
    6837621693887290924,
    4843721905315627004,
    -3212720814705499393,
    -3825019837890901156,
    4602025990114250980,
    1044646352569048800,
    9106614159853161675,
    -8394115921626182539,
    -4304087667751778808,
    2681532557646850893,
    3681559472488511871,
    -3915372517896561773,
    -2889241648411946534,
    -6564663803938238204,
    -8060058171802589521,
    581945337509520675,
    3648778920718647903,
    -4799698790548231394,
    -7602572252857820065,
    220828013409515943,
    -1072987336855386047,
    4287360518296753003,
    -4633371852008891965,
    5513660857261085186,
    -2258542936462001533,
    -8744380348503999773,
    8746140185685648781,
    228500091334420247,
    1356187007457302238,
    3019253992034194581,
    3152601605678500003,
    -8793219284148773595,
    5559581553696971176,
    4916432985369275664,
    -8559797105120221417,
    -5802598197927043732,
    2868348622579915573,
    -7224052902810357288,
    -5894682518218493085,
    2587672709781371173,
    -7706116723325376475,
    3092343956317362483,
    -5561119517847711700,
    972445599196498113,
    -1558506600978816441,
    1708913533482282562,
    -2305554874185907314,
    -6005743014309462908,
    -6653329009633068701,
    -483583197311151195,
    2488075924621352812,
    -4529369641467339140,
    -4663743555056261452,
    2997203966153298104,
    1282559373026354493,
    240113143146674385,
    8665713329246516443,
    628141331766346752,
    -4651421219668005332,
    -7750560848702540400,
    7596648026010355826,
    -3132152619100351065,
    7834161864828164065,
    7103445518877254909,
    4390861237357459201,
    -4780718172614204074,
    -319889632007444440,
    622261699494173647,
    -3186110786557562560,
    -8718967088789066690,
    -1948156510637662747,
    -8212195255998774408,
    -7028621931231314745,
    2623071828615234808,
    -4066058308780939700,
    -5484966924888173764,
    -6683604512778046238,
    -6756087640505506466,
    5256026990536851868,
    7841086888628396109,
    6640857538655893162,
    -8021284697816458310,
    -7109857044414059830,
    -1689021141511844405,
    -4298087301956291063,
    -4077748265377282003,
    -998231156719803476,
    2719520354384050532,
    9132346697815513771,
    4332154495710163773,
    -2085582442760428892,
    6994721091344268833,
    -2556143461985726874,
    -8567931991128098309,
    59934747298466858,
    -3098398008776739403,
    -265597256199410390,
    2332206071942466437,
    -7522315324568406181,
    3154897383618636503,
    -7585605855467168281,
    -6762850759087199275,
    197309393502684135,
    -8579694182469508493,
    2543179307861934850,
    4350769010207485119,
    -4468719947444108136,
    -7207776534213261296,
    -1224312577878317200,
    4287946071480840813,
    8362686366770308971,
    6486469209321732151,
    -5605644191012979782,
    -1669018511020473564,
    4450022655153542367,
    -7618176296641240059,
    -3896357471549267421,
    -4596796223304447488,
    -6531150016257070659,
    -8982326463137525940,
    -4125325062227681798,
    -1306489741394045544,
    -8338554946557245229,
    5329160409530630596,
    7790979528857726136,
    4955070238059373407,
    -4304834761432101506,
    -6215295852904371179,
    3007769226071157901,
    -6753025801236972788,
    8928702772696731736,
    7856187920214445904,
    -4748497451462800923,
    7900176660600710914,
    -7082800908938549136,
    -6797926979589575837,
    -6737316883512927978,
    4186670094382025798,
    1883939007446035042,
    -414705992779907823,
    3734134241178479257,
    4065968871360089196,
    6953124200385847784,
    -7917685222115876751,
    -7585632937840318161,
    -5567246375906782599,
    -5256612402221608788,
    3106378204088556331,
    -2894472214076325998,
    4565385105440252958,
    1979884289539493806,
    -6891578849933910383,
    3783206694208922581,
    8464961209802336085,
    2843963751609577687,
    3030678195484896323,
    -4429654462759003204,
    4459239494808162889,
    402587895800087237,
    8057891408711167515,
    4541888170938985079,
    1042662272908816815,
    -3666068979732206850,
    2647678726283249984,
    2144477441549833761,
    -3417019821499388721,
    -2105601033380872185,
    5916597177708541638,
    -8760774321402454447,
    8833658097025758785,
    5970273481425315300,
    563813119381731307,
    -6455022486202078793,
    1598828206250873866,
    -4016978389451217698,
    -2988328551145513985,
    -6071154634840136312,
    8469693267274066490,
    125672920241807416,
    -3912292412830714870,
    -2559617104544284221,
    -486523741806024092,
    -4735332261862713930,
    5923302823487327109,
    -9082480245771672572,
    -1808429243461201518,
    7990420780896957397,
    4317817392807076702,
    3625184369705367340,
    -6482649271566653105,
    -3480272027152017464,
    -3225473396345736649,
    -368878695502291645,
    -3981164001421868007,
    -8522033136963788610,
    7609280429197514109,
    3020985755112334161,
    -2572049329799262942,
    2635195723621160615,
    5144520864246028816,
    -8188285521126945980,
    1567242097116389047,
    8172389260191636581,
    -2885551685425483535,
    -7060359469858316883,
    -6480181133964513127,
    -7317004403633452381,
    6011544915663598137,
    5932255307352610768,
    2241128460406315459,
    -8327867140638080220,
    3094483003111372717,
    4583857460292963101,
    9079887171656594975,
    -384082854924064405,
    -3460631649611717935,
    4225072055348026230,
    -7385151438465742745,
    3801620336801580414,
    -399845416774701952,
    -7446754431269675473,
    7899055018877642622,
    5421679761463003041,
    5521102963086275121,
    -4975092593295409910,
    8735487530905098534,
    -7462844945281082830,
    -2080886987197029914,
    -1000715163927557685,
    -4253840471931071485,
    -5828896094657903328,
    6424174453260338141,
    359248545074932887,
    -5949720754023045210,
    -2426265837057637212,
    3030918217665093212,
    -9077771202237461772,
    -3186796180789149575,
    740416251634527158,
    -2142944401404840226,
    6951781370868335478,
    399922722363687927,
    -8928469722407522623,
    -1378421100515597285,
    -8343051178220066766,
    -3030716356046100229,
    -8811767350470065420,
    9026808440365124461,
    6440783557497587732,
    4615674634722404292,
    539897290441580544,
    2096238225866883852,
    8751955639408182687,
    -7316147128802486205,
    7381039757301768559,
    6157238513393239656,
    -1473377804940618233,
    8629571604380892756,
    5280433031239081479,
    7101611890139813254,
    2479018537985767835,
    7169176924412769570,
    -1281305539061572506,
    -7865612307799218120,
    2278447439451174845,
    3625338785743880657,
    6477479539006708521,
    8976185375579272206,
    -3712000482142939688,
    1326024180520890843,
    7537449876596048829,
    5464680203499696154,
    3189671183162196045,
    6346751753565857109,
    -8982212049534145501,
    -6127578587196093755,
    -245039190118465649,
    -6320577374581628592,
    7208698530190629697,
    7276901792339343736,
    -7490986807540332668,
    4133292154170828382,
    2918308698224194548,
    -7703910638917631350,
    -3929437324238184044,
    -4300543082831323144,
    -6344160503358350167,
    5896236396443472108,
    -758328221503023383,
    -1894351639983151068,
    -307900319840287220,
    -6278469401177312761,
    -2171292963361310674,
    8382142935188824023,
    9103922860780351547,
    4152330101494654406,
];

// ---------------------------------------------------------------------------
// Leaders (Fase 3.4)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct LeadersLanguageView {
    pub name: String,
    pub total_seconds: f64,
}

#[derive(Debug, Serialize)]
pub struct LeadersRunningTotalView {
    pub total_seconds: f64,
    pub human_readable_total: String,
    pub daily_average: f64,
    pub human_readable_daily_average: String,
    pub languages: Vec<LeadersLanguageView>,
}

#[derive(Debug, Serialize)]
pub struct LeadersEntryView {
    pub rank: i64,
    pub running_total: LeadersRunningTotalView,
    pub user: UserView,
}

#[derive(Debug, Serialize)]
pub struct LeadersCurrentUserView {
    pub rank: i64,
    pub page: i64,
    pub user: UserView,
}

#[derive(Debug, Serialize)]
pub struct LeadersRangeView {
    pub end_text: String,
    pub end_date: String,
    pub start_text: String,
    pub start_date: String,
    pub name: String,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct LeadersView {
    pub current_user: Option<LeadersCurrentUserView>,
    pub data: Vec<LeadersEntryView>,
    pub page: i64,
    pub total_pages: i64,
    pub language: String,
    pub range: LeadersRangeView,
}

pub fn new_all_time_from(summary: &SummaryData, user: &User) -> AllTimeData {
    let total = summary.total_time();
    let tz = user_tz(user);
    AllTimeData {
        total_seconds: total as f32,
        text: fmt_wakatime_duration_secs(total),
        is_up_to_date: true,
        range: AllTimeRange {
            end: fmt_time_ms(summary.to_ms, &tz),
            end_date: format_date_ms(summary.to_ms, &tz),
            start: fmt_time_ms(summary.from_ms, &tz),
            start_date: format_date_ms(summary.from_ms, &tz),
            timezone: zone_abbrev_ms(summary.from_ms, &tz),
        },
    }
}
