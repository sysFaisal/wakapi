
use sqlx::AnyPool;

use crate::errors::AppError;
use crate::models::LeaderboardItemRanked;

#[derive(Clone)]
pub struct LeaderboardRepository {
    pool: AnyPool,
}

/// Row shape for inserts; id/created_at are assigned by the DB/insert.
pub struct NewLeaderboardItem {
    pub user_id: String,
    pub interval: String,
    pub by: Option<i64>,
    pub total: i64,
    pub key: Option<String>,
}

impl LeaderboardRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    /// Mirrors Go CountUsers(true): distinct users with total > 0.
    pub async fn count_users(&self, exclude_zero: bool) -> Result<i64, AppError> {
        let n: i64 = if exclude_zero {
            crate::db::query_scalar(
                "SELECT COUNT(DISTINCT user_id) FROM leaderboard_items WHERE total > 0",
            )
            .fetch_one(&self.pool)
            .await?
        } else {
            crate::db::query_scalar("SELECT COUNT(DISTINCT user_id) FROM leaderboard_items")
                .fetch_one(&self.pool)
                .await?
        };
        Ok(n)
    }

    /// Mirrors Go GetAllAggregatedByInterval with rank() window per key
    /// partition and paging on rank (limit <= 0 means no upper bound).
    /// `by` filters the aggregated-by column (None = general rows with by IS NULL).
    pub async fn get_all_aggregated(
        &self,
        intervals: &[String],
        by: Option<i64>,
        limit: i64,
        skip: i64,
    ) -> Result<Vec<LeaderboardItemRanked>, AppError> {
        let placeholders = vec!["?"; intervals.len()].join(",");
        let by_clause = match by {
            Some(_) => "\"by\" = ?",
            None => "\"by\" IS NULL",
        };
        // ponytail: intervals/by are internal constants here (caller only
        // passes the configured scope aliases and SummaryLanguage=1), and
        // every value is bound, so AssertSqlSafe is just the escape hatch.
        let sql = crate::db::qf(format!(
            "SELECT * FROM (\
                 SELECT *, rank() over (partition by lower(\"key\") order by total desc) AS \"rank\" \
                 FROM leaderboard_items \
                 WHERE \"interval\" IN ({}) AND {}\
             ) AS ranked \
             WHERE (? <= 0 OR \"rank\" <= ?) AND \"rank\" > ? \
             ORDER BY \"rank\" ASC, total DESC, user_id ASC",
            placeholders, by_clause
        ));
        let mut q = crate::db::query_as::<LeaderboardItemRanked, _>(sql.0);
        for iv in intervals {
            q = q.bind(iv.clone());
        }
        if by.is_some() {
            q = q.bind(by.unwrap_or(0));
        }
        q = q
            .bind(limit)
            .bind(if limit > 0 { skip + limit } else { 0 })
            .bind(skip);
        let rows = q.fetch_all(&self.pool).await?;
        Ok(rows)
    }

    /// Mirrors Go GetAggregatedByUserAndInterval (same window, single user).
    pub async fn get_by_user_and_interval(
        &self,
        user_id: &str,
        intervals: &[String],
        by: Option<i64>,
    ) -> Result<Vec<LeaderboardItemRanked>, AppError> {
        let placeholders = vec!["?"; intervals.len()].join(",");
        let by_clause = match by {
            Some(_) => "\"by\" = ?",
            None => "\"by\" IS NULL",
        };
        let sql = crate::db::qf(format!(
            "SELECT * FROM (\
                 SELECT *, rank() over (partition by lower(\"key\") order by total desc) AS \"rank\" \
                 FROM leaderboard_items \
                 WHERE \"interval\" IN ({}) AND {}\
             ) AS ranked \
             WHERE user_id = ? \
             ORDER BY \"rank\" ASC, total DESC",
            placeholders, by_clause
        ));
        let mut q = crate::db::query_as::<LeaderboardItemRanked, _>(sql.0);
        for iv in intervals {
            q = q.bind(iv.clone());
        }
        if by.is_some() {
            q = q.bind(by.unwrap_or(0));
        }
        let rows = q.bind(user_id).fetch_all(&self.pool).await?;
        Ok(rows)
    }

    /// Mirrors Go InsertBatch: bulk insert with ON CONFLICT DO NOTHING.
    pub async fn insert_batch(&self, items: &[NewLeaderboardItem]) -> Result<(), AppError> {
        if items.is_empty() {
            return Ok(());
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut tx = self.pool.begin().await?;
        for it in items {
            crate::db::query(
                "INSERT OR IGNORE INTO leaderboard_items \
                 (user_id, \"interval\", \"by\", total, \"key\", created_at) \
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(&it.user_id)
            .bind(&it.interval)
            .bind(it.by)
            .bind(it.total)
            .bind(&it.key)
            .bind(now_ms)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Mirrors Go DeleteByUserAndInterval: removes all rows of a user for the
    /// given interval key before regeneration.
    pub async fn delete_by_user_and_interval(
        &self,
        user_id: &str,
        interval: &str,
    ) -> Result<(), AppError> {
        crate::db::query("DELETE FROM leaderboard_items WHERE user_id = ? AND \"interval\" = ?")
            .bind(user_id)
            .bind(interval)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
