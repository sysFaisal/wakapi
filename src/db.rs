//! Multi-dialect database layer. sqlx's `Any` driver does not rewrite `?`
//! placeholders for Postgres, and MySQL spells `INSERT OR IGNORE` /
//! UPSERT differently — every query goes through [`q`] which rewrites the
//! source SQL for the active dialect. The dialect is fixed at startup by
//! [`set_dialect`].

use std::borrow::Cow;
use std::sync::OnceLock;

use sqlx::any::AnyArguments;
use sqlx::query::Query;
use sqlx::query::{QueryAs, QueryScalar};
use sqlx::Row;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Sqlite,
    Postgres,
    Mysql,
}

impl Dialect {
    pub fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "sqlite3" => Ok(Dialect::Sqlite),
            "postgres" => Ok(Dialect::Postgres),
            "mysql" => Ok(Dialect::Mysql),
            other => Err(format!(
                "unsupported db.dialect {:?} (sqlite3, postgres, mysql)",
                other
            )),
        }
    }
}

static DIALECT: OnceLock<Dialect> = OnceLock::new();

/// Fix the active dialect; call once during startup before any query.
pub fn set_dialect(d: Dialect) {
    let _ = DIALECT.set(d);
}

pub fn dialect() -> Dialect {
    DIALECT.get().copied().unwrap_or(Dialect::Sqlite)
}

/// Rewrite `sql` for the active dialect:
/// - Postgres: `?` placeholders become `$1..$n`; SQLite's
///   `INSERT OR IGNORE INTO` becomes `INSERT ... ON CONFLICT DO NOTHING`.
/// - MySQL: `INSERT OR IGNORE INTO` becomes `INSERT IGNORE INTO`, the
///   SQLite/Postgres upsert clause becomes `ON DUPLICATE KEY UPDATE`, and
///   ANSI double-quoted identifiers become MySQL backticks (our SQL never
///   uses double-quoted string literals, only quoted identifiers).
pub fn q(sql: impl Into<String>) -> Cow<'static, str> {
    let sql: String = sql.into();
    match dialect() {
        Dialect::Postgres => {
            let mut out = String::with_capacity(sql.len() + 8);
            let mut idx = 0;
            for ch in sql.chars() {
                if ch == '?' {
                    idx += 1;
                    out.push_str(&format!("${idx}"));
                } else {
                    out.push(ch);
                }
            }
            // INSERT OR IGNORE -> ON CONFLICT DO NOTHING (single statement,
            // placeholders only — no trailing semicolon in our SQL).
            let had_ignore = sql.contains("INSERT OR IGNORE INTO");
            let mut out = out.replace("INSERT OR IGNORE INTO", "INSERT INTO");
            if had_ignore {
                out.push_str(" ON CONFLICT DO NOTHING");
            }
            Cow::Owned(out)
        }
        Dialect::Mysql => {
            let mut out = sql.replace("INSERT OR IGNORE INTO", "INSERT IGNORE INTO");
            out = out.replace(
                "ON CONFLICT(\"key\") DO UPDATE SET \"value\" = excluded.\"value\"",
                "ON DUPLICATE KEY UPDATE `value` = VALUES(`value`)",
            );
            Cow::Owned(out.replace('"', "`"))
        }
        Dialect::Sqlite => Cow::Owned(sql),
    }
}

/// sqlx::query with dialect rewriting. SQL strings are rewritten into an
/// owned Cow so they can borrow 'static (AssertSqlSafe equivalent).
pub fn query<S: AsRef<str>>(sql: S) -> Query<'static, sqlx::Any, AnyArguments> {
    sqlx::query(sqlx::AssertSqlSafe(q(sql.as_ref().to_string())))
}

pub fn query_as<O, S: AsRef<str>>(sql: S) -> QueryAs<'static, sqlx::Any, O, AnyArguments>
where
    O: for<'r> sqlx::FromRow<'r, sqlx::any::AnyRow>,
{
    sqlx::query_as(sqlx::AssertSqlSafe(q(sql.as_ref().to_string())))
}

pub fn query_scalar<T, S: AsRef<str>>(sql: S) -> QueryScalar<'static, sqlx::Any, T, AnyArguments>
where
    T: for<'r> sqlx::types::Type<sqlx::Any> + for<'r> sqlx::decode::Decode<'r, sqlx::Any>,
{
    sqlx::query_scalar(sqlx::AssertSqlSafe(q(sql.as_ref().to_string())))
}

/// Build the sqlx connection URL for the configured dialect.
pub fn connect_url(cfg: &crate::config::Config) -> String {
    match Dialect::from_str(&cfg.db.dialect).unwrap_or(Dialect::Sqlite) {
        Dialect::Sqlite => {
            // mode=rwc creates the file when missing.
            format!("sqlite://{}?mode=rwc", cfg.db.name)
        }
        Dialect::Postgres => {
            // db.name carries the full DSN: postgres://user:pass@host:port/dbname
            cfg.db.name.clone()
        }
        Dialect::Mysql => cfg.db.name.clone(),
    }
}

/// AssertSqlSafe-style entry: SQL built with format! at runtime.
pub fn qf(sql: String) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(sql)
}

/// Decode a boolean column across dialects: Postgres returns a native BOOL,
/// SQLite and MySQL return integers (0/1).
pub fn row_bool(row: &sqlx::any::AnyRow, col: &str) -> Result<bool, sqlx::Error> {
    row.try_get::<bool, _>(col)
        .or_else(|_| row.try_get::<i64, _>(col).map(|v| v != 0))
        .or_else(|_| row.try_get::<i32, _>(col).map(|v| v != 0))
        .or_else(|_| row.try_get::<i16, _>(col).map(|v| v != 0))
}

/// Decode an optional boolean column across dialects.
pub fn row_opt_bool(row: &sqlx::any::AnyRow, col: &str) -> Result<Option<bool>, sqlx::Error> {
    row.try_get::<Option<bool>, _>(col).or_else(|_| {
        let opt: Option<i64> = row
            .try_get::<Option<i64>, _>(col)
            .or_else(|_| row.try_get::<Option<i32>, _>(col).map(|o| o.map(i64::from)))
            .or_else(|_| row.try_get::<Option<i16>, _>(col).map(|o| o.map(i64::from)))?;
        Ok(opt.map(|v| v != 0))
    })
}

/// Decode an optional epoch-ms timestamp that may be stored as an integer or
/// as a Go GORM datetime string (e.g. "2026-08-15 13:21:26.9+00:00").
pub fn row_opt_ts_ms(row: &sqlx::any::AnyRow, col: &str) -> Result<Option<i64>, sqlx::Error> {
    if let Ok(v) = row.try_get::<Option<i64>, _>(col) {
        return Ok(v);
    }
    if let Ok(Some(s)) = row.try_get::<Option<String>, _>(col) {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        if let Ok(n) = trimmed.parse::<i64>() {
            return Ok(Some(n));
        }
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
            return Ok(Some(dt.timestamp_millis()));
        }
        let normalized = trimmed.replacen(' ', "T", 1);
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&normalized) {
            return Ok(Some(dt.timestamp_millis()));
        }
        for fmt in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S"] {
            if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(trimmed, fmt) {
                return Ok(Some(naive.and_utc().timestamp_millis()));
            }
        }
        return Ok(None);
    }
    Ok(None)
}
