use sqlx::AssertSqlSafe;
use sqlx::SqlitePool;

use crate::errors::AppError;
use crate::models::LeaderboardItemRanked;

#[derive(Clone)]
pub struct LeaderboardRepository {
    pool: SqlitePool,
}

impl LeaderboardRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Mirrors Go CountUsers(true): distinct users with total > 0.
    pub async fn count_users(&self, exclude_zero: bool) -> Result<i64, AppError> {
        let n: i64 = if exclude_zero {
            sqlx::query_scalar(
                "SELECT COUNT(DISTINCT user_id) FROM leaderboard_items WHERE total > 0",
            )
            .fetch_one(&self.pool)
            .await?
        } else {
            sqlx::query_scalar("SELECT COUNT(DISTINCT user_id) FROM leaderboard_items")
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
        let sql = AssertSqlSafe(format!(
            "SELECT * FROM (\
                 SELECT *, rank() over (partition by lower(key) order by total desc) AS \"rank\" \
                 FROM leaderboard_items \
                 WHERE \"interval\" IN ({}) AND {}\
             ) \
             WHERE (? <= 0 OR \"rank\" <= ?) AND \"rank\" > ? \
             ORDER BY \"rank\" ASC, total DESC, user_id ASC",
            placeholders, by_clause
        ));
        let mut q = sqlx::query_as::<_, LeaderboardItemRanked>(sql);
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
        let sql = AssertSqlSafe(format!(
            "SELECT * FROM (\
                 SELECT *, rank() over (partition by lower(key) order by total desc) AS \"rank\" \
                 FROM leaderboard_items \
                 WHERE \"interval\" IN ({}) AND {}\
             ) \
             WHERE user_id = ? \
             ORDER BY \"rank\" ASC, total DESC",
            placeholders, by_clause
        ));
        let mut q = sqlx::query_as::<_, LeaderboardItemRanked>(sql);
        for iv in intervals {
            q = q.bind(iv.clone());
        }
        if by.is_some() {
            q = q.bind(by.unwrap_or(0));
        }
        let rows = q.bind(user_id).fetch_all(&self.pool).await?;
        Ok(rows)
    }
}
