use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::Json;
use chrono::{
    DateTime, Datelike, Duration, FixedOffset, Months, NaiveDate, NaiveDateTime, Utc,
};

use crate::errors::AppError;
use crate::middlewares::authenticate::AuthUser;
use crate::models::{Alias, Filters, Summary, SummaryItem};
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
fn parse_datetime(s: &str, tz: &UserTz) -> Option<DateTime<FixedOffset>> {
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

fn sub_days(tz: &UserTz, now: DateTime<FixedOffset>, days: i64) -> DateTime<FixedOffset> {
    let naive = now.naive_local() - Duration::days(days);
    tz.from_local(naive).unwrap_or_else(|| now - Duration::days(days))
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
    items.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.key.cmp(&b.key)));
}

fn parse_filters(params: &HashMap<String, String>) -> Filters {
    let get = |name: &str| -> Option<String> {
        params.get(name).filter(|s| !s.is_empty()).cloned()
    };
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
pub fn resolve_interval_ms(
    canonical_key: &str,
    tz: &UserTz,
    start_of_week: i64,
) -> (i64, i64) {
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
    expand_filter_aliases(&mut filters.project, SUMMARY_PROJECT, &aliases, &all_projects);
    expand_filter_aliases(&mut filters.os, SUMMARY_OS, &aliases, &all_projects);
    expand_filter_aliases(&mut filters.language, SUMMARY_LANGUAGE, &aliases, &all_projects);
    expand_filter_aliases(&mut filters.editor, SUMMARY_EDITOR, &aliases, &all_projects);
    expand_filter_aliases(&mut filters.machine, SUMMARY_MACHINE, &aliases, &all_projects);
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
    let project_totals: HashMap<String, i64> = projects
        .iter()
        .map(|p| (p.key.clone(), p.total))
        .collect();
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
    expand_filter_aliases(&mut filters.project, SUMMARY_PROJECT, &aliases, &all_projects);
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
    let mut projects = apply_aliases(
        data.projects,
        SUMMARY_PROJECT,
        &aliases,
        canonical_map,
    );
    let mut languages = apply_aliases(
        data.languages,
        SUMMARY_LANGUAGE,
        &aliases,
        canonical_map,
    );
    let mut editors = apply_aliases(
        data.editors,
        SUMMARY_EDITOR,
        &aliases,
        canonical_map,
    );
    let mut operating_systems = apply_aliases(
        data.operating_systems,
        SUMMARY_OS,
        &aliases,
        canonical_map,
    );
    let mut machines = apply_aliases(
        data.machines,
        SUMMARY_MACHINE,
        &aliases,
        canonical_map,
    );
    let mut categories = apply_aliases(
        data.categories,
        SUMMARY_CATEGORY,
        &aliases,
        canonical_map,
    );
    let mut branches = if include_entities {
        apply_aliases(
            data.branches,
            SUMMARY_BRANCH,
            &aliases,
            canonical_map,
        )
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
    let project_totals: HashMap<String, i64> = projects
        .iter()
        .map(|p| (p.key.clone(), p.total))
        .collect();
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
