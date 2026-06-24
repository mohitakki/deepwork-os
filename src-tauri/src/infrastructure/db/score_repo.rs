//! SQLite implementation of [`ScoreRepository`].

use async_trait::async_trait;
use sqlx::{Row, SqlitePool};

use super::{map_sqlx, new_id, now_iso};
use crate::application::error::AppResult;
use crate::application::ports::{FocusScoreRow, ScoreRepository};

/// SQLite-backed score repository.
pub struct SqliteScoreRepo {
    pool: SqlitePool,
}

impl SqliteScoreRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn map_row(r: sqlx::sqlite::SqliteRow) -> FocusScoreRow {
    FocusScoreRow {
        local_date: r.get("local_date"),
        score: r.get::<i64, _>("score") as i32,
        deep_work_planned_sec: r.get("deep_work_planned_sec"),
        deep_work_actual_sec: r.get("deep_work_actual_sec"),
        breaks_planned: r.get::<i64, _>("breaks_planned") as i32,
        breaks_completed: r.get::<i64, _>("breaks_completed") as i32,
        distraction_attempts: r.get::<i64, _>("distraction_attempts") as i32,
        violation_count: r.get::<i64, _>("violation_count") as i32,
    }
}

#[async_trait]
impl ScoreRepository for SqliteScoreRepo {
    async fn upsert(&self, user_id: &str, row: &FocusScoreRow) -> AppResult<()> {
        let now = now_iso();
        sqlx::query(
            "INSERT INTO focus_scores
                (id, user_id, local_date, score, deep_work_planned_sec, deep_work_actual_sec,
                 breaks_planned, breaks_completed, distraction_attempts, violation_count,
                 created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(user_id, local_date) DO UPDATE SET
                score = excluded.score,
                deep_work_planned_sec = excluded.deep_work_planned_sec,
                deep_work_actual_sec = excluded.deep_work_actual_sec,
                breaks_planned = excluded.breaks_planned,
                breaks_completed = excluded.breaks_completed,
                distraction_attempts = excluded.distraction_attempts,
                violation_count = excluded.violation_count,
                updated_at = excluded.updated_at",
        )
        .bind(new_id())
        .bind(user_id)
        .bind(&row.local_date)
        .bind(row.score as i64)
        .bind(row.deep_work_planned_sec)
        .bind(row.deep_work_actual_sec)
        .bind(row.breaks_planned as i64)
        .bind(row.breaks_completed as i64)
        .bind(row.distraction_attempts as i64)
        .bind(row.violation_count as i64)
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(())
    }

    async fn get_day(&self, user_id: &str, local_date: &str) -> AppResult<Option<FocusScoreRow>> {
        let row = sqlx::query(
            "SELECT local_date, score, deep_work_planned_sec, deep_work_actual_sec,
                    breaks_planned, breaks_completed, distraction_attempts, violation_count
             FROM focus_scores WHERE user_id = ? AND local_date = ?",
        )
        .bind(user_id)
        .bind(local_date)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(row.map(map_row))
    }

    async fn get_range(
        &self,
        user_id: &str,
        from: &str,
        to: &str,
    ) -> AppResult<Vec<FocusScoreRow>> {
        let rows = sqlx::query(
            "SELECT local_date, score, deep_work_planned_sec, deep_work_actual_sec,
                    breaks_planned, breaks_completed, distraction_attempts, violation_count
             FROM focus_scores
             WHERE user_id = ? AND local_date >= ? AND local_date <= ?
             ORDER BY local_date",
        )
        .bind(user_id)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(rows.into_iter().map(map_row).collect())
    }
}
