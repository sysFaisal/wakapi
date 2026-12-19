use std::collections::HashMap;
use std::str::FromStr;

use axum::extract::{Query, State};
use axum::Json;
use chrono::{
    DateTime, Datelike, Duration, FixedOffset, Local, Months, NaiveDate, NaiveDateTime,
    SecondsFormat, TimeZone, Utc,
};
use chrono_tz::Tz;

use crate::errors::AppError;
use crate::middlewares::authenticate::AuthUser;
use crate::models::{Alias, Heartbeat, Summary, SummaryItem};
use crate::state::AppState;

const SUMMARY_PROJECT: i64 = 0;
const SUMMARY_LANGUAGE: i64 = 1;
const SUMMARY_EDITOR: i64 = 2;
const SUMMARY_OS: i64 = 3;
const SUMMARY_MACHINE: i64 = 4;
const SUMMARY_BRANCH: i64 = 6;
const SUMMARY_CATEGORY: i64 = 8;

#[derive(Clone, Copy)]
enum UserTz {
    Named(Tz),
    Local,
}

impl UserTz {
    fn from_location(loc: &str) -> Self {
        if loc.is_empty() || loc == "Local" {
            return UserTz::Local;
        }
        match Tz::from_str(loc) {
            Ok(tz) => UserTz::Named(tz),
            Err(_) => UserTz::Local,
        }
    }

    fn from_local(&self, naive: NaiveDateTime) -> Option<DateTime<FixedOffset>> {
        match self {
            UserTz::Named(tz) => tz
                .from_local_datetime(&naive)
                .earliest()
                .map(|d| d.fixed_offset()),
            UserTz::Local => Local
                .from_local_datetime(&naive)
                .earliest()
                .map(|d| d.fixed_offset()),
        }
    }

    fn midnight(&self, date: NaiveDate) -> DateTime<FixedOffset> {
        let naive = date.and_hms_opt(0, 0, 0).unwrap();
        self.from_local(naive).unwrap_or_else(|| {
            DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc).fixed_offset()
        })
    }

    fn to_local(&self, utc: DateTime<Utc>) -> DateTime<FixedOffset> {
        match self {
            UserTz::Named(tz) => utc.with_timezone(tz).fixed_offset(),
            UserTz::Local => utc.with_timezone(&Local).fixed_offset(),
        }
    }

    fn now_local(&self) -> DateTime<FixedOffset> {
        self.to_local(Utc::now())
    }

    fn date_of(&self, ms: i64) -> Option<NaiveDate> {
        DateTime::<Utc>::from_timestamp_millis(ms).map(|d| match self {
            UserTz::Named(tz) => d.with_timezone(tz).date_naive(),
            UserTz::Local => d.with_timezone(&Local).date_naive(),
        })
    }

    fn fmt_ms(&self, ms: i64) -> String {
        DateTime::<Utc>::from_timestamp_millis(ms)
            .map(|d| self.to_local(d).to_rfc3339_opts(SecondsFormat::AutoSi, true))
            .unwrap_or_default()
    }

    fn fmt_dt(&self, dt: DateTime<FixedOffset>) -> String {
        self.to_local(dt.with_timezone(&Utc))
            .to_rfc3339_opts(SecondsFormat::AutoSi, true)
    }
}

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

fn key_of_str(v: &str) -> String {
    if v.is_empty() {
        "unknown".to_string()
    } else {
        v.to_string()
    }
}

fn add(map: &mut HashMap<String, i64>, key: String, total_ms: i64) {
    *map.entry(key).or_insert(0) += total_ms;
}

fn sort_items(items: &mut [SummaryItem]) {
    items.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.key.cmp(&b.key)));
}

fn to_items(map: HashMap<String, i64>) -> Vec<SummaryItem> {
    // Go aggregateBy stores SummaryItem.Total as duration seconds (v / time.Second)
    let mut items: Vec<SummaryItem> = map
        .into_iter()
        .map(|(key, total_ms)| SummaryItem {
            key,
            total: total_ms / 1000,
        })
        .collect();
    sort_items(&mut items);
    items
}

fn extension_of(entity: &str) -> String {
    let filename = entity.rsplit(['/', '\\']).next().unwrap_or(entity);
    let parts: Vec<&str> = filename.split('.').collect();
    if parts.len() > 1 {
        let start = (parts.len() as isize - 2).max(1) as usize;
        parts[start..].join(".")
    } else {
        String::new()
    }
}

#[derive(Clone, PartialEq, Eq)]
struct GroupKey {
    project: String,
    language: String,
    editor: String,
    operating_system: String,
    machine: String,
    category: String,
    ai_model: String,
    branch: String,
    extension: String,
    entity: String,
}

struct DurationGroup {
    time_ms: i64,
    duration_ms: i64,
    key: GroupKey,
    /// Language after Duration.Augmented (raw language stays in `key` for grouping).
    language: String,
}

fn opt(v: &Option<String>) -> String {
    v.clone().unwrap_or_default()
}

fn group_key(hb: &Heartbeat, include_entities: bool) -> GroupKey {
    GroupKey {
        project: opt(&hb.project),
        language: opt(&hb.language),
        editor: opt(&hb.editor),
        operating_system: opt(&hb.operating_system),
        machine: opt(&hb.machine),
        category: opt(&hb.category),
        ai_model: opt(&hb.ai_model),
        branch: opt(&hb.branch),
        extension: extension_of(&hb.entity),
        entity: if include_entities {
            hb.entity.clone()
        } else {
            String::new()
        },
    }
}

/// Mirrors Go DurationService.getLive aggregation (grouping, timeout, same-day in user TZ).
fn compute_durations(
    heartbeats: &[Heartbeat],
    timeout_ms: i64,
    tz: &UserTz,
    include_entities: bool,
) -> Vec<DurationGroup> {
    let mut groups: Vec<DurationGroup> = Vec::new();
    let mut latest_idx: Option<usize> = None;

    for hb in heartbeats {
        // models.ExcludeFromDurations: type=app AND category="ai coding"
        if hb.r#type.as_deref() == Some("app") && hb.category.as_deref() == Some("ai coding") {
            continue;
        }
        let key = group_key(hb, include_entities);
        match latest_idx {
            None => {
                let language = key.language.clone();
                groups.push(DurationGroup {
                    time_ms: hb.time,
                    duration_ms: 0,
                    key,
                    language,
                });
                latest_idx = Some(0);
            }
            Some(li) => {
                let prev_time = groups[li].time_ms + groups[li].duration_ms;
                let same_day = tz.date_of(hb.time) == tz.date_of(groups[li].time_ms);
                let dur = if same_day { hb.time - prev_time } else { 0 };
                let contribution = if dur < timeout_ms { dur } else { 0 };
                groups[li].duration_ms += contribution;
                if dur >= timeout_ms || groups[li].key != key || !same_day {
                    let language = key.language.clone();
                    groups.push(DurationGroup {
                        time_ms: hb.time,
                        duration_ms: 0,
                        key,
                        language,
                    });
                    latest_idx = Some(groups.len() - 1);
                }
            }
        }
    }
    groups
}

/// Mirrors Go models.Duration.Augmented: longest matching extension wins.
fn augment_languages(groups: &mut [DurationGroup], mappings: &HashMap<String, String>) {
    for g in groups {
        let haystack = format!(".{}", g.key.extension);
        let mut max_prec: i64 = -1;
        for (ending, target) in mappings {
            let suffix = format!(".{}", ending);
            if haystack.ends_with(&suffix) {
                let prec = ending.matches('.').count() as i64;
                if prec > max_prec {
                    g.language = target.clone();
                    max_prec = prec;
                }
            }
        }
    }
}

#[derive(Default, Clone)]
struct Filters {
    project: Vec<String>,
    os: Vec<String>,
    language: Vec<String>,
    editor: Vec<String>,
    machine: Vec<String>,
    label: Vec<String>,
    branch: Vec<String>,
    category: Vec<String>,
}

impl Filters {
    fn exists(list: &[String]) -> bool {
        !list.is_empty() && list[0] != ""
    }

    fn project_exists(&self) -> bool {
        Self::exists(&self.project)
    }

    /// Go Filters.IsProjectDetails (SelectFilteredOnly is always false for API summary).
    fn is_project_details(&self) -> bool {
        self.project_exists()
    }

    fn matches(list: &[String], value: &str) -> bool {
        list.is_empty()
            || list
                .iter()
                .any(|s| s == value || (s == "-" && value.is_empty()))
    }

    /// Go Filters.MatchDuration (branch/entity/label are not checked there).
    fn match_duration(&self, d: &DurationGroup) -> bool {
        Self::matches(&self.project, &d.key.project)
            && Self::matches(&self.os, &d.key.operating_system)
            && Self::matches(&self.language, &d.language)
            && Self::matches(&self.editor, &d.key.editor)
            && Self::matches(&self.machine, &d.key.machine)
            && Self::matches(&self.category, &d.key.category)
    }
}

fn parse_filters(params: &HashMap<String, String>) -> Filters {
    let get = |name: &str| -> Option<String> {
        params
            .get(name)
            .filter(|s| !s.is_empty())
            .cloned()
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

    let (from, to) = if let Some(interval) = get_param("interval") {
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

    // Go DurationService always aggregates from all heartbeats first, then filters
    // the resulting durations (avoids false gaps when filtering by project etc.).
    let heartbeats = state
        .heartbeats
        .repo()
        .find_all_in_range(
            &user.id,
            from.timestamp_millis(),
            to.timestamp_millis(),
        )
        .await?;

    let timeout_ms = user.heartbeats_timeout_ms();
    let mut groups = compute_durations(&heartbeats, timeout_ms, &tz, include_entities);

    // Language mappings: server custom_languages overridden by user mappings.
    let language_mappings = state
        .language_mappings
        .resolve_by_user(&user.id)
        .await
        .unwrap_or_default();
    augment_languages(&mut groups, &language_mappings);

    // DurationService.filter: MatchDuration + ExcludeUnknownProjects.
    let filtered_groups: Vec<&DurationGroup> = groups
        .iter()
        .filter(|g| filters.match_duration(g))
        .filter(|g| !(user.exclude_unknown_projects() && g.key.project.is_empty()))
        .collect();

    let mut projects = HashMap::new();
    let mut languages = HashMap::new();
    let mut editors = HashMap::new();
    let mut operating_systems = HashMap::new();
    let mut machines = HashMap::new();
    let mut categories = HashMap::new();
    let mut branches_map = HashMap::new();
    let mut entities_map = HashMap::new();

    for g in &filtered_groups {
        let d = g.duration_ms;
        add(&mut projects, key_of_str(&g.key.project), d);
        add(&mut languages, key_of_str(&g.language), d);
        add(&mut editors, key_of_str(&g.key.editor), d);
        add(&mut operating_systems, key_of_str(&g.key.operating_system), d);
        add(&mut machines, key_of_str(&g.key.machine), d);
        add(&mut categories, key_of_str(&g.key.category), d);
        if include_entities {
            add(&mut branches_map, key_of_str(&g.key.branch), d);
            add(&mut entities_map, key_of_str(&g.key.entity), d);
        }
    }

    let canonical_map = &state.config.app.canonical_language_names;
    let mut projects = apply_aliases(
        to_items(projects),
        SUMMARY_PROJECT,
        &aliases,
        canonical_map,
    );
    let mut languages = apply_aliases(
        to_items(languages),
        SUMMARY_LANGUAGE,
        &aliases,
        canonical_map,
    );
    let mut editors = apply_aliases(
        to_items(editors),
        SUMMARY_EDITOR,
        &aliases,
        canonical_map,
    );
    let mut operating_systems = apply_aliases(
        to_items(operating_systems),
        SUMMARY_OS,
        &aliases,
        canonical_map,
    );
    let mut machines = apply_aliases(
        to_items(machines),
        SUMMARY_MACHINE,
        &aliases,
        canonical_map,
    );
    let mut categories = apply_aliases(
        to_items(categories),
        SUMMARY_CATEGORY,
        &aliases,
        canonical_map,
    );
    let mut branches = if include_entities {
        apply_aliases(
            to_items(branches_map),
            SUMMARY_BRANCH,
            &aliases,
            canonical_map,
        )
    } else {
        Vec::new()
    };
    // Go WithResolvedAliases does not resolve aliases for entities/files.
    let mut entities = if include_entities {
        to_items(entities_map)
    } else {
        Vec::new()
    };
    let mut labels: Vec<SummaryItem> = Vec::new();

    // Go Summary.TotalTime() (before labels/fill), used by Retrieve.
    let sum = |items: &Vec<SummaryItem>| -> i64 { items.iter().map(|i| i.total).sum() };
    let raw_total_seconds = [
        &projects,
        &languages,
        &editors,
        &operating_systems,
        &machines,
        &labels,
        &categories,
    ]
    .into_iter()
    .map(sum)
    .find(|&t| t != 0)
    .unwrap_or(0);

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

    let (from_out, to_out) = if !filtered_groups.is_empty() {
        let first = filtered_groups.first().unwrap().time_ms;
        let last = filtered_groups.last().unwrap().time_ms;
        if !recompute && raw_total_seconds == 0 {
            (tz.fmt_dt(from), tz.fmt_dt(to))
        } else {
            (tz.fmt_ms(first), tz.fmt_ms(last))
        }
    } else {
        (tz.fmt_dt(from), tz.fmt_dt(to))
    };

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
