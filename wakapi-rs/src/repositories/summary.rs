use std::collections::HashMap;

use sqlx::{AnyPool, FromRow, Transaction};

use crate::errors::AppError;
use crate::models::{
    SUMMARY_BRANCH, SUMMARY_CATEGORY, SUMMARY_EDITOR, SUMMARY_ENTITY, SUMMARY_LANGUAGE,
    SUMMARY_MACHINE, SUMMARY_OS, SUMMARY_PROJECT, SummaryData, SummaryItem,
};

#[derive(FromRow)]
struct SummaryRow {
    id: i64,
    user_id: String,
    from_time: i64,
    to_time: i64,
    num_heartbeats: i64,
}

#[derive(FromRow)]
struct ItemRow {
    summary_id: i64,
    #[sqlx(rename = "type")]
    r#type: i64,
    key: String,
    total: i64,
}

#[derive(FromRow)]
struct LastUserRow {
    user_id: String,
    time: Option<i64>,
}

#[derive(Clone)]
pub struct SummaryRepository {
    pool: AnyPool,
}

impl SummaryRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    pub async fn insert(&self, summary: &SummaryData) -> Result<i64, AppError> {
        let mut tx: Transaction<'_, sqlx::Any> = self.pool.begin().await?;
        let summary_id: i64 = match crate::db::dialect() {
            // SQLite & Postgres: RETURNING id on the INSERT.
            crate::db::Dialect::Sqlite | crate::db::Dialect::Postgres => {
                crate::db::query_scalar(
                    "INSERT INTO summaries (user_id, from_time, to_time, num_heartbeats) \
                     VALUES (?, ?, ?, ?) RETURNING id",
                )
                .bind(&summary.user_id)
                .bind(summary.from_ms)
                .bind(summary.to_ms)
                .bind(summary.num_heartbeats)
                .fetch_one(&mut *tx)
                .await?
            }
            // MySQL: LAST_INSERT_ID() within the same transaction.
            crate::db::Dialect::Mysql => {
                crate::db::query(
                    "INSERT INTO summaries (user_id, from_time, to_time, num_heartbeats) \
                     VALUES (?, ?, ?, ?)",
                )
                .bind(&summary.user_id)
                .bind(summary.from_ms)
                .bind(summary.to_ms)
                .bind(summary.num_heartbeats)
                .execute(&mut *tx)
                .await?;
                crate::db::query_scalar("SELECT LAST_INSERT_ID()")
                    .fetch_one(&mut *tx)
                    .await?
            }
        };

        // Labels, branches and entities are not persisted in Go either.
        let groups: [(u8, &Vec<SummaryItem>); 6] = [
            (SUMMARY_PROJECT, &summary.projects),
            (SUMMARY_LANGUAGE, &summary.languages),
            (SUMMARY_EDITOR, &summary.editors),
            (SUMMARY_OS, &summary.operating_systems),
            (SUMMARY_MACHINE, &summary.machines),
            (SUMMARY_CATEGORY, &summary.categories),
        ];
        for (t, items) in groups {
            for item in items {
                crate::db::query(
                    "INSERT INTO summary_items (summary_id, type, \"key\", total) VALUES (?, ?, ?, ?)",
                )
                .bind(summary_id)
                .bind(t as i64)
                .bind(&item.key)
                .bind(item.total)
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        Ok(summary_id)
    }

    pub async fn get_by_user_within(
        &self,
        user_id: &str,
        from_ms: i64,
        to_ms: i64,
    ) -> Result<Vec<SummaryData>, AppError> {
        let rows = crate::db::query_as::<SummaryRow, _>(
            "SELECT id, user_id, from_time, to_time, COALESCE(num_heartbeats, 0) AS num_heartbeats \
             FROM summaries WHERE user_id = ? AND from_time >= ? AND to_time <= ? \
             ORDER BY from_time ASC",
        )
        .bind(user_id)
        .bind(from_ms)
        .bind(to_ms)
        .fetch_all(&self.pool)
        .await?;

        let mut summaries: Vec<SummaryData> = rows
            .into_iter()
            .map(|r| SummaryData {
                id: r.id,
                user_id: r.user_id,
                from_ms: r.from_time,
                to_ms: r.to_time,
                num_heartbeats: r.num_heartbeats,
                ..Default::default()
            })
            .collect();

        // Go populateItems only loads items for summaries with num_heartbeats > 0.
        let items = crate::db::query_as::<ItemRow, _>(
            "SELECT si.summary_id, si.type, COALESCE(si.\"key\", '') AS \"key\", COALESCE(si.total, 0) AS total \
             FROM summary_items si INNER JOIN summaries s ON si.summary_id = s.id \
             WHERE s.user_id = ? AND s.from_time >= ? AND s.to_time <= ? \
             AND COALESCE(s.num_heartbeats, 0) > 0 ORDER BY si.id ASC",
        )
        .bind(user_id)
        .bind(from_ms)
        .bind(to_ms)
        .fetch_all(&self.pool)
        .await?;

        let index: HashMap<i64, usize> = summaries
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id, i))
            .collect();
        for row in items {
            let Some(&i) = index.get(&row.summary_id) else {
                continue;
            };
            let item = SummaryItem {
                key: row.key,
                total: row.total,
            };
            match row.r#type as u8 {
                SUMMARY_PROJECT => summaries[i].projects.push(item),
                SUMMARY_LANGUAGE => summaries[i].languages.push(item),
                SUMMARY_EDITOR => summaries[i].editors.push(item),
                SUMMARY_OS => summaries[i].operating_systems.push(item),
                SUMMARY_MACHINE => summaries[i].machines.push(item),
                SUMMARY_BRANCH => summaries[i].branches.push(item),
                SUMMARY_ENTITY => summaries[i].entities.push(item),
                SUMMARY_CATEGORY => summaries[i].categories.push(item),
                _ => {}
            }
        }
        Ok(summaries)
    }

    pub async fn get_last_by_user(&self) -> Result<HashMap<String, i64>, AppError> {
        let rows = crate::db::query_as::<LastUserRow, _>(
            "SELECT u.id AS user_id, MAX(s.to_time) AS time FROM users u \
             LEFT JOIN summaries s ON u.id = s.user_id GROUP BY u.id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| r.time.map(|t| (r.user_id, t)))
            .collect())
    }

    pub async fn get_last_by_single_user(&self, user_id: &str) -> Result<Option<i64>, AppError> {
        let t: Option<i64> =
            crate::db::query_scalar("SELECT MAX(to_time) FROM summaries WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&self.pool)
                .await?;
        Ok(t)
    }

    pub async fn delete_by_user(&self, user_id: &str) -> Result<(), AppError> {
        let mut tx = self.pool.begin().await?;
        crate::db::query(
            "DELETE FROM summary_items WHERE summary_id IN (SELECT id FROM summaries WHERE user_id = ?)",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        crate::db::query("DELETE FROM summaries WHERE user_id = ?")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn delete_by_user_before(&self, user_id: &str, t_ms: i64) -> Result<(), AppError> {
        let mut tx = self.pool.begin().await?;
        crate::db::query(
            "DELETE FROM summary_items WHERE summary_id IN \
             (SELECT id FROM summaries WHERE user_id = ? AND to_time <= ?)",
        )
        .bind(user_id)
        .bind(t_ms)
        .execute(&mut *tx)
        .await?;
        crate::db::query("DELETE FROM summaries WHERE user_id = ? AND to_time <= ?")
            .bind(user_id)
            .bind(t_ms)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn delete_by_user_after(&self, user_id: &str, t_ms: i64) -> Result<(), AppError> {
        let mut tx = self.pool.begin().await?;
        crate::db::query(
            "DELETE FROM summary_items WHERE summary_id IN \
             (SELECT id FROM summaries WHERE user_id = ? AND to_time >= ?)",
        )
        .bind(user_id)
        .bind(t_ms)
        .execute(&mut *tx)
        .await?;
        crate::db::query("DELETE FROM summaries WHERE user_id = ? AND to_time >= ?")
            .bind(user_id)
            .bind(t_ms)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}
