use sqlx::SqlitePool;

use crate::errors::AppError;
use crate::models::User;

#[derive(Clone)]
pub struct UserRepository {
    pool: SqlitePool,
}

impl UserRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn find_by_user_api_key(&self, key: &str) -> Result<Option<User>, AppError> {
        let user = sqlx::query_as::<_, User>(
            "SELECT id, api_key, email, password, location, start_of_week, created_at, \
             last_logged_in_at, share_data_max_days, share_editors, share_languages, \
             share_projects, share_oss, share_machines, share_labels, share_activity_chart, \
             is_admin, has_data, wakatime_api_key, wakatime_api_url, wakatime_access_token, \
             wakatime_refresh_token, reset_token, unsubscribe_token, reports_weekly, \
             public_leaderboard, subscribed_until, subscription_renewal, stripe_customer_id, \
             invited_by, exclude_unknown_projects, heartbeats_timeout_sec, readme_stats_base_url, \
             auth_type, sub, webauthn_id \
             FROM users WHERE api_key = ? LIMIT 1",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;
        Ok(user)
    }

    pub async fn find_by_api_key(
        &self,
        key: &str,
        require_full_access: bool,
    ) -> Result<Option<User>, AppError> {
        let user = sqlx::query_as::<_, User>(
            "SELECT u.id, u.api_key, u.email, u.password, u.location, u.start_of_week, \
             u.created_at, u.last_logged_in_at, u.share_data_max_days, u.share_editors, \
             u.share_languages, u.share_projects, u.share_oss, u.share_machines, \
             u.share_labels, u.share_activity_chart, u.is_admin, u.has_data, \
             u.wakatime_api_key, u.wakatime_api_url, u.wakatime_access_token, \
             u.wakatime_refresh_token, u.reset_token, u.unsubscribe_token, u.reports_weekly, \
             u.public_leaderboard, u.subscribed_until, u.subscription_renewal, \
             u.stripe_customer_id, u.invited_by, u.exclude_unknown_projects, \
             u.heartbeats_timeout_sec, u.readme_stats_base_url, u.auth_type, u.sub, \
             u.webauthn_id \
             FROM api_keys k JOIN users u ON u.id = k.user_id \
             WHERE k.api_key = ? AND (? = 0 OR k.read_only = 0) LIMIT 1",
        )
        .bind(key)
        .bind(if require_full_access { 1 } else { 0 })
        .fetch_optional(&self.pool)
        .await?;
        Ok(user)
    }

    pub async fn set_has_data(&self, user_id: &str) -> Result<(), AppError> {
        sqlx::query("UPDATE users SET has_data = 1 WHERE id = ?")
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn find_by_id(&self, id: &str) -> Result<Option<User>, AppError> {
        let user = sqlx::query_as::<_, User>(
            "SELECT id, api_key, email, password, location, start_of_week, created_at, \
             last_logged_in_at, share_data_max_days, share_editors, share_languages, \
             share_projects, share_oss, share_machines, share_labels, share_activity_chart, \
             is_admin, has_data, wakatime_api_key, wakatime_api_url, wakatime_access_token, \
             wakatime_refresh_token, reset_token, unsubscribe_token, reports_weekly, \
             public_leaderboard, subscribed_until, subscription_renewal, stripe_customer_id, \
             invited_by, exclude_unknown_projects, heartbeats_timeout_sec, readme_stats_base_url, \
             auth_type, sub, webauthn_id \
             FROM users WHERE id = ? LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(user)
    }

    /// Mirrors Go UserRepository.Count.
    pub async fn count(&self) -> Result<i64, AppError> {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await?;
        Ok(n)
    }

    /// Mirrors Go UserRepository.GetByLastActiveAfter (users whose latest
    /// heartbeat time is >= min_ms). Go loads the full user rows via GetByIds.
    pub async fn get_by_last_active_after(
        &self,
        min_ms: i64,
    ) -> Result<Vec<User>, AppError> {
        let ids: Vec<String> = sqlx::query_scalar(
            "SELECT user_id FROM (\
                 SELECT user_id, MAX(time) AS mt FROM heartbeats GROUP BY user_id \
             ) WHERE mt >= ?",
        )
        .bind(min_ms)
        .fetch_all(&self.pool)
        .await?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = vec!["?"; ids.len()].join(",");
        // ponytail: placeholders are internal constants; values are bound.
        let sql = sqlx::AssertSqlSafe(format!(
            "SELECT * FROM users WHERE id IN ({}) ORDER BY id ASC",
            placeholders
        ));
        let mut q = sqlx::query_as::<_, User>(sql);
        for id in &ids {
            q = q.bind(id.clone());
        }
        Ok(q.fetch_all(&self.pool).await?)
    }

    pub async fn get_all(&self) -> Result<Vec<User>, AppError> {
        let rows = sqlx::query_as::<_, User>("SELECT * FROM users ORDER BY id ASC")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows)
    }
}
