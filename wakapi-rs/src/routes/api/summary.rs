use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::Json;
use chrono::{
    DateTime, Datelike, Days, Local, Months, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone,
    Utc,
};

use crate::errors::AppError;
use crate::middlewares::authenticate::AuthUser;
use crate::models::{Heartbeat, Summary, SummaryItem};
use crate::state::AppState;

fn local_midnight(date: NaiveDate) -> DateTime<Local> {
    let naive = date.and_hms_opt(0, 0, 0).unwrap();
    Local.from_local_datetime(&naive).earliest().unwrap()
}

fn zero_time() -> DateTime<Local> {
    let naive = NaiveDate::from_ymd_opt(1, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc).with_timezone(&Local)
}

fn parse_datetime(s: &str) -> Option<DateTime<Local>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Local));
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S") {
        return Local.from_local_datetime(&naive).earliest();
    }
    if let Ok(date) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(local_midnight(date));
    }
    None
}

/// Mirrors Go helpers.ResolveIntervalRawTZ + ParseSummaryParams (which ignores
/// the interval parse error and proceeds with zero from/to).
fn resolve_interval(interval: &str) -> (DateTime<Local>, DateTime<Local>) {
    let now = Local::now();
    let today_date = now.date_naive();
    let begin_today = local_midnight(today_date);
    let begin_week = local_midnight(
        today_date - chrono::Duration::days(today_date.weekday().num_days_from_monday() as i64),
    );
    let begin_month = local_midnight(
        NaiveDate::from_ymd_opt(today_date.year(), today_date.month(), 1).unwrap(),
    );
    let begin_year =
        local_midnight(NaiveDate::from_ymd_opt(today_date.year(), 1, 1).unwrap());

    let (from, to) = match interval {
        "today" => (begin_today, now),
        "yesterday" | "day" => (begin_today - chrono::Duration::days(1), begin_today),
        "24_hours" | "last_24_hours" | "last_day" => (now - chrono::Duration::hours(24), now),
        "week" => (begin_week, now),
        "last_week" => (begin_week - chrono::Duration::days(7), begin_week),
        "month" => (begin_month, now),
        "last_month" => (begin_month.checked_sub_months(Months::new(1)).unwrap(), begin_month),
        "year" => (begin_year, now),
        "7_days" | "last_7_days" => (now.checked_sub_days(Days::new(7)).unwrap(), now),
        "14_days" | "last_14_days" => (now.checked_sub_days(Days::new(14)).unwrap(), now),
        "30_days" | "last_30_days" => (now.checked_sub_days(Days::new(30)).unwrap(), now),
        "6_months" | "last_6_months" => (now.checked_sub_months(Months::new(6)).unwrap(), now),
        "12_months" | "last_12_months" | "last_year" => {
            (now.checked_sub_months(Months::new(12)).unwrap(), now)
        }
        "any" | "all_time" => (
            DateTime::<Utc>::from_timestamp(0, 0)
                .unwrap()
                .with_timezone(&Local),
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
}

struct DurationGroup {
    time_ms: i64,
    duration_ms: i64,
    key: GroupKey,
}

fn opt(v: &Option<String>) -> String {
    v.clone().unwrap_or_default()
}

fn group_key(hb: &Heartbeat) -> GroupKey {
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
    }
}

fn local_day(ms: i64) -> Option<NaiveDate> {
    DateTime::<Utc>::from_timestamp_millis(ms).map(|d| d.with_timezone(&Local).date_naive())
}

fn fmt_ms(ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms)
        .unwrap()
        .with_timezone(&Local)
        .to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

/// Mirrors Go DurationService.getLive aggregation (grouping, timeout, same-day).
fn compute_durations(heartbeats: &[Heartbeat], timeout_ms: i64) -> Vec<DurationGroup> {
    let mut groups: Vec<DurationGroup> = Vec::new();
    let mut latest_idx: Option<usize> = None;

    for hb in heartbeats {
        // models.ExcludeFromDurations: type=app AND category="ai coding"
        if hb.r#type.as_deref() == Some("app") && hb.category.as_deref() == Some("ai coding") {
            continue;
        }
        let key = group_key(hb);
        match latest_idx {
            None => {
                groups.push(DurationGroup {
                    time_ms: hb.time,
                    duration_ms: 0,
                    key,
                });
                latest_idx = Some(0);
            }
            Some(li) => {
                let prev_time = groups[li].time_ms + groups[li].duration_ms;
                let same_day = local_day(hb.time) == local_day(prev_time);
                let dur = if same_day { hb.time - prev_time } else { 0 };
                let contribution = if dur < timeout_ms { dur } else { 0 };
                groups[li].duration_ms += contribution;
                if dur >= timeout_ms || groups[li].key != key || !same_day {
                    groups.push(DurationGroup {
                        time_ms: hb.time,
                        duration_ms: 0,
                        key,
                    });
                    latest_idx = Some(groups.len() - 1);
                }
            }
        }
    }
    groups
}

fn fill_missing(
    projects: &mut Vec<SummaryItem>,
    languages: &mut Vec<SummaryItem>,
    editors: &mut Vec<SummaryItem>,
    operating_systems: &mut Vec<SummaryItem>,
    machines: &mut Vec<SummaryItem>,
    labels: &mut Vec<SummaryItem>,
    categories: &mut Vec<SummaryItem>,
) {
    let all_empty = projects.is_empty()
        && languages.is_empty()
        && editors.is_empty()
        && operating_systems.is_empty()
        && machines.is_empty()
        && labels.is_empty()
        && categories.is_empty();
    if all_empty {
        return;
    }
    let sum = |items: &Vec<SummaryItem>| -> i64 { items.iter().map(|i| i.total).sum() };
    let present_total = [
        &*projects,
        &*languages,
        &*editors,
        &*operating_systems,
        &*machines,
        &*labels,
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

    let (from, to) = if let Some(interval) = get_param("interval") {
        resolve_interval(interval)
    } else {
        let from_raw = get_param("from")
            .ok_or_else(|| AppError::BadRequest("missing or invalid 'from' parameter".into()))?;
        let from = parse_datetime(from_raw)
            .ok_or_else(|| AppError::BadRequest("missing or invalid 'from' parameter".into()))?;
        let to_raw = get_param("to")
            .ok_or_else(|| AppError::BadRequest("missing or invalid 'to' parameter".into()))?;
        let to = parse_datetime(to_raw)
            .ok_or_else(|| AppError::BadRequest("missing or invalid 'to' parameter".into()))?;
        (from, to)
    };
    let recompute = get_param("recompute")
        .map(|v| v != "false")
        .unwrap_or(false);

    let heartbeats = state
        .heartbeats
        .repo()
        .find_in_range(
            &user.id,
            from.timestamp_millis(),
            to.timestamp_millis(),
            get_param("project"),
            get_param("language"),
            get_param("editor"),
            get_param("operating_system"),
            get_param("machine"),
        )
        .await?;

    let timeout_ms = user.heartbeats_timeout_ms();
    let groups = compute_durations(&heartbeats, timeout_ms);

    let mut projects = HashMap::new();
    let mut languages = HashMap::new();
    let mut editors = HashMap::new();
    let mut operating_systems = HashMap::new();
    let mut machines = HashMap::new();
    let mut categories = HashMap::new();

    for g in &groups {
        let d = g.duration_ms;
        add(&mut projects, key_of_str(&g.key.project), d);
        add(&mut languages, key_of_str(&g.key.language), d);
        add(&mut editors, key_of_str(&g.key.editor), d);
        add(&mut operating_systems, key_of_str(&g.key.operating_system), d);
        add(&mut machines, key_of_str(&g.key.machine), d);
        add(&mut categories, key_of_str(&g.key.category), d);
    }

    // Go WithResolvedAliases(): CanonicalName for languages/editors/os/ai models
    // (capitalize first rune, lower-case rest; language uses canonical map).
    let canonicalize = |map: &mut HashMap<String, i64>, f: &dyn Fn(&str) -> String| {
        let old = std::mem::take(map);
        for (k, v) in old {
            *map.entry(f(&k)).or_insert(0) += v;
        }
    };
    let lang_map = &state.config.app.canonical_language_names;
    canonicalize(&mut languages, &|k| {
        crate::utils::canonical_language(k, lang_map)
    });
    canonicalize(&mut editors, &crate::utils::capitalize_go);
    canonicalize(&mut operating_systems, &crate::utils::capitalize_go);

    let mut projects = to_items(projects);
    let mut languages = to_items(languages);
    let mut editors = to_items(editors);
    let mut operating_systems = to_items(operating_systems);
    let mut machines = to_items(machines);
    let mut categories = to_items(categories);
    let mut labels: Vec<SummaryItem> = Vec::new();

    // Go Summary.TotalTime() (before FillBy/FillMissing), used by Retrieve.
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

    // Aliased(): withProjectLabels (no project_labels rows) then
    // FillBy(Project, Label) then FillMissing().
    let project_total: i64 = projects.iter().map(|i| i.total).sum();
    if project_total > 0 {
        labels.push(SummaryItem {
            key: "default".to_string(),
            total: project_total,
        });
    }
    fill_missing(
        &mut projects,
        &mut languages,
        &mut editors,
        &mut operating_systems,
        &mut machines,
        &mut labels,
        &mut categories,
    );

    sort_items(&mut projects);
    sort_items(&mut languages);
    sort_items(&mut editors);
    sort_items(&mut operating_systems);
    sort_items(&mut machines);
    sort_items(&mut labels);
    sort_items(&mut categories);

    let (from_out, to_out) = if !groups.is_empty() {
        let first = groups.first().unwrap().time_ms;
        let last = groups.last().unwrap().time_ms;
        let (f, t) = if !recompute && raw_total_seconds == 0 {
            (
                from.to_rfc3339_opts(SecondsFormat::AutoSi, true),
                to.to_rfc3339_opts(SecondsFormat::AutoSi, true),
            )
        } else {
            (fmt_ms(first), fmt_ms(last))
        };
        (f, t)
    } else {
        (
            from.to_rfc3339_opts(SecondsFormat::AutoSi, true),
            to.to_rfc3339_opts(SecondsFormat::AutoSi, true),
        )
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
        branches: None,
        entities: None,
        categories,
    };

    Ok(Json(summary))
}
