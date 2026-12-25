use sqlx::{AnyPool, Transaction};

use crate::errors::AppError;
use crate::models::Duration;

#[derive(Clone)]
pub struct DurationRepository {
    pool: AnyPool,
}

impl DurationRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    pub async fn insert_batch(&self, durations: &[Duration]) -> Result<(), AppError> {
        if durations.is_empty() {
            return Ok(());
        }
        let mut tx: Transaction<'_, sqlx::Any> = self.pool.begin().await?;
        for d in durations {
            crate::db::query(
                "INSERT OR IGNORE INTO durations (\
                    user_id, time, duration, project, language, editor, operating_system, \
                    machine, category, ai_model, branch, entity, extension, num_heartbeats, \
                    group_hash, timeout\
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&d.user_id)
            .bind(d.time_ms)
            .bind(d.duration_ns)
            .bind(&d.project)
            .bind(&d.language)
            .bind(&d.editor)
            .bind(&d.operating_system)
            .bind(&d.machine)
            .bind(&d.category)
            .bind(&d.ai_model)
            .bind(&d.branch)
            .bind(&d.entity)
            .bind(&d.extension)
            .bind(d.num_heartbeats)
            .bind(&d.group_hash)
            .bind(d.timeout_ns)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Go GetAllWithinByFilters base query: user + time in [from, to), ordered by time.
    pub async fn get_all_within(
        &self,
        from_ms: i64,
        to_ms: i64,
        user_id: &str,
    ) -> Result<Vec<Duration>, AppError> {
        let rows = crate::db::query_as::<Duration, _>(
            "SELECT id, user_id, time AS time_ms, duration AS duration_ns, \
             COALESCE(project, '') AS project, COALESCE(language, '') AS language, \
             COALESCE(editor, '') AS editor, COALESCE(operating_system, '') AS operating_system, \
             COALESCE(machine, '') AS machine, COALESCE(category, '') AS category, \
             COALESCE(ai_model, '') AS ai_model, COALESCE(branch, '') AS branch, \
             COALESCE(entity, '') AS entity, COALESCE(extension, '') AS extension, \
             COALESCE(num_heartbeats, 0) AS num_heartbeats, COALESCE(group_hash, '') AS group_hash, \
             COALESCE(timeout, 600000000000) AS timeout_ns \
             FROM durations WHERE user_id = ? AND time >= ? AND time < ? ORDER BY time ASC",
        )
            .bind(user_id)
            .bind(from_ms)
            .bind(to_ms)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows)
    }

    pub async fn get_latest_by_user(&self, user_id: &str) -> Result<Option<Duration>, AppError> {
        let row = crate::db::query_as::<Duration, _>(
            "SELECT id, user_id, time AS time_ms, duration AS duration_ns, \
             COALESCE(project, '') AS project, COALESCE(language, '') AS language, \
             COALESCE(editor, '') AS editor, COALESCE(operating_system, '') AS operating_system, \
             COALESCE(machine, '') AS machine, COALESCE(category, '') AS category, \
             COALESCE(ai_model, '') AS ai_model, COALESCE(branch, '') AS branch, \
             COALESCE(entity, '') AS entity, COALESCE(extension, '') AS extension, \
             COALESCE(num_heartbeats, 0) AS num_heartbeats, COALESCE(group_hash, '') AS group_hash, \
             COALESCE(timeout, 600000000000) AS timeout_ns \
             FROM durations WHERE user_id = ? ORDER BY time DESC LIMIT 1",
        )
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row)
    }

    pub async fn delete_by_user(&self, user_id: &str) -> Result<(), AppError> {
        crate::db::query("DELETE FROM durations WHERE user_id = ?")
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_by_user_before(&self, user_id: &str, t_ms: i64) -> Result<(), AppError> {
        crate::db::query("DELETE FROM durations WHERE user_id = ? AND time <= ?")
            .bind(user_id)
            .bind(t_ms)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_by_user_after(&self, user_id: &str, t_ms: i64) -> Result<(), AppError> {
        // Mirrors Go DurationRepository.DeleteByUserAfter (sqlite branch).
        crate::db::query(
            "DELETE FROM durations WHERE user_id = ? AND time >= ? \
             AND time + (duration / 1000000) >= ?",
        )
        .bind(user_id)
        .bind(t_ms - 12 * 3_600_000)
        .bind(t_ms)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Returns the earliest duration `time` whose span ends at or after `cutoff_ms`,
    /// so incremental regeneration can drop and recompute only the affected tail.
    pub async fn min_time_overlapping(
        &self,
        user_id: &str,
        cutoff_ms: i64,
    ) -> Result<Option<i64>, AppError> {
        let t: Option<i64> = crate::db::query_scalar(
            "SELECT MIN(time) FROM durations \
             WHERE user_id = ? AND time + (duration / 1000000) >= ?",
        )
        .bind(user_id)
        .bind(cutoff_ms)
        .fetch_one(&self.pool)
        .await?;
        Ok(t)
    }

    /// Deletes all durations for `user_id` starting at or after `from_ms`.
    pub async fn delete_by_user_from(&self, user_id: &str, from_ms: i64) -> Result<(), AppError> {
        crate::db::query("DELETE FROM durations WHERE user_id = ? AND time >= ?")
            .bind(user_id)
            .bind(from_ms)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
