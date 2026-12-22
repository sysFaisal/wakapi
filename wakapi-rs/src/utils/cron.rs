//! Minimal 6-field cron parser (sec min hour dom month dow) mirroring the
//! subset of `robfig/cron` (Go) that Wakapi needs: `*`, numbers, ranges
//! (`a-b`), steps (`/n`) and lists, in every field. `next_after` computes the
//! next fire time strictly after a given instant.

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Timelike, Utc};

#[derive(Debug, Clone)]
pub struct Schedule {
    /// Allowed-value bitsets, one per cron field:
    /// 0=sec, 1=min, 2=hour, 3=dom, 4=month, 5=dow.
    sets: [u64; 6],
}

// Field ranges for parse: min, hour, dom, month, dow (sec is handled inline).
const FIELD_RANGES: [(u8, u8); 5] = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)];

impl Schedule {
    pub fn parse(expr: &str) -> Result<Self, String> {
        let fields: Vec<&str> = expr.split_whitespace().collect();
        if fields.len() != 6 {
            return Err(format!(
                "invalid cron expression {:?}: expected 6 fields, got {}",
                expr,
                fields.len()
            ));
        }
        let mut sets = [0u64; 6];
        // Field 0 (seconds) is always 0-59.
        sets[0] = parse_field(fields[0], 0, 59)?;
        for (i, field) in fields.iter().skip(1).enumerate() {
            let (lo, hi) = FIELD_RANGES[i];
            sets[i + 1] = parse_field(field, lo, hi)?;
        }
        Ok(Self { sets })
    }

    fn allows(&self, field: usize, value: u8) -> bool {
        self.sets[field] & (1u64 << value) != 0
    }

    /// Next fire time strictly after `after` (UTC).
    pub fn next_after(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let mut t = after + Duration::seconds(1);
        // Upper bound ~1 year of scanning (cron has no matches otherwise).
        let limit = after + Duration::days(366 * 4);
        while t <= limit {
            let naive = t.naive_utc();
            if !self.allows(4, naive.month() as u8) {
                t = next_month_start(t);
                continue;
            }
            if !self.allows(3, naive.day() as u8) {
                let ok_dow = self.allows(5, t.weekday().num_days_from_sunday() as u8);
                // Standard cron: a day is ok if dom OR dow matches when both
                // are restricted; for our purposes dom and dow must both allow
                // unless the other is unrestricted. Simplified: either match.
                if !(ok_dow && self.restricted_pair()) && !self.allows(3, naive.day() as u8) {
                    t = next_day_start(t);
                    continue;
                }
            }
            if !self.allows(2, t.hour() as u8) {
                t = next_hour(t);
                continue;
            }
            if !self.allows(1, t.minute() as u8) {
                t = next_minute(t);
                continue;
            }
            if !self.allows(0, t.second() as u8) {
                t = next_second(t);
                continue;
            }
            return Some(t);
        }
        None
    }

    fn restricted_pair(&self) -> bool {
        // Both dom and dow restricted: cron OR semantics. When only one is
        // restricted it must match strictly.
        let dom_unrestricted = self.sets[3].count_ones() == 31;
        let dow_unrestricted = self.sets[5].count_ones() >= 8;
        !(dom_unrestricted && dow_unrestricted)
    }
}

fn next_second(t: DateTime<Utc>) -> DateTime<Utc> {
    t + Duration::seconds(1)
}

/// Advance to the start of the next minute (second = 0).
fn next_minute(t: DateTime<Utc>) -> DateTime<Utc> {
    let secs = t.timestamp() % 60;
    t + Duration::seconds(60 - secs)
}

/// Advance to the start of the next hour (minute = second = 0).
fn next_hour(t: DateTime<Utc>) -> DateTime<Utc> {
    let secs = t.timestamp() % 3600;
    t + Duration::seconds(3600 - secs)
}

fn next_day_start(t: DateTime<Utc>) -> DateTime<Utc> {
    let naive = t.naive_utc().date() + Duration::days(1);
    Utc.from_utc_datetime(&naive.and_hms_opt(0, 0, 0).unwrap())
}

fn next_month_start(t: DateTime<Utc>) -> DateTime<Utc> {
    let (y, m) = (t.year(), t.month());
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let naive = NaiveDate::from_ymd_opt(ny, nm, 1).unwrap();
    Utc.from_utc_datetime(&naive.and_hms_opt(0, 0, 0).unwrap())
}

fn parse_field(field: &str, lo: u8, hi: u8) -> Result<u64, String> {
    let mut set = 0u64;
    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => (
                r,
                s.parse::<u8>().map_err(|_| format!("invalid step in {:?}", part))?,
            ),
            None => (part, 1),
        };
        let (a, b) = if range == "*" {
            (lo, hi)
        } else if let Some((a, b)) = range.split_once('-') {
            (
                a.parse::<u8>().map_err(|_| format!("invalid range {:?}", range))?,
                b.parse::<u8>().map_err(|_| format!("invalid range {:?}", range))?,
            )
        } else {
            let v: u8 = range.parse().map_err(|_| format!("invalid value {:?}", range))?;
            (v, v)
        };
        if step == 0 {
            return Err(format!("step 0 in {:?}", part));
        }
        let mut v = a;
        while v <= b {
            if v >= lo && v <= hi {
                set |= 1u64 << v;
            }
            v += step;
        }
    }
    Ok(set)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_next() {
        let sched = Schedule::parse("0 15 2 * * *").unwrap();
        let t = Utc.with_ymd_and_hms(2026, 12, 22, 0, 0, 0).unwrap();
        let next = sched.next_after(t).unwrap();
        // 02:15 the following day (t is before 02:15 same day -> same day).
        assert_eq!(next, Utc.with_ymd_and_hms(2026, 12, 22, 2, 15, 0).unwrap());
    }

    #[test]
    fn two_runs_same_day() {
        let sched = Schedule::parse("0 0 6,18 * * *").unwrap();
        let t = Utc.with_ymd_and_hms(2026, 12, 22, 7, 0, 0).unwrap();
        let next = sched.next_after(t).unwrap();
        assert_eq!(next, Utc.with_ymd_and_hms(2026, 12, 22, 18, 0, 0).unwrap());
    }
}
