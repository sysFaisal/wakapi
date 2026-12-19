//! WakaTime v1 compat view models (mirrors Go `models/compat/wakatime/v1`).

use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;

use crate::models::{SummaryData, SummaryItem, User};
use crate::routes::api::badge::fmt_wakatime_duration_secs;
use crate::routes::api::summary::{fmt_time_ms, local_zone_abbrev, user_tz};
use crate::utils::UserTz;

pub const DEFAULT_WAKA_USER_DISPLAY_NAME: &str = "Anonymous User";

// ---------------------------------------------------------------------------
// User
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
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

/// Go `User.TZ()` mutates an empty Location to "Local" the first time it is
/// touched, and NewFromUser then reports that mutated value. In practice the
/// shared cached user object has almost always been through TZ() by the time
/// users/current is served, so empty locations surface as "Local".
fn local_zone_name() -> String {
    "Local".to_string()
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
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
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
            let tmp = f
                .wrapping_add(a)
                .wrapping_add(K[i])
                .wrapping_add(m[g]);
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
    pub fn new_from_user(user: &User, avatar_template: &str, public_url: &str, base_path: &str) -> Self {
        let tz = if user.location_name().is_empty() {
            // Go: time.Now().Zone() name (server zone abbreviation).
            local_zone_name()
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

    pub fn new_public_from_user(user: &User, avatar_template: &str, public_url: &str, base_path: &str) -> Self {
        Self::new_user(user, false, avatar_template, public_url, base_path)
    }

    fn new_user(user: &User, is_self: bool, avatar_template: &str, public_url: &str, base_path: &str) -> Self {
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
}

fn user_tz_from_last_hb(_hb: &crate::models::Heartbeat) -> crate::utils::UserTz {
    // Go CustomTime from DB (epoch ms): time.UnixMilli yields Local zone.
    UserTz::Local
}

fn ms_time_str(ms: i64, _tz: &crate::utils::UserTz) -> String {
    // Go CustomTime from DB (epoch ms): time.UnixMilli yields Local zone.
    match DateTime::<Utc>::from_timestamp_millis(ms) {
        Some(dt) => dt
            .with_timezone(&chrono::Local)
            .to_rfc3339_opts(SecondsFormat::AutoSi, true),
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
            Some(FieldPresence::List(entries_from(items, s.total_time_by(ty))))
        } else if null_when_absent {
            Some(FieldPresence::Null)
        } else {
            None
        }
    };
    let branches = branch_field(&s.branches, crate::models::SUMMARY_BRANCH);
    let entities = branch_field(&s.entities, crate::models::SUMMARY_ENTITY);
    SummariesData {
        categories: entries_from(&s.categories, s.total_time_by(crate::models::SUMMARY_CATEGORY)),
        dependencies: Vec::new(),
        editors: entries_from(&s.editors, s.total_time_by(crate::models::SUMMARY_EDITOR)),
        languages: entries_from(&s.languages, s.total_time_by(crate::models::SUMMARY_LANGUAGE)),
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
        total_known += t - s.total_time_by_key(crate::models::SUMMARY_LANGUAGE, crate::models::UNKNOWN_SUMMARY_KEY);
    }

    let total_hrs = total_time as f64 / 3600.0;
    let total_mins = (total_time - (total_hrs as i64) * 3600) as f64 / 60.0;
    let total_days = crate::routes::api::summary::split_range_by_days_ms(min_date, max_date, range_tz)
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
        editors: entries_from(&summary.editors, summary.total_time_by(crate::models::SUMMARY_EDITOR)),
        languages: entries_from(&summary.languages, summary.total_time_by(crate::models::SUMMARY_LANGUAGE)),
        machines: entries_from(&summary.machines, summary.total_time_by(crate::models::SUMMARY_MACHINE)),
        projects: entries_from(&summary.projects, summary.total_time_by(crate::models::SUMMARY_PROJECT)),
        operating_systems: entries_from(
            &summary.operating_systems,
            summary.total_time_by(crate::models::SUMMARY_OS),
        ),
        branches: if summary.branches.is_empty() {
            None
        } else {
            Some(entries_from(&summary.branches, summary.total_time_by(crate::models::SUMMARY_BRANCH)))
        },
        categories: entries_from(&summary.categories, summary.total_time_by(crate::models::SUMMARY_CATEGORY)),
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
