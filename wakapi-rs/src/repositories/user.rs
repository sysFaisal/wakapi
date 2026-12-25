use sqlx::AnyPool;

use crate::errors::AppError;
use crate::models::User;

#[derive(Clone)]
pub struct UserRepository {
    pool: AnyPool,
}

impl UserRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    pub async fn find_by_user_api_key(&self, key: &str) -> Result<Option<User>, AppError> {
        let user = crate::db::query_as::<User, _>(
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
        let user = crate::db::query_as::<User, _>(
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
        crate::db::query("UPDATE users SET has_data = TRUE WHERE id = ?")
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn find_by_email(&self, email: &str) -> Result<Option<User>, AppError> {
        if email.is_empty() {
            return Ok(None);
        }
        let user = crate::db::query_as::<User, _>(
            "SELECT id, api_key, email, password, location, start_of_week, created_at, \
             last_logged_in_at, share_data_max_days, share_editors, share_languages, \
             share_projects, share_oss, share_machines, share_labels, share_activity_chart, \
             is_admin, has_data, wakatime_api_key, wakatime_api_url, wakatime_access_token, \
             wakatime_refresh_token, reset_token, unsubscribe_token, reports_weekly, \
             public_leaderboard, subscribed_until, subscription_renewal, stripe_customer_id, \
             invited_by, exclude_unknown_projects, heartbeats_timeout_sec, readme_stats_base_url, \
             auth_type, sub, webauthn_id \
             FROM users WHERE email = ? LIMIT 1",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        Ok(user)
    }

    /// Mirrors Go `UserRepository.InsertOrGet`: return the existing row when
    /// the id is taken, else insert (GORM column defaults included).
    pub async fn insert_or_get(
        &self,
        user: &User,
        password: &str,
    ) -> Result<(User, bool), AppError> {
        if let Some(existing) = self.find_by_id(&user.id).await? {
            return Ok((existing, false));
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let email = user.email.clone().filter(|e| !e.is_empty());
        let start_of_week = match user.start_of_week {
            Some(v) if v != 0 => v,
            _ => 1,
        };
        let heartbeat_timeout = match user.heartbeats_timeout_sec {
            Some(v) if v != 0 => v,
            _ => 600,
        };
        let auth_type = user
            .auth_type
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "local".to_string());
        let result = crate::db::query(
            "INSERT INTO users (id, api_key, email, password, location, start_of_week, \
             created_at, last_logged_in_at, has_data, is_admin, invited_by, auth_type, sub, \
             webauthn_id, heartbeats_timeout_sec) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&user.id)
        .bind(&user.api_key)
        .bind(email)
        .bind(password)
        .bind(user.location.clone().unwrap_or_default())
        .bind(start_of_week)
        .bind(now_ms)
        .bind(now_ms)
        .bind(user.has_data)
        .bind(user.is_admin.unwrap_or(false))
        .bind(user.invited_by.clone().unwrap_or_default())
        .bind(auth_type)
        .bind(user.sub.clone().filter(|v| !v.is_empty()))
        .bind(user.webauthn_id.clone().unwrap_or_default())
        .bind(heartbeat_timeout)
        .execute(&self.pool)
        .await?;
        let _ = result;
        let inserted = self
            .find_by_id(&user.id)
            .await?
            .ok_or_else(|| AppError::Internal("inserted user missing".to_string()))?;
        Ok((inserted, true))
    }

    /// Mirrors Go `UserRepository.Update` (all mutable columns; e-mail and
    /// `sub` become NULL when empty so unique indexes allow several users).
    pub async fn update_all(&self, user: &User) -> Result<(), AppError> {
        let o = |v: &Option<String>| v.clone().unwrap_or_default();
        let b = |v: Option<bool>| v.unwrap_or(false);
        let email = user.email.clone().filter(|e| !e.is_empty());
        let sub = user.sub.clone().filter(|e| !e.is_empty());
        crate::db::query(
            "UPDATE users SET api_key = ?, password = ?, email = ?, last_logged_in_at = ?, \
             share_data_max_days = ?, share_editors = ?, share_languages = ?, share_oss = ?, \
             share_projects = ?, share_machines = ?, share_labels = ?, share_activity_chart = ?, \
             wakatime_api_key = ?, wakatime_api_url = ?, wakatime_access_token = ?, \
             wakatime_refresh_token = ?, has_data = ?, reset_token = ?, unsubscribe_token = ?, \
             location = ?, start_of_week = ?, reports_weekly = ?, public_leaderboard = ?, \
             subscribed_until = ?, subscription_renewal = ?, stripe_customer_id = ?, \
             invited_by = ?, exclude_unknown_projects = ?, heartbeats_timeout_sec = ?, \
             readme_stats_base_url = ?, auth_type = ?, sub = ?, webauthn_id = ? \
             WHERE id = ?",
        )
        .bind(o(&user.api_key))
        .bind(o(&user.password))
        .bind(email)
        .bind(user.last_logged_in_at)
        .bind(user.share_data_max_days.unwrap_or(0))
        .bind(b(user.share_editors))
        .bind(b(user.share_languages))
        .bind(b(user.share_oss))
        .bind(b(user.share_projects))
        .bind(b(user.share_machines))
        .bind(b(user.share_labels))
        .bind(b(user.share_activity_chart))
        .bind(o(&user.wakatime_api_key))
        .bind(o(&user.wakatime_api_url))
        .bind(o(&user.wakatime_access_token))
        .bind(o(&user.wakatime_refresh_token))
        .bind(user.has_data)
        .bind(o(&user.reset_token))
        .bind(o(&user.unsubscribe_token))
        .bind(o(&user.location))
        .bind(user.start_of_week.unwrap_or(1))
        .bind(b(user.reports_weekly))
        .bind(b(user.public_leaderboard))
        .bind(user.subscribed_until)
        .bind(user.subscription_renewal)
        .bind(o(&user.stripe_customer_id))
        .bind(o(&user.invited_by))
        .bind(b(user.exclude_unknown_projects))
        .bind(user.heartbeats_timeout_sec.unwrap_or(600))
        .bind(o(&user.readme_stats_base_url))
        .bind(o(&user.auth_type))
        .bind(sub)
        .bind(o(&user.webauthn_id))
        .bind(&user.id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn find_by_id(&self, id: &str) -> Result<Option<User>, AppError> {
        let user = crate::db::query_as::<User, _>(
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
        let n: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await?;
        Ok(n)
    }

    /// Mirrors Go UserRepository.GetByLastActiveAfter (users whose latest
    /// heartbeat time is >= min_ms). Go loads the full user rows via GetByIds.
    pub async fn get_by_last_active_after(&self, min_ms: i64) -> Result<Vec<User>, AppError> {
        let ids: Vec<String> = crate::db::query_scalar(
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
        let sql: sqlx::AssertSqlSafe<String> = crate::db::qf(format!(
            "SELECT * FROM users WHERE id IN ({}) ORDER BY id ASC",
            placeholders
        ));
        let mut q = crate::db::query_as::<User, _>(sql.0);
        for id in &ids {
            q = q.bind(id.clone());
        }
        Ok(q.fetch_all(&self.pool).await?)
    }

    pub async fn get_all(&self) -> Result<Vec<User>, AppError> {
        let rows = crate::db::query_as::<User, _>("SELECT * FROM users ORDER BY id ASC")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows)
    }

    /// Mirrors Go GetAllByLeaderboard: users opted in (or out) of the public
    /// leaderboard.
    pub async fn get_all_by_leaderboard(&self, enabled: bool) -> Result<Vec<User>, AppError> {
        let rows = crate::db::query_as::<User, _>(
            "SELECT * FROM users WHERE public_leaderboard = ? ORDER BY id ASC",
        )
        .bind(enabled)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Mirrors Go UserRepository.DeleteUser (cascades via FK).
    pub async fn delete_user(&self, user_id: &str) -> Result<(), AppError> {
        crate::db::query("DELETE FROM users WHERE id = ?")
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn find_by_reset_token(&self, token: &str) -> Result<Option<User>, AppError> {
        if token.is_empty() {
            return Ok(None);
        }
        let user = crate::db::query_as::<User, _>(
            "SELECT * FROM users WHERE reset_token = ? LIMIT 1",
        )
        .bind(token)
        .fetch_optional(&self.pool)
        .await?;
        Ok(user)
    }

    pub async fn find_by_unsubscribe_token(&self, token: &str) -> Result<Option<User>, AppError> {
        if token.is_empty() {
            return Ok(None);
        }
        let user = crate::db::query_as::<User, _>(
            "SELECT * FROM users WHERE unsubscribe_token = ? LIMIT 1",
        )
        .bind(token)
        .fetch_optional(&self.pool)
        .await?;
        Ok(user)
    }

    pub async fn find_by_sub(
        &self,
        auth_type: &str,
        sub: &str,
    ) -> Result<Option<User>, AppError> {
        if auth_type.is_empty() || sub.is_empty() {
            return Ok(None);
        }
        let user = crate::db::query_as::<User, _>(
            "SELECT * FROM users WHERE auth_type = ? AND sub = ? LIMIT 1",
        )
        .bind(auth_type)
        .bind(sub)
        .fetch_optional(&self.pool)
        .await?;
        Ok(user)
    }

    pub async fn get_all_by_reports(&self, enabled: bool) -> Result<Vec<User>, AppError> {
        let rows = crate::db::query_as::<User, _>(
            "SELECT * FROM users WHERE reports_weekly = ? ORDER BY id ASC",
        )
        .bind(enabled)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Transactional rename of a user ID across SQLite, Postgres, and MySQL.
    /// Clears unique columns on the old row before inserting the replacement
    /// row, repoints child tables, and removes the old row.
    pub async fn change_user_id(&self, old_id: &str, new_id: &str) -> Result<User, AppError> {
        let user = self
            .find_by_id(old_id)
            .await?
            .ok_or(AppError::NotFound)?;
        let mut tx = self.pool.begin().await?;
        let o = |v: &Option<String>| v.clone().unwrap_or_default();
        let b = |v: Option<bool>| v.unwrap_or(false);
        let email = user.email.clone().filter(|e| !e.is_empty());
        let sub = user.sub.clone().filter(|e| !e.is_empty());

        crate::db::query(
            "UPDATE users SET api_key = NULL, email = NULL, sub = NULL WHERE id = ?",
        )
        .bind(old_id)
        .execute(&mut *tx)
        .await?;

        crate::db::query(
            "INSERT INTO users (id, api_key, email, password, location, start_of_week, \
             created_at, last_logged_in_at, share_data_max_days, share_editors, \
             share_languages, share_projects, share_oss, share_machines, share_labels, \
             share_activity_chart, is_admin, has_data, wakatime_api_key, wakatime_api_url, \
             wakatime_access_token, wakatime_refresh_token, reset_token, unsubscribe_token, \
             reports_weekly, public_leaderboard, subscribed_until, subscription_renewal, \
             stripe_customer_id, invited_by, exclude_unknown_projects, heartbeats_timeout_sec, \
             readme_stats_base_url, auth_type, sub, webauthn_id) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(new_id)
        .bind(&user.api_key)
        .bind(email)
        .bind(o(&user.password))
        .bind(o(&user.location))
        .bind(user.start_of_week.unwrap_or(1))
        .bind(user.created_at)
        .bind(user.last_logged_in_at)
        .bind(user.share_data_max_days.unwrap_or(0))
        .bind(b(user.share_editors))
        .bind(b(user.share_languages))
        .bind(b(user.share_projects))
        .bind(b(user.share_oss))
        .bind(b(user.share_machines))
        .bind(b(user.share_labels))
        .bind(b(user.share_activity_chart))
        .bind(b(user.is_admin))
        .bind(user.has_data)
        .bind(o(&user.wakatime_api_key))
        .bind(o(&user.wakatime_api_url))
        .bind(o(&user.wakatime_access_token))
        .bind(o(&user.wakatime_refresh_token))
        .bind(o(&user.reset_token))
        .bind(o(&user.unsubscribe_token))
        .bind(b(user.reports_weekly))
        .bind(b(user.public_leaderboard))
        .bind(user.subscribed_until)
        .bind(user.subscription_renewal)
        .bind(o(&user.stripe_customer_id))
        .bind(o(&user.invited_by))
        .bind(b(user.exclude_unknown_projects))
        .bind(user.heartbeats_timeout_sec.unwrap_or(600))
        .bind(o(&user.readme_stats_base_url))
        .bind(o(&user.auth_type))
        .bind(sub)
        .bind(o(&user.webauthn_id))
        .execute(&mut *tx)
        .await?;

        for table in [
            "api_keys",
            "heartbeats",
            "aliases",
            "language_mappings",
            "project_labels",
            "durations",
            "summaries",
            "leaderboard_items",
        ] {
            let sql = crate::db::qf(crate::db::q(format!(
                "UPDATE {table} SET user_id = ? WHERE user_id = ?"
            )).into_owned());
            sqlx::query(sql)
                .bind(new_id)
                .bind(old_id)
                .execute(&mut *tx)
                .await?;
        }

        // Update webauthn_credentials if the table exists (Fase 11).
        let _ = crate::db::query(
            "UPDATE webauthn_credentials SET user_id = ? WHERE user_id = ?",
        )
        .bind(new_id)
        .bind(old_id)
        .execute(&mut *tx)
        .await;

        crate::db::query("DELETE FROM users WHERE id = ?")
            .bind(old_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;

        let mut renamed = user;
        renamed.id = new_id.to_string();
        Ok(renamed)
    }
}
