use sqlx::{AnyPool, Transaction};

use crate::errors::AppError;
use crate::models::Heartbeat;

#[derive(Clone)]
pub struct HeartbeatRepository {
    pool: AnyPool,
}

impl HeartbeatRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    pub async fn insert_batch(&self, heartbeats: &[Heartbeat]) -> Result<(), AppError> {
        if heartbeats.is_empty() {
            return Ok(());
        }
        let mut tx: Transaction<'_, sqlx::Any> = self.pool.begin().await?;
        for hb in heartbeats {
            crate::db::query(
                r#"INSERT OR IGNORE INTO heartbeats (
                    user_id, entity, type, category, project, branch, language, is_write,
                    editor, ai_model, operating_system, machine, user_agent, time, hash,
                    origin, origin_id, created_at, "lines", line_no, cursorpos, line_deletions,
                    line_additions, project_root_count, ai_line_changes, ai_session,
                    ai_input_tokens, ai_output_tokens, ai_cached_input_tokens,
                    ai_prompt_length, human_line_changes
                ) VALUES (
                    ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?
                )"#,
            )
            .bind(&hb.user_id)
            .bind(&hb.entity)
            .bind(&hb.r#type)
            .bind(&hb.category)
            .bind(&hb.project)
            .bind(&hb.branch)
            .bind(&hb.language)
            .bind(hb.is_write)
            .bind(&hb.editor)
            .bind(&hb.ai_model)
            .bind(&hb.operating_system)
            .bind(&hb.machine)
            .bind(&hb.user_agent)
            .bind(hb.time)
            .bind(&hb.hash)
            .bind(&hb.origin)
            .bind(&hb.origin_id)
            .bind(hb.created_at)
            .bind(hb.lines)
            .bind(hb.lineno)
            .bind(hb.cursorpos)
            .bind(hb.line_deletions)
            .bind(hb.line_additions)
            .bind(hb.project_root_count)
            .bind(hb.ai_line_changes)
            .bind(&hb.ai_session)
            .bind(hb.ai_input_tokens)
            .bind(hb.ai_output_tokens)
            .bind(hb.ai_cached_input_tokens)
            .bind(hb.ai_prompt_length)
            .bind(hb.human_line_changes)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Fetch all heartbeats in [from_ms, to_ms) ordered by time (Go GetWithin ordering).
    pub async fn find_all_in_range(
        &self,
        user_id: &str,
        from_ms: i64,
        to_ms: i64,
    ) -> Result<Vec<Heartbeat>, AppError> {
        let rows = crate::db::query_as::<Heartbeat, _>(
            "SELECT * FROM heartbeats \
             WHERE user_id = ? AND time >= ? AND time < ? \
             ORDER BY time ASC, id ASC",
        )
        .bind(user_id)
        .bind(from_ms)
        .bind(to_ms)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Mirrors Go HeartbeatRepository.GetEntitySetByUser for project dimension.
    pub async fn distinct_projects(&self, user_id: &str) -> Result<Vec<String>, AppError> {
        let rows: Vec<Option<String>> =
            crate::db::query_scalar("SELECT DISTINCT project FROM heartbeats WHERE user_id = ?")
                .bind(user_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .flatten()
            .filter(|s| !s.trim().is_empty())
            .collect())
    }

    /// Fetch heartbeats in [from_ms, to_ms) ordered by time for summary computation.
    pub async fn find_in_range(
        &self,
        user_id: &str,
        from_ms: i64,
        to_ms: i64,
        project: Option<&str>,
        language: Option<&str>,
        editor: Option<&str>,
        operating_system: Option<&str>,
        machine: Option<&str>,
    ) -> Result<Vec<Heartbeat>, AppError> {
        let q = crate::db::query_as::<Heartbeat, _>(
            "SELECT * FROM heartbeats \
             WHERE user_id = ? AND time >= ? AND time < ? \
             AND (? IS NULL OR project = ?) \
             AND (? IS NULL OR language = ?) \
             AND (? IS NULL OR editor = ?) \
             AND (? IS NULL OR operating_system = ?) \
             AND (? IS NULL OR machine = ?) \
             ORDER BY time ASC, id ASC",
        )
        .bind(user_id)
        .bind(from_ms)
        .bind(to_ms)
        .bind(project)
        .bind(project)
        .bind(language)
        .bind(language)
        .bind(editor)
        .bind(editor)
        .bind(operating_system)
        .bind(operating_system)
        .bind(machine)
        .bind(machine);
        let rows = q.fetch_all(&self.pool).await?;
        Ok(rows)
    }

    pub async fn get_latest_time(&self, user_id: &str) -> Result<Option<i64>, AppError> {
        let t: Option<i64> =
            crate::db::query_scalar("SELECT MAX(time) FROM heartbeats WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&self.pool)
                .await?;
        Ok(t)
    }

    /// Mirrors Go HeartbeatRepository.GetLatestByUser (ORDER BY time DESC LIMIT 1).
    /// Returns None when the user has no heartbeats (Go returns a zero struct
    /// without error; callers there then fill zero values).
    pub async fn get_latest_by_user(&self, user_id: &str) -> Result<Option<Heartbeat>, AppError> {
        let row = crate::db::query_as::<Heartbeat, _>(
            "SELECT * FROM heartbeats WHERE user_id = ? ORDER BY time DESC LIMIT 1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    /// Mirrors Go HeartbeatRepository.GetLatestByOriginAndUser
    /// (ORDER BY time DESC LIMIT 1).
    pub async fn get_latest_by_origin_and_user(
        &self,
        origin: &str,
        user_id: &str,
    ) -> Result<Option<Heartbeat>, AppError> {
        let row = crate::db::query_as::<Heartbeat, _>(
            "SELECT * FROM heartbeats WHERE user_id = ? AND origin = ? \
             ORDER BY time DESC LIMIT 1",
        )
        .bind(user_id)
        .bind(origin)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    /// Mirrors Go HeartbeatRepository.GetUserAgentsByUser (grouped distinct
    /// user-agent rows with min/max time).
    pub async fn get_user_agents_by_user(
        &self,
        user_id: &str,
    ) -> Result<
        Vec<(
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            i64,
            i64,
        )>,
        AppError,
    > {
        let rows: Vec<(
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<i64>,
            Option<i64>,
        )> = crate::db::query_as(
            "SELECT user_agent, operating_system, editor, ai_model, MIN(time), MAX(time) \
                 FROM heartbeats WHERE user_id = ? AND user_agent IS NOT NULL AND user_agent != '' \
                 GROUP BY user_agent, operating_system, editor, ai_model",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(ua, os, ed, ai, mn, mx)| {
                (
                    ua.unwrap_or_default(),
                    os,
                    ed,
                    ai,
                    mn.unwrap_or(0),
                    mx.unwrap_or(0),
                )
            })
            .collect())
    }

    /// Mirrors Go HeartbeatRepository.GetUserProjectStats: per-project
    /// (first, last, count, top_language) over [from_ms, to_ms] inclusive
    /// (Go BETWEEN), languages grouped first, top language by count.
    pub async fn get_user_project_stats(
        &self,
        user_id: &str,
        from_ms: i64,
        to_ms: i64,
    ) -> Result<Vec<(String, i64, i64, i64, String)>, AppError> {
        let rows: Vec<(String, i64, i64, i64, String)> = crate::db::query_as(
            "WITH lang_grouped AS (\
                 SELECT project, language, COUNT(*) AS lang_cnt, MIN(time) AS lang_min, MAX(time) AS lang_max \
                 FROM heartbeats \
                 WHERE user_id = ? AND project != '' AND time BETWEEN ? AND ? \
                   AND language IS NOT NULL AND language != '' \
                 GROUP BY project, language\
             ), ranked AS (\
                 SELECT project, language, lang_cnt, lang_min, lang_max, \
                        SUM(lang_cnt) OVER (PARTITION BY project) AS total_cnt, \
                        MIN(lang_min) OVER (PARTITION BY project) AS overall_first, \
                        MAX(lang_max) OVER (PARTITION BY project) AS overall_last, \
                        ROW_NUMBER() OVER (PARTITION BY project ORDER BY lang_cnt DESC) AS rn \
                 FROM lang_grouped\
             ) \
             SELECT project, overall_first, overall_last, total_cnt, language \
             FROM ranked WHERE rn = 1",
        )
        .bind(user_id)
        .bind(from_ms)
        .bind(to_ms)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Mirrors Go HeartbeatRepository.Count (exact COUNT on SQLite).
    pub async fn count(&self) -> Result<i64, AppError> {
        let n: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM heartbeats")
            .fetch_one(&self.pool)
            .await?;
        Ok(n)
    }

    /// Mirrors Go HeartbeatRepository.DeleteByUser: drops all heartbeats for a user.
    pub async fn delete_by_user(&self, user_id: &str) -> Result<(), AppError> {
        crate::db::query("DELETE FROM heartbeats WHERE user_id = ?")
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Mirrors Go HeartbeatRepository.DeleteByUserBefore: drops heartbeats at
    /// or before the cutoff.
    pub async fn delete_by_user_before(&self, user_id: &str, t_ms: i64) -> Result<(), AppError> {
        crate::db::query("DELETE FROM heartbeats WHERE user_id = ? AND time <= ?")
            .bind(user_id)
            .bind(t_ms)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Earliest heartbeat timestamp (ms) for a single user.
    pub async fn get_first_by_user(&self, user_id: &str) -> Result<Option<i64>, AppError> {
        let t: Option<i64> =
            crate::db::query_scalar("SELECT MIN(time) FROM heartbeats WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&self.pool)
                .await?;
        Ok(t)
    }

    /// Mirrors Go HeartbeatRepository.CountByUser.
    pub async fn count_by_user(&self, user_id: &str) -> Result<i64, AppError> {
        let n: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM heartbeats WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(n)
    }

    /// Mirrors Go HeartbeatRepository.CountByUsers (group counts for the
    /// given users; users without heartbeats are omitted, as in Go Find).
    pub async fn count_by_users(
        &self,
        user_ids: &[String],
    ) -> Result<Vec<(String, i64)>, AppError> {
        if user_ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = vec!["?"; user_ids.len()].join(",");
        // ponytail: placeholders are internal constants (one per user id);
        // every value is bound, so AssertSqlSafe is just the escape hatch.
        let sql: sqlx::AssertSqlSafe<String> = crate::db::qf(format!(
            "SELECT user_id, COUNT(id) FROM heartbeats \
             WHERE user_id IN ({}) GROUP BY user_id",
            placeholders
        ));
        let mut q = crate::db::query_as::<(String, i64), _>(sql.0);
        for uid in user_ids {
            q = q.bind(uid.clone());
        }
        Ok(q.fetch_all(&self.pool).await?)
    }

    pub async fn get_first_all(&self) -> Result<Vec<(String, i64)>, AppError> {
        let rows: Vec<(String, Option<i64>)> =
            crate::db::query_as("SELECT user_id, MIN(time) FROM heartbeats GROUP BY user_id")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(u, t)| t.map(|t| (u, t)))
            .collect())
    }
}
