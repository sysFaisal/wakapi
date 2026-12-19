use sqlx::{Sqlite, SqlitePool, Transaction};

use crate::errors::AppError;
use crate::models::Heartbeat;

#[derive(Clone)]
pub struct HeartbeatRepository {
    pool: SqlitePool,
}

impl HeartbeatRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn insert_batch(&self, heartbeats: &[Heartbeat]) -> Result<(), AppError> {
        if heartbeats.is_empty() {
            return Ok(());
        }
        let mut tx: Transaction<'_, Sqlite> = self.pool.begin().await?;
        for hb in heartbeats {
            sqlx::query(
                r#"INSERT OR IGNORE INTO heartbeats (
                    user_id, entity, type, category, project, branch, language, is_write,
                    editor, ai_model, operating_system, machine, user_agent, time, hash,
                    origin, origin_id, created_at, lines, line_no, cursorpos, line_deletions,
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
        let rows = sqlx::query_as::<_, Heartbeat>(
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
        let rows: Vec<Option<String>> = sqlx::query_scalar(
            "SELECT DISTINCT project FROM heartbeats WHERE user_id = ?",
        )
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
        let q = sqlx::query_as::<_, Heartbeat>(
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
            sqlx::query_scalar("SELECT MAX(time) FROM heartbeats WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&self.pool)
                .await?;
        Ok(t)
    }

    /// Mirrors Go HeartbeatRepository.GetLatestByUser (ORDER BY time DESC LIMIT 1).
    /// Returns None when the user has no heartbeats (Go returns a zero struct
    /// without error; callers there then fill zero values).
    pub async fn get_latest_by_user(&self, user_id: &str) -> Result<Option<Heartbeat>, AppError> {
        let row = sqlx::query_as::<_, Heartbeat>(
            "SELECT * FROM heartbeats WHERE user_id = ? ORDER BY time DESC LIMIT 1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    pub async fn get_first_all(&self) -> Result<Vec<(String, i64)>, AppError> {
        let rows: Vec<(String, Option<i64>)> = sqlx::query_as(
            "SELECT user_id, MIN(time) FROM heartbeats GROUP BY user_id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(u, t)| t.map(|t| (u, t)))
            .collect())
    }
}
