use std::collections::HashMap;

use axum::Json;
use axum::extract::{Query, State};
use chrono::{DateTime, Datelike, Duration, FixedOffset, Months, NaiveDate, NaiveDateTime, Utc};

use crate::errors::AppError;
use crate::middlewares::authenticate::AuthUser;
use crate::models::{Alias, Filters, Summary, SummaryData, SummaryItem, User};
use crate::state::AppState;
use crate::utils::UserTz;

const SUMMARY_PROJECT: i64 = 0;
const SUMMARY_LANGUAGE: i64 = 1;
const SUMMARY_EDITOR: i64 = 2;
const SUMMARY_OS: i64 = 3;
const SUMMARY_MACHINE: i64 = 4;
const SUMMARY_LABEL: i64 = 5;
const SUMMARY_BRANCH: i64 = 6;
const SUMMARY_CATEGORY: i64 = 8;

fn zero_time() -> DateTime<FixedOffset> {
    let naive = NaiveDate::from_ymd_opt(1, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc).fixed_offset()
}

/// Mirrors Go helpers.ParseDateTimeTZ.
pub(crate) fn parse_datetime(s: &str, tz: &UserTz) -> Option<DateTime<FixedOffset>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.fixed_offset());
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S") {
        return tz.from_local(naive);
    }
    if let Ok(date) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(tz.midnight(date));
    }
    None
}

/// Effective timezone for a user (`User.TZ`): empty/invalid location falls
/// back to the server local zone.
pub(crate) fn user_tz(user: &User) -> UserTz {
    UserTz::from_location(user.location_name())
}

/// Mirrors Go `utils.ResolveIANAZone`: for "Local", resolve the
/// /etc/localtime symlink target when available. Note Go's `time.Local`
/// String() is "Local" only when TZ is unset; with TZ set (e.g. "UTC") it
/// reports that zone name and ResolveIANAZone returns it unchanged.
pub(crate) fn resolve_iana_zone_name(tz: &UserTz) -> String {
    match tz {
        UserTz::Named(n) => n.to_string(),
        UserTz::Local => {
            if let Ok(env_tz) = std::env::var("TZ") {
                let env_tz = env_tz.trim();
                if !env_tz.is_empty() {
                    let name = env_tz.strip_prefix(':').unwrap_or(env_tz);
                    if !name.is_empty() {
                        return name.to_string();
                    }
                }
            }
            if let Ok(target) = std::fs::read_link("/etc/localtime") {
                let s = target.to_string_lossy();
                if let Some(idx) = s.rfind("zoneinfo/") {
                    return s[idx + "zoneinfo/".len()..].to_string();
                }
            }
            "Local".to_string()
        }
    }
}

/// Go `time.Now().Zone()` name (zone abbreviation) for the server-local zone.
/// With TZ set, Go reports that zone's abbreviation; otherwise the system
/// zone abbreviation. ponytail: falls back to chrono's offset format when no
/// IANA name can be resolved.
pub(crate) fn local_zone_abbrev() -> String {
    if let Ok(env_tz) = std::env::var("TZ") {
        let env_tz = env_tz.trim();
        if !env_tz.is_empty() {
            let name = env_tz.strip_prefix(':').unwrap_or(env_tz);
            if let Ok(tz) = name.parse::<chrono_tz::Tz>() {
                return Utc::now().with_timezone(&tz).format("%Z").to_string();
            }
            if chrono::offset::Local::now().offset().local_minus_utc() == 0 {
                return "UTC".to_string();
            }
        }
    }
    if let Ok(target) = std::fs::read_link("/etc/localtime") {
        let s = target.to_string_lossy();
        if let Some(idx) = s.rfind("zoneinfo/") {
            let name = &s[idx + "zoneinfo/".len()..];
            if let Ok(tz) = name.parse::<chrono_tz::Tz>() {
                return Utc::now().with_timezone(&tz).format("%Z").to_string();
            }
        }
    }
    chrono::Local::now().format("%Z").to_string()
}

/// Format epoch ms as Go `time.Time` JSON (RFC3339Nano, UTC-aware).
pub(crate) fn fmt_time_ms(ms: i64, tz: &UserTz) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms)
        .map(|d| crate::utils::fmt_rfc3339_nano_go(tz.to_local(d)))
        .unwrap_or_default()
}

/// `[:12] months ago` on a local datetime (Go `AddDate(0, -n, 0)`).
fn sub_months_local(dt: DateTime<FixedOffset>, tz: &UserTz, months: u32) -> DateTime<FixedOffset> {
    let date = dt.date_naive();
    let target_month = date.month() as i32 - months as i32;
    let (year, month) = {
        let total = date.year() * 12 + (target_month - 1);
        (total.div_euclid(12), total.rem_euclid(12) + 1)
    };
    let month = month as u32;
    let max_day = {
        let next = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap()
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1).unwrap()
        };
        let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
        (next - first).num_days()
    };
    let day = date.day().min(max_day as u32);
    let target = NaiveDate::from_ymd_opt(year, month, day).unwrap();
    let naive = NaiveDateTime::new(target, dt.naive_local().time());
    tz.from_local(naive).unwrap_or(dt)
}

/// Mirrors Go `helpers.ResolveIntervalRawTZ`: resolves any interval alias
/// (Go's `ParseInterval`), returns None for unknown aliases.
/// Aliases include display names like "Last 7 Days".
pub(crate) fn resolve_interval_go(
    interval: &str,
    tz: &UserTz,
    start_of_week: i64,
) -> Option<(DateTime<FixedOffset>, DateTime<FixedOffset>)> {
    let canonical = canonical_interval_key_strict(interval)?;
    let now = tz.now_local();
    let today_date = now.date_naive();
    let begin_today = tz.midnight(today_date);
    let weekday = today_date.weekday().num_days_from_sunday() as i64;
    let diff = (weekday - start_of_week).rem_euclid(7);
    let begin_week = tz.midnight(today_date - Duration::days(diff));
    let begin_month =
        tz.midnight(NaiveDate::from_ymd_opt(today_date.year(), today_date.month(), 1).unwrap());
    let begin_year = tz.midnight(NaiveDate::from_ymd_opt(today_date.year(), 1, 1).unwrap());

    let (from, to) = match canonical {
        "today" => (begin_today, now),
        "day" => (begin_today - Duration::days(1), begin_today),
        "24_hours" => (now - Duration::hours(24), now),
        "week" => (begin_week, now),
        "last_week" => (begin_week - Duration::days(7), begin_week),
        "month" => (begin_month, now),
        "last_month" => (
            begin_month.checked_sub_months(Months::new(1)).unwrap(),
            begin_month,
        ),
        "year" => (begin_year, now),
        "7_days" => (sub_days(tz, now, 7), now),
        "Last 7 Days from Yesterday" => (
            tz.midnight(today_date - Duration::days(8)),
            tz.midnight(today_date - Duration::days(1)),
        ),
        "14_days" => (sub_days(tz, now, 14), now),
        "30_days" => (sub_days(tz, now, 30), now),
        "6_months" => (sub_months_local(now, tz, 6), now),
        "12_months" => (sub_months_local(now, tz, 12), now),
        "any" => (
            tz.to_local(DateTime::<Utc>::from_timestamp(0, 0).unwrap()),
            now,
        ),
        _ => return None,
    };
    Some((from, to))
}

/// Strict canonicalization incl. display-name aliases (models/interval.go).
pub(crate) fn canonical_interval_key_strict(interval: &str) -> Option<&'static str> {
    Some(match interval {
        "today" | "Today" => "today",
        "day" | "yesterday" | "Yesterday" => "day",
        "24_hours" | "last_24_hours" | "last_day" | "Last 24 Hours" => "24_hours",
        "week" | "This Week" => "week",
        "last_week" | "Last Week" => "last_week",
        "month" | "This Month" => "month",
        "last_month" | "Last Month" => "last_month",
        "year" | "This Year" => "year",
        "7_days" | "last_7_days" | "Last 7 Days" => "7_days",
        "Last 7 Days from Yesterday" => "Last 7 Days from Yesterday",
        "14_days" | "last_14_days" | "Last 14 Days" => "14_days",
        "30_days" | "last_30_days" | "Last 30 Days" => "30_days",
        "6_months" | "last_6_months" | "Last 6 Months" => "6_months",
        "12_months" | "last_12_months" | "last_year" | "Last 12 Months" => "12_months",
        "any" | "all_time" | "All Time" => "any",
        _ => return None,
    })
}

/// Human-readable display name (models.IntervalKey.GetHumanReadable):
/// first alias starting with an uppercase letter.
pub(crate) fn interval_human_readable(canonical_key: &str) -> &'static str {
    match canonical_key {
        "today" => "Today",
        "day" => "Yesterday",
        "24_hours" => "Last 24 Hours",
        "week" => "This Week",
        "last_week" => "Last Week",
        "month" => "This Month",
        "last_month" => "Last Month",
        "year" => "This Year",
        "7_days" => "Last 7 Days",
        "Last 7 Days from Yesterday" => "Last 7 Days from Yesterday",
        "14_days" => "Last 14 Days",
        "30_days" => "Last 30 Days",
        "6_months" => "Last 6 Months",
        "12_months" => "Last 12 Months",
        "any" => "All Time",
        _ => "",
    }
}

/// Mirrors Go `helpers.ResolveMaximumRange`: returns the interval alias
/// (index [1]) for the maximum allowed sharing window, or None when
/// `days == 0`.
pub(crate) fn resolve_maximum_range_alias(days: i64) -> Option<&'static str> {
    if days == 0 {
        return None;
    }
    if days < 0 {
        return Some("all_time");
    }
    if days < 7 {
        return Some("last_24_hours");
    }
    if days < 14 {
        return Some("last_7_days");
    }
    if days < 30 {
        return Some("last_14_days");
    }
    if days < 184 {
        return Some("last_30_days");
    }
    if days < 366 {
        return Some("last_6_months");
    }
    Some("last_12_months")
}

/// Mirrors Go `utils.SplitRangeByDays`: splits [from, to) at day boundaries
/// in the location carried by `from` (here: the explicit `tz`, which is the
/// user/request timezone used by the callers).
pub(crate) fn split_range_by_days_ms(from_ms: i64, to_ms: i64, tz: &UserTz) -> Vec<(i64, i64)> {
    let mut intervals = Vec::new();
    let mut t1 = from_ms;
    while t1 < to_ms {
        let Some(utc) = DateTime::<Utc>::from_timestamp_millis(t1) else {
            break;
        };
        let local_date = tz.to_local(utc).date_naive();
        let begin_ms = tz.midnight(local_date).timestamp_millis();
        let t2_candidate = begin_ms + 86_400_000;
        if t2_candidate == t1 {
            t1 = begin_ms + 2 * 86_400_000;
            continue;
        }
        let t2 = t2_candidate.min(to_ms);
        intervals.push((t1, t2));
        t1 = t2;
    }
    intervals
}

fn sub_days(tz: &UserTz, now: DateTime<FixedOffset>, days: i64) -> DateTime<FixedOffset> {
    let naive = now.naive_local() - Duration::days(days);
    tz.from_local(naive)
        .unwrap_or_else(|| now - Duration::days(days))
}

/// Mirrors Go helpers.ResolveIntervalRawTZ / ResolveIntervalTZ.
fn resolve_interval(
    interval: &str,
    tz: &UserTz,
    start_of_week: i64,
) -> (DateTime<FixedOffset>, DateTime<FixedOffset>) {
    let now = tz.now_local();
    let today_date = now.date_naive();
    let begin_today = tz.midnight(today_date);
    let weekday = today_date.weekday().num_days_from_sunday() as i64;
    let diff = (weekday - start_of_week).rem_euclid(7);
    let begin_week = tz.midnight(today_date - Duration::days(diff));
    let begin_month =
        tz.midnight(NaiveDate::from_ymd_opt(today_date.year(), today_date.month(), 1).unwrap());
    let begin_year = tz.midnight(NaiveDate::from_ymd_opt(today_date.year(), 1, 1).unwrap());

    let (from, to) = match interval {
        "today" => (begin_today, now),
        "yesterday" | "day" => (begin_today - Duration::days(1), begin_today),
        "24_hours" | "last_24_hours" | "last_day" => (now - Duration::hours(24), now),
        "week" => (begin_week, now),
        "last_week" => (begin_week - Duration::days(7), begin_week),
        "month" => (begin_month, now),
        "last_month" => (
            begin_month.checked_sub_months(Months::new(1)).unwrap(),
            begin_month,
        ),
        "year" => (begin_year, now),
        "7_days" | "last_7_days" => (sub_days(tz, now, 7), now),
        "14_days" | "last_14_days" => (sub_days(tz, now, 14), now),
        "30_days" | "last_30_days" => (sub_days(tz, now, 30), now),
        "6_months" | "last_6_months" => (now.checked_sub_months(Months::new(6)).unwrap(), now),
        "12_months" | "last_12_months" | "last_year" => {
            (now.checked_sub_months(Months::new(12)).unwrap(), now)
        }
        "any" | "all_time" => (
            tz.to_local(DateTime::<Utc>::from_timestamp(0, 0).unwrap()),
            now,
        ),
        _ => return (zero_time(), zero_time()),
    };
    (from, to)
}

fn sort_items(items: &mut [SummaryItem]) {
    // Go: sort.Sort(sort.Reverse(items)) with Less = Total < Total. The sort
    // is unstable and has NO key tie-break, so equal totals keep whatever
    // order the aggregation produced (map iteration order in Go, insertion
    // order here). A key tie-break would deterministically diverge (e.g.
    // "alpha" before "proj" at equal totals). Stable sort by total only.
    items.sort_by(|a, b| b.total.cmp(&a.total));
}

fn parse_filters(params: &HashMap<String, String>) -> Filters {
    let get =
        |name: &str| -> Option<String> { params.get(name).filter(|s| !s.is_empty()).cloned() };
    let mut f = Filters::default();
    if let Some(v) = get("project") {
        f.project.push(v);
    }
    if let Some(v) = get("language") {
        f.language.push(v);
    }
    if let Some(v) = get("editor") {
        f.editor.push(v);
    }
    if let Some(v) = get("machine") {
        f.machine.push(v);
    }
    if let Some(v) = get("operating_system") {
        f.os.push(v);
    }
    if let Some(v) = get("label") {
        f.label.push(v);
    }
    if let Some(v) = get("branch") {
        f.branch.push(v);
    }
    // Go ParseSummaryFilters maps "entity" to SummaryBranch as well.
    if let Some(v) = get("entity") {
        f.branch.push(v);
    }
    if let Some(v) = get("category") {
        f.category.push(v);
    }
    f
}

fn resolve_alias_value(
    value: &str,
    summary_type: i64,
    aliases: &[Alias],
    canonical_language_names: &HashMap<String, String>,
) -> String {
    let canonical = crate::utils::canonical_name(value, summary_type, canonical_language_names);
    for a in aliases {
        if a.r#type == summary_type && crate::utils::wildmatch(&a.value, &canonical) {
            return a.key.clone();
        }
    }
    canonical
}

/// Mirrors Go models.Summary.WithResolvedAliases for one item list.
fn apply_aliases(
    items: Vec<SummaryItem>,
    summary_type: i64,
    aliases: &[Alias],
    canonical_language_names: &HashMap<String, String>,
) -> Vec<SummaryItem> {
    let mut aliased: Vec<SummaryItem> = Vec::new();
    for item in &items {
        let key = resolve_alias_value(&item.key, summary_type, aliases, canonical_language_names);
        if key == item.key {
            aliased.push(item.clone());
        }
    }
    for item in items {
        let key = resolve_alias_value(&item.key, summary_type, aliases, canonical_language_names);
        if key != item.key {
            if let Some(target) = aliased.iter_mut().find(|i| i.key == key) {
                target.total += item.total;
            } else {
                aliased.push(SummaryItem {
                    key,
                    total: item.total,
                });
            }
        }
    }
    aliased
}

fn resolve_aliases_reverse(
    aliases: &[Alias],
    all_projects: &[String],
    summary_type: i64,
    key: &str,
) -> Vec<String> {
    let mut out = Vec::new();
    for a in aliases
        .iter()
        .filter(|a| a.r#type == summary_type && a.key == key)
    {
        if a.value.contains('*') || a.value.contains('?') {
            for p in all_projects {
                if crate::utils::wildmatch(&a.value, p) {
                    out.push(p.clone());
                }
            }
        } else {
            out.push(a.value.clone());
        }
    }
    out
}

fn expand_filter_aliases(
    list: &mut Vec<String>,
    summary_type: i64,
    aliases: &[Alias],
    all_projects: &[String],
) {
    if list.is_empty() {
        return;
    }
    let original = list.clone();
    let mut updated = Vec::with_capacity(original.len());
    for e in original {
        updated.push(e.clone());
        updated.extend(resolve_aliases_reverse(
            aliases,
            all_projects,
            summary_type,
            &e,
        ));
    }
    *list = updated;
}

fn fill_missing(
    projects: &mut Vec<SummaryItem>,
    languages: &mut Vec<SummaryItem>,
    editors: &mut Vec<SummaryItem>,
    operating_systems: &mut Vec<SummaryItem>,
    machines: &mut Vec<SummaryItem>,
    labels: &mut Vec<SummaryItem>,
    branches: &mut Vec<SummaryItem>,
    entities: &mut Vec<SummaryItem>,
    categories: &mut Vec<SummaryItem>,
) {
    let sum = |items: &Vec<SummaryItem>| -> i64 { items.iter().map(|i| i.total).sum() };
    let all_empty = projects.is_empty()
        && languages.is_empty()
        && editors.is_empty()
        && operating_systems.is_empty()
        && machines.is_empty()
        && labels.is_empty()
        && branches.is_empty()
        && entities.is_empty()
        && categories.is_empty();
    if all_empty {
        return;
    }
    let present_total = [
        &*projects,
        &*languages,
        &*editors,
        &*operating_systems,
        &*machines,
        &*labels,
        &*branches,
        &*entities,
        &*categories,
    ]
    .into_iter()
    .map(sum)
    .find(|&t| t != 0);
    let Some(wanted) = present_total else {
        return;
    };
    let fill = |items: &mut Vec<SummaryItem>, key: &str| {
        if items.is_empty() && wanted > 0 {
            items.push(SummaryItem {
                key: key.to_string(),
                total: wanted,
            });
        }
    };
    fill(projects, "unknown");
    fill(languages, "unknown");
    fill(editors, "unknown");
    fill(operating_systems, "unknown");
    fill(machines, "unknown");
    fill(labels, "default");
    fill(branches, "unknown");
    fill(entities, "unknown");
    fill(categories, "unknown");
}

/// Maps a Go interval alias to its canonical key (models/interval.go).
/// Returns None for unknown aliases.
pub fn canonical_interval_key(interval: &str) -> Option<&'static str> {
    Some(match interval {
        "today" => "today",
        "day" | "yesterday" => "day",
        "24_hours" | "last_24_hours" | "last_day" => "24_hours",
        "week" => "week",
        "last_week" => "last_week",
        "month" => "month",
        "last_month" => "last_month",
        "year" => "year",
        "7_days" | "last_7_days" => "7_days",
        "Last 7 Days from Yesterday" => "Last 7 Days from Yesterday",
        "14_days" | "last_14_days" => "14_days",
        "30_days" | "last_30_days" => "30_days",
        "6_months" | "last_6_months" => "6_months",
        "12_months" | "last_12_months" | "last_year" => "12_months",
        "any" | "all_time" => "any",
        _ => return None,
    })
}

/// Resolves a canonical interval key to (from_ms, to_ms) in the user TZ.
/// Mirrors Go helpers.ResolveIntervalTZ.
pub fn resolve_interval_ms(canonical_key: &str, tz: &UserTz, start_of_week: i64) -> (i64, i64) {
    let now = tz.now_local();
    let today_date = now.date_naive();
    let begin_today = tz.midnight(today_date);
    let weekday = today_date.weekday().num_days_from_sunday() as i64;
    let diff = (weekday - start_of_week).rem_euclid(7);
    let begin_week = tz.midnight(today_date - Duration::days(diff));
    let begin_month =
        tz.midnight(NaiveDate::from_ymd_opt(today_date.year(), today_date.month(), 1).unwrap());
    let begin_year = tz.midnight(NaiveDate::from_ymd_opt(today_date.year(), 1, 1).unwrap());

    let (from, to) = match canonical_key {
        "today" => (begin_today, now),
        "day" => (begin_today - Duration::days(1), begin_today),
        "24_hours" => (now - Duration::hours(24), now),
        "week" => (begin_week, now),
        "last_week" => (begin_week - Duration::days(7), begin_week),
        "month" => (begin_month, now),
        "last_month" => (
            begin_month.checked_sub_months(Months::new(1)).unwrap(),
            begin_month,
        ),
        "year" => (begin_year, now),
        "7_days" => (sub_days(tz, now, 7), now),
        "Last 7 Days from Yesterday" => (
            tz.midnight(today_date - Duration::days(8)),
            tz.midnight(today_date - Duration::days(1)),
        ),
        "14_days" => (sub_days(tz, now, 14), now),
        "30_days" => (sub_days(tz, now, 30), now),
        "6_months" => (now.checked_sub_months(Months::new(6)).unwrap(), now),
        "12_months" => (now.checked_sub_months(Months::new(12)).unwrap(), now),
        _ => (
            tz.to_local(DateTime::<Utc>::from_timestamp(0, 0).unwrap()),
            now,
        ),
    };
    (from.timestamp_millis(), to.timestamp_millis())
}

/// Go routes/utils.GetBadgeParams: parses interval + single entity filter
/// from the request path, enforces ShareDataMaxDays breadth and filter
/// sharing permission. Err(message) maps to HTTP 403 in the badge handlers.
pub fn parse_badge_params(
    req_path: &str,
    is_same_user: bool,
    user: &crate::models::User,
) -> Result<((i64, i64), Filters), &'static str> {
    // interval:([a-z0-9_]+)
    let mut interval_key = "30_days";
    if let Some(pos) = req_path.find("interval:") {
        let rest = &req_path[pos + "interval:".len()..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .collect();
        if let Some(k) = canonical_interval_key(&name) {
            interval_key = k;
        }
    }
    let tz = UserTz::from_location(user.location_name());
    let (range_from, range_to) = resolve_interval_ms(interval_key, &tz, user.start_of_week_day());

    let share_days = user.share_data_max_days.unwrap_or(0);
    if share_days >= 0 && !is_same_user {
        let min_start = range_to - share_days * 86_400_000;
        if range_from < min_start {
            return Err(crate::routes::api::badge::ERR_TOO_BROAD);
        }
    }

    let filters = parse_badge_filters(req_path);

    if !is_same_user {
        crate::routes::api::badge::check_filter_permissions(&filters, user)?;
    }
    Ok(((range_from, range_to), filters))
}

fn parse_badge_filters(req_path: &str) -> Filters {
    let mut filters = Filters::default();
    for (entity, field) in [
        ("project:", SUMMARY_PROJECT),
        ("os:", SUMMARY_OS),
        ("editor:", SUMMARY_EDITOR),
        ("language:", SUMMARY_LANGUAGE),
        ("machine:", SUMMARY_MACHINE),
        ("label:", SUMMARY_LABEL),
    ] {
        if let Some(pos) = req_path.find(entity) {
            let rest = &req_path[pos + entity.len()..];
            let key: String = rest
                .chars()
                .take_while(|c| !matches!(c, ':' | '?' | '&' | '/'))
                .collect();
            if key.is_empty() {
                continue;
            }
            match field {
                SUMMARY_PROJECT => filters.project.push(key),
                SUMMARY_OS => filters.os.push(key),
                SUMMARY_EDITOR => filters.editor.push(key),
                SUMMARY_LANGUAGE => filters.language.push(key),
                SUMMARY_MACHINE => filters.machine.push(key),
                SUMMARY_LABEL => filters.label.push(key),
                _ => {}
            }
            break;
        }
    }
    filters
}

/// LoadUserSummaryByParams equivalent returning total seconds: resolves the
/// aliased summary (aliases + project labels + SelectFilteredOnly like badge)
/// and returns TotalTime in seconds.
pub async fn aliased_total_secs(
    state: &AppState,
    user: &crate::models::User,
    interval: &(i64, i64),
    filters_in: &Filters,
) -> Result<i64, AppError> {
    let mut filters = filters_in.clone();
    let aliases = state.aliases.get_by_user(&user.id).await?;
    let project_labels = state
        .project_labels
        .get_by_user(&user.id)
        .await
        .unwrap_or_default();
    let all_projects = state
        .heartbeats
        .repo()
        .distinct_projects(&user.id)
        .await
        .unwrap_or_default();

    // Aliased(): label -> projects reverse resolution, then alias expansion.
    if !filters.project_exists() && Filters::exists(&filters.label) {
        let grouped = state
            .project_labels
            .get_by_user_grouped_inverted(&user.id)
            .await
            .unwrap_or_default();
        for l in filters.label.clone() {
            if let Some(rows) = grouped.get(&l) {
                for row in rows {
                    if let Some(pk) = row.project_key.as_deref() {
                        filters.project.push(pk.to_string());
                    }
                }
            }
        }
    }
    expand_filter_aliases(
        &mut filters.project,
        SUMMARY_PROJECT,
        &aliases,
        &all_projects,
    );
    expand_filter_aliases(&mut filters.os, SUMMARY_OS, &aliases, &all_projects);
    expand_filter_aliases(
        &mut filters.language,
        SUMMARY_LANGUAGE,
        &aliases,
        &all_projects,
    );
    expand_filter_aliases(&mut filters.editor, SUMMARY_EDITOR, &aliases, &all_projects);
    expand_filter_aliases(
        &mut filters.machine,
        SUMMARY_MACHINE,
        &aliases,
        &all_projects,
    );
    expand_filter_aliases(&mut filters.branch, SUMMARY_BRANCH, &aliases, &all_projects);
    expand_filter_aliases(&mut filters.category, 8, &aliases, &all_projects);

    // SelectFilteredOnly: single-type filters use the fast path in Go
    // Retrieve (persisted summary + KeepOnly/ApplyFilter when it covers the
    // range; live recompute otherwise). The Rust retrieve() with filters
    // always recomputes from durations; totals match Go's filtered result.
    let data = state
        .summaries
        .retrieve(interval.0, interval.1, user, &filters, None)
        .await?;
    let canonical_map = &state.config.app.canonical_language_names;

    let mut projects = apply_aliases(data.projects, SUMMARY_PROJECT, &aliases, canonical_map);
    let mut languages = apply_aliases(data.languages, SUMMARY_LANGUAGE, &aliases, canonical_map);
    let mut editors = apply_aliases(data.editors, SUMMARY_EDITOR, &aliases, canonical_map);
    let operating_systems =
        apply_aliases(data.operating_systems, SUMMARY_OS, &aliases, canonical_map);
    let mut machines = apply_aliases(data.machines, SUMMARY_MACHINE, &aliases, canonical_map);
    let mut categories = apply_aliases(data.categories, SUMMARY_CATEGORY, &aliases, canonical_map);
    let branches = data.branches;
    let entities = data.entities;

    // withProjectLabels + FillBy(Project, Label) + FillMissing (as in summary route).
    let project_totals: HashMap<String, i64> =
        projects.iter().map(|p| (p.key.clone(), p.total)).collect();
    let mut label_map: HashMap<String, i64> = HashMap::new();
    for l in &project_labels {
        let pk = l.project_key.as_deref().unwrap_or("");
        let lb = l.label.as_deref().unwrap_or("");
        if let Some(&total) = project_totals.get(pk) {
            *label_map.entry(lb.to_string()).or_insert(0) += total;
        }
    }
    let mut labels: Vec<SummaryItem> = label_map
        .into_iter()
        .filter(|(_, t)| *t > 0)
        .map(|(key, total)| SummaryItem { key, total })
        .collect();
    let project_total: i64 = projects.iter().map(|i| i.total).sum();
    let labels_total: i64 = labels.iter().map(|i| i.total).sum();
    let default_total = project_total - labels_total;
    if default_total > 0 {
        if let Some(existing) = labels.iter_mut().find(|i| i.key == "default") {
            existing.total = default_total;
        } else {
            labels.push(SummaryItem {
                key: "default".to_string(),
                total: default_total,
            });
        }
    }

    let mut operating_systems = operating_systems;
    let mut branches = branches;
    let mut entities = entities;
    fill_missing(
        &mut projects,
        &mut languages,
        &mut editors,
        &mut operating_systems,
        &mut machines,
        &mut labels,
        &mut branches,
        &mut entities,
        &mut categories,
    );

    // TotalTime: first present type in Go order (project, language, editor,
    // os, machine, label, branch, entity, category).
    for items in [
        &projects,
        &languages,
        &editors,
        &operating_systems,
        &machines,
        &labels,
        &branches,
        &entities,
        &categories,
    ] {
        let total: i64 = items.iter().map(|i| i.total).sum();
        if total != 0 {
            return Ok(total);
        }
    }
    Ok(0)
}

/// Full `Aliased` equivalent returning a `SummaryData` with from_ms/to_ms
/// already in the user's TZ (ms are TZ-independent instants). Honors
/// `SelectFilteredOnly` fast path like Go's `Retrieve` (single-type filter:
/// keep only that type, apply filter) when set; otherwise the generic
/// retrieve path (which recomputes from durations when filters exist).
/// `with_details` mirrors Go's `IsProjectDetails` gate for branches/entities.
pub(crate) async fn aliased_summary(
    state: &AppState,
    user: &User,
    from_ms: i64,
    to_ms: i64,
    filters_in: &Filters,
    select_filtered_only: bool,
) -> Result<SummaryData, AppError> {
    let mut filters = filters_in.clone();
    let aliases = state.aliases.get_by_user(&user.id).await?;
    let project_labels = state
        .project_labels
        .get_by_user(&user.id)
        .await
        .unwrap_or_default();
    let all_projects = state
        .heartbeats
        .repo()
        .distinct_projects(&user.id)
        .await
        .unwrap_or_default();

    // Aliased(): filter post-processing — project labels reverse, then aliases reverse.
    if !filters.project_exists() && Filters::exists(&filters.label) {
        let grouped = state
            .project_labels
            .get_by_user_grouped_inverted(&user.id)
            .await
            .unwrap_or_default();
        for l in filters.label.clone() {
            if let Some(rows) = grouped.get(&l) {
                for row in rows {
                    if let Some(pk) = row.project_key.as_deref() {
                        filters.project.push(pk.to_string());
                    }
                }
            }
        }
    }
    expand_filter_aliases(
        &mut filters.project,
        SUMMARY_PROJECT,
        &aliases,
        &all_projects,
    );
    expand_filter_aliases(&mut filters.os, SUMMARY_OS, &aliases, &all_projects);
    expand_filter_aliases(
        &mut filters.language,
        SUMMARY_LANGUAGE,
        &aliases,
        &all_projects,
    );
    expand_filter_aliases(&mut filters.editor, SUMMARY_EDITOR, &aliases, &all_projects);
    expand_filter_aliases(
        &mut filters.machine,
        SUMMARY_MACHINE,
        &aliases,
        &all_projects,
    );
    expand_filter_aliases(&mut filters.branch, SUMMARY_BRANCH, &aliases, &all_projects);
    expand_filter_aliases(&mut filters.category, 8, &aliases, &all_projects);

    let with_details = filters.is_project_details() && !select_filtered_only;

    let mut data =
        if select_filtered_only && filters.count_distinct_types() == 1 && !filters.is_empty() {
            // Go Retrieve special case (single type + SelectFilteredOnly):
            // fetch persisted (or recompute) without filtering, then KeepOnly +
            // ApplyFilter. The Rust retrieve() with filters recomputes from
            // durations and applies match_duration, which yields the same items
            // for the kept type; other types must be cleared afterwards.
            let mut d = state
                .summaries
                .retrieve(from_ms, to_ms, user, &filters, None)
                .await?;
            // KeepOnly: clear every type except the filtered one.
            let keep = one_filter_entity(&filters);
            for t in crate::models::all_summary_types() {
                if t != keep {
                    if let Some(list) = d.get_by_type_mut(t) {
                        list.clear();
                    }
                }
            }
            // ApplyFilter already enforced by match_duration on durations; the
            // kept list is already filtered. Keep labels handling below.
            d
        } else if select_filtered_only && filters.is_empty() {
            // WithSelectFilteredOnly on empty filters: flag set but no filter;
            // Go Retrieve falls through to plain retrieve of persisted summaries.
            state
                .summaries
                .retrieve(from_ms, to_ms, user, &Filters::default(), None)
                .await?
        } else {
            state
                .summaries
                .retrieve(from_ms, to_ms, user, &filters, None)
                .await?
        };

    let canonical_map = &state.config.app.canonical_language_names;

    let mut projects = apply_aliases(
        std::mem::take(&mut data.projects),
        SUMMARY_PROJECT,
        &aliases,
        canonical_map,
    );
    let mut languages = apply_aliases(
        std::mem::take(&mut data.languages),
        SUMMARY_LANGUAGE,
        &aliases,
        canonical_map,
    );
    let mut editors = apply_aliases(
        std::mem::take(&mut data.editors),
        SUMMARY_EDITOR,
        &aliases,
        canonical_map,
    );
    let mut operating_systems = apply_aliases(
        std::mem::take(&mut data.operating_systems),
        SUMMARY_OS,
        &aliases,
        canonical_map,
    );
    let mut machines = apply_aliases(
        std::mem::take(&mut data.machines),
        SUMMARY_MACHINE,
        &aliases,
        canonical_map,
    );
    let mut categories = apply_aliases(
        std::mem::take(&mut data.categories),
        SUMMARY_CATEGORY,
        &aliases,
        canonical_map,
    );
    // Branches/entities are kept here so FillMissing can fill them like Go;
    // they are cleared after fill_missing when not project-details.
    let mut branches = apply_aliases(
        std::mem::take(&mut data.branches),
        SUMMARY_BRANCH,
        &aliases,
        canonical_map,
    );
    let mut entities = std::mem::take(&mut data.entities);

    // withProjectLabels -> FillBy(Project, Label) -> FillMissing.
    let project_totals: HashMap<String, i64> =
        projects.iter().map(|p| (p.key.clone(), p.total)).collect();
    let mut label_map: HashMap<String, i64> = HashMap::new();
    for l in &project_labels {
        let pk = l.project_key.as_deref().unwrap_or("");
        let lb = l.label.as_deref().unwrap_or("");
        if let Some(&total) = project_totals.get(pk) {
            *label_map.entry(lb.to_string()).or_insert(0) += total;
        }
    }
    let mut labels: Vec<SummaryItem> = label_map
        .into_iter()
        .filter(|(_, t)| *t > 0)
        .map(|(key, total)| SummaryItem { key, total })
        .collect();
    let project_total: i64 = projects.iter().map(|i| i.total).sum();
    let labels_total: i64 = labels.iter().map(|i| i.total).sum();
    let default_total = project_total - labels_total;
    if default_total > 0 {
        if let Some(existing) = labels.iter_mut().find(|i| i.key == "default") {
            existing.total = default_total;
        } else {
            labels.push(SummaryItem {
                key: "default".to_string(),
                total: default_total,
            });
        }
    }

    fill_missing(
        &mut projects,
        &mut languages,
        &mut editors,
        &mut operating_systems,
        &mut machines,
        &mut labels,
        &mut branches,
        &mut entities,
        &mut categories,
    );

    // Go Aliased: after FillMissing, branches/entities are nilled unless
    // project-details (project filter set and not SelectFilteredOnly).
    if !with_details {
        branches.clear();
        entities.clear();
    }

    sort_items(&mut projects);
    sort_items(&mut languages);
    sort_items(&mut editors);
    sort_items(&mut operating_systems);
    sort_items(&mut machines);
    sort_items(&mut labels);
    sort_items(&mut categories);
    sort_items(&mut branches);
    sort_items(&mut entities);

    data.projects = projects;
    data.languages = languages;
    data.editors = editors;
    data.operating_systems = operating_systems;
    data.machines = machines;
    data.labels = labels;
    data.branches = branches;
    data.entities = entities;
    data.categories = categories;
    data.user_id = user.id.clone();
    Ok(data)
}

fn one_filter_entity(filters: &Filters) -> u8 {
    if Filters::exists(&filters.project) {
        crate::models::SUMMARY_PROJECT
    } else if Filters::exists(&filters.os) {
        crate::models::SUMMARY_OS
    } else if Filters::exists(&filters.language) {
        crate::models::SUMMARY_LANGUAGE
    } else if Filters::exists(&filters.editor) {
        crate::models::SUMMARY_EDITOR
    } else if Filters::exists(&filters.machine) {
        crate::models::SUMMARY_MACHINE
    } else if Filters::exists(&filters.label) {
        crate::models::SUMMARY_LABEL
    } else if Filters::exists(&filters.branch) {
        crate::models::SUMMARY_BRANCH
    } else if Filters::exists(&filters.category) {
        crate::models::SUMMARY_CATEGORY
    } else if Filters::exists(&filters.ai_model) {
        crate::models::SUMMARY_AI_MODEL
    } else {
        crate::models::SUMMARY_PROJECT
    }
}

pub async fn get(
    State(state): State<AppState>,
    AuthUser(user): AuthUser<false>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Summary>, AppError> {
    let get_param = |name: &str| -> Option<&str> {
        params
            .get(name)
            .map(|s| s.as_str())
            .filter(|s| !s.is_empty())
    };

    let tz = UserTz::from_location(user.location_name());
    let start_of_week = user.start_of_week_day();

    let (from, to) = if let Some(interval) = get_param("interval").or_else(|| get_param("start")) {
        resolve_interval(interval, &tz, start_of_week)
    } else {
        let from_raw = get_param("from")
            .ok_or_else(|| AppError::BadRequest("missing or invalid 'from' parameter".into()))?;
        let from = parse_datetime(from_raw, &tz)
            .ok_or_else(|| AppError::BadRequest("missing or invalid 'from' parameter".into()))?;
        let to_raw = get_param("to")
            .ok_or_else(|| AppError::BadRequest("missing or invalid 'to' parameter".into()))?;
        let to = parse_datetime(to_raw, &tz)
            .ok_or_else(|| AppError::BadRequest("missing or invalid 'to' parameter".into()))?;
        (from, to)
    };
    let recompute = get_param("recompute")
        .map(|v| v != "false")
        .unwrap_or(false);

    let mut filters = parse_filters(&params);

    // Load aliases and project labels once (Go AliasService/ProjectLabelService).
    let aliases = state.aliases.get_by_user(&user.id).await?;
    let project_labels = state
        .project_labels
        .get_by_user(&user.id)
        .await
        .unwrap_or_default();
    let all_projects = state
        .heartbeats
        .repo()
        .distinct_projects(&user.id)
        .await
        .unwrap_or_default();

    // Aliased(): resolve label -> projects first (only when no project filter),
    // then expand every filter dimension with reverse aliases.
    if !filters.project_exists() && Filters::exists(&filters.label) {
        let grouped = state
            .project_labels
            .get_by_user_grouped_inverted(&user.id)
            .await
            .unwrap_or_default();
        for l in filters.label.clone() {
            if let Some(rows) = grouped.get(&l) {
                for row in rows {
                    if let Some(pk) = row.project_key.as_deref() {
                        filters.project.push(pk.to_string());
                    }
                }
            }
        }
    }
    expand_filter_aliases(
        &mut filters.project,
        SUMMARY_PROJECT,
        &aliases,
        &all_projects,
    );
    expand_filter_aliases(&mut filters.os, SUMMARY_OS, &aliases, &all_projects);
    expand_filter_aliases(
        &mut filters.language,
        SUMMARY_LANGUAGE,
        &aliases,
        &all_projects,
    );
    expand_filter_aliases(&mut filters.editor, SUMMARY_EDITOR, &aliases, &all_projects);
    expand_filter_aliases(
        &mut filters.machine,
        SUMMARY_MACHINE,
        &aliases,
        &all_projects,
    );
    expand_filter_aliases(&mut filters.branch, SUMMARY_BRANCH, &aliases, &all_projects);
    expand_filter_aliases(
        &mut filters.category,
        SUMMARY_CATEGORY,
        &aliases,
        &all_projects,
    );

    let include_entities = filters.is_project_details();
    let from_ms = from.timestamp_millis();
    let to_ms = to.timestamp_millis();
    let data = if recompute {
        state
            .summaries
            .summarize(from_ms, to_ms, &user, &filters, None)
            .await?
    } else {
        state
            .summaries
            .retrieve(from_ms, to_ms, &user, &filters, None)
            .await?
    };

    let canonical_map = &state.config.app.canonical_language_names;
    let mut projects = apply_aliases(data.projects, SUMMARY_PROJECT, &aliases, canonical_map);
    let mut languages = apply_aliases(data.languages, SUMMARY_LANGUAGE, &aliases, canonical_map);
    let mut editors = apply_aliases(data.editors, SUMMARY_EDITOR, &aliases, canonical_map);
    let mut operating_systems =
        apply_aliases(data.operating_systems, SUMMARY_OS, &aliases, canonical_map);
    let mut machines = apply_aliases(data.machines, SUMMARY_MACHINE, &aliases, canonical_map);
    let mut categories = apply_aliases(data.categories, SUMMARY_CATEGORY, &aliases, canonical_map);
    let mut branches = if include_entities {
        apply_aliases(data.branches, SUMMARY_BRANCH, &aliases, canonical_map)
    } else {
        Vec::new()
    };
    // Go WithResolvedAliases does not resolve aliases for entities/files.
    let mut entities = if include_entities {
        data.entities
    } else {
        Vec::new()
    };
    let mut labels: Vec<SummaryItem>;

    // Aliased(): withProjectLabels -> FillBy(Project, Label) -> FillMissing().
    let project_totals: HashMap<String, i64> =
        projects.iter().map(|p| (p.key.clone(), p.total)).collect();
    let mut label_map: HashMap<String, i64> = HashMap::new();
    for l in &project_labels {
        let project_key = l.project_key.as_deref().unwrap_or("");
        let label = l.label.as_deref().unwrap_or("");
        if let Some(&total) = project_totals.get(project_key) {
            *label_map.entry(label.to_string()).or_insert(0) += total;
        }
    }
    labels = label_map
        .into_iter()
        .filter(|(_, total)| *total > 0)
        .map(|(key, total)| SummaryItem { key, total })
        .collect();

    let project_total: i64 = projects.iter().map(|i| i.total).sum();
    let labels_total: i64 = labels.iter().map(|i| i.total).sum();
    let default_total = project_total - labels_total;
    if default_total > 0 {
        if let Some(existing) = labels.iter_mut().find(|i| i.key == "default") {
            existing.total = default_total;
        } else {
            labels.push(SummaryItem {
                key: "default".to_string(),
                total: default_total,
            });
        }
    }

    fill_missing(
        &mut projects,
        &mut languages,
        &mut editors,
        &mut operating_systems,
        &mut machines,
        &mut labels,
        &mut branches,
        &mut entities,
        &mut categories,
    );

    let (mut branches_out, mut entities_out) = if include_entities {
        (Some(branches), Some(entities))
    } else {
        (None, None)
    };

    sort_items(&mut projects);
    sort_items(&mut languages);
    sort_items(&mut editors);
    sort_items(&mut operating_systems);
    sort_items(&mut machines);
    sort_items(&mut labels);
    sort_items(&mut categories);
    if let Some(b) = branches_out.as_mut() {
        sort_items(b);
    }
    if let Some(e) = entities_out.as_mut() {
        sort_items(e);
    }

    let from_out = tz.fmt_ms(data.from_ms);
    let to_out = tz.fmt_ms(data.to_ms);

    let summary = Summary {
        user_id: user.id.clone(),
        from: from_out,
        to: to_out,
        projects,
        languages,
        editors,
        operating_systems,
        machines,
        labels,
        branches: branches_out,
        entities: entities_out,
        categories,
    };

    Ok(Json(summary))
}
