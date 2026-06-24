//! SQLite implementation of [`ViolationRepository`].

use async_trait::async_trait;
use sqlx::{Row, SqlitePool};

use super::{map_sqlx, new_id, now_iso};
use crate::application::error::AppResult;
use crate::application::ports::{NewViolation, ViolationRepository, ViolationRow};

/// SQLite-backed violation repository.
pub struct SqliteViolationRepo {
    pool: SqlitePool,
}

impl SqliteViolationRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ViolationRepository for SqliteViolationRepo {
    async fn record(&self, user_id: &str, occurred_at: &str, v: &NewViolation) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO violations
                (id, user_id, kind, block_id, severity, score_delta, detail_json, occurred_at, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(new_id())
        .bind(user_id)
        .bind(v.kind.as_str())
        .bind(&v.block_id)
        .bind(v.severity as i64)
        .bind(v.score_delta as i64)
        .bind(&v.detail_json)
        .bind(occurred_at)
        .bind(now_iso())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(())
    }

    async fn list_for_day(&self, user_id: &str, local_date: &str) -> AppResult<Vec<ViolationRow>> {
        let rows = sqlx::query(
            "SELECT id, kind, block_id, severity, score_delta, occurred_at
             FROM violations
             WHERE user_id = ? AND substr(occurred_at, 1, 10) = ?
             ORDER BY occurred_at",
        )
        .bind(user_id)
        .bind(local_date)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(rows
            .into_iter()
            .map(|r| ViolationRow {
                id: r.get("id"),
                kind: r.get("kind"),
                block_id: r.get("block_id"),
                severity: r.get::<i64, _>("severity") as i32,
                score_delta: r.get::<i64, _>("score_delta") as i32,
                occurred_at: r.get("occurred_at"),
            })
            .collect())
    }

    async fn penalty_total_for_day(&self, user_id: &str, local_date: &str) -> AppResult<i32> {
        // Sum of positive penalty points for non-distraction violations.
        let row = sqlx::query(
            "SELECT COALESCE(SUM(ABS(score_delta)), 0) AS total
             FROM violations
             WHERE user_id = ? AND substr(occurred_at, 1, 10) = ? AND kind != 'distraction_attempt'",
        )
        .bind(user_id)
        .bind(local_date)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(row.get::<i64, _>("total") as i32)
    }
}
