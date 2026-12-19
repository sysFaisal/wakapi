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

fn resolve_interval(interval: &str) -> Result<(DateTime<Local>, DateTime<Local>), String> {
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
        _ => return Err("not a valid interval".to_string()),
    };
    Ok((from, to))
}

fn key_of(v: &Option<String>) -> String {
    match v.as_deref() {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => "unknown".to_string(),
    }
}

fn add(map: &mut HashMap<String, i64>, key: String, total_ns: i64) {
    *map.entry(key).or_insert(0) += total_ns;
}

fn to_items(map: HashMap<String, i64>) -> Vec<SummaryItem> {
    // Go stores/serializes SummaryItem.Total as seconds (services/summary.go: v / time.Second)
    let mut items: Vec<SummaryItem> = map
        .into_iter()
        .map(|(key, total_ns)| SummaryItem { key, total: total_ns / 1_000_000_000 })
        .collect();
    items.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.key.cmp(&b.key)));
    items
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
        resolve_interval(interval).map_err(AppError::BadRequest)?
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
    let mut projects = HashMap::new();
    let mut languages = HashMap::new();
    let mut editors = HashMap::new();
    let mut operating_systems = HashMap::new();
    let mut machines = HashMap::new();
    let mut categories = HashMap::new();

    let mut prev: Option<&Heartbeat> = None;
    for hb in &heartbeats {
        if let Some(p) = prev {
            let gap = hb.time - p.time;
            if gap > 0 {
                let contrib_ns = gap.min(timeout_ms).saturating_mul(1_000_000);
                add(&mut projects, key_of(&p.project), contrib_ns);
                add(&mut languages, key_of(&p.language), contrib_ns);
                add(&mut editors, key_of(&p.editor), contrib_ns);
                add(&mut operating_systems, key_of(&p.operating_system), contrib_ns);
                add(&mut machines, key_of(&p.machine), contrib_ns);
                add(&mut categories, key_of(&p.category), contrib_ns);
            }
        }
        prev = Some(hb);
    }

    let summary = Summary {
        user_id: user.id.clone(),
        from: from.to_rfc3339_opts(SecondsFormat::AutoSi, true),
        to: to.to_rfc3339_opts(SecondsFormat::AutoSi, true),
        projects: to_items(projects),
        languages: to_items(languages),
        editors: to_items(editors),
        operating_systems: to_items(operating_systems),
        machines: to_items(machines),
        labels: Vec::new(),
        branches: Vec::new(),
        entities: Vec::new(),
        categories: to_items(categories),
    };

    Ok(Json(summary))
}
