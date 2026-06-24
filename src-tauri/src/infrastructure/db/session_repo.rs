//! SQLite implementation of [`SessionRepository`].
//!
//! Note (MVP limitation): per-day queries match the UTC date prefix of
//! `started_at` against the supplied local date. This can drift by a few hours
//! near midnight in non-UTC zones; revisit by storing an explicit `local_date`
//! column if it becomes material.

use async_trait::async_trait;
use sqlx::{Row, SqlitePool};

use super::{map_sqlx, new_id, now_iso};
use crate::application::error::AppResult;
use crate::application::ports::{BreakSessionRow, FocusSessionRow, SessionRepository};
use crate::core::entities::{BreakOutcome, FocusSessionState};

/// SQLite-backed session repository.
pub struct SqliteSessionRepo {
    pool: SqlitePool,
}

impl SqliteSessionRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SessionRepository for SqliteSessionRepo {
    async fn start_focus(
        &self,
        user_id: &str,
        block_id: Option<&str>,
        planned_seconds: i64,
        intent: Option<&str>,
        started_at: &str,
    ) -> AppResult<String> {
        let id = new_id();
        let now = now_iso();
        sqlx::query(
            "INSERT INTO focus_sessions
                (id, user_id, block_id, started_at, ended_at, planned_seconds, actual_seconds,
                 state, intent, distraction_count, created_at, updated_at)
             VALUES (?, ?, ?, ?, NULL, ?, 0, 'active', ?, 0, ?, ?)",
        )
        .bind(&id)
        .bind(user_id)
        .bind(block_id)
        .bind(started_at)
        .bind(planned_seconds)
        .bind(intent)
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(id)
    }

    async fn finalize_focus(
        &self,
        id: &str,
        ended_at: &str,
        actual_seconds: i64,
        state: FocusSessionState,
    ) -> AppResult<()> {
        sqlx::query(
            "UPDATE focus_sessions
             SET ended_at = ?, actual_seconds = ?, state = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(ended_at)
        .bind(actual_seconds)
        .bind(state.as_str())
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(())
    }

    async fn touch_focus(&self, id: &str, actual_seconds: i64) -> AppResult<()> {
        sqlx::query("UPDATE focus_sessions SET actual_seconds = ?, updated_at = ? WHERE id = ?")
            .bind(actual_seconds)
            .bind(now_iso())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(())
    }

    async fn start_break(
        &self,
        user_id: &str,
        block_id: Option<&str>,
        planned_seconds: i64,
        started_at: &str,
    ) -> AppResult<String> {
        let id = new_id();
        let now = now_iso();
        // 'partial' is the in-progress placeholder until finalized.
        sqlx::query(
            "INSERT INTO break_sessions
                (id, user_id, block_id, started_at, ended_at, planned_seconds, outcome, created_at, updated_at)
             VALUES (?, ?, ?, ?, NULL, ?, 'partial', ?, ?)",
        )
        .bind(&id)
        .bind(user_id)
        .bind(block_id)
        .bind(started_at)
        .bind(planned_seconds)
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(id)
    }

    async fn finalize_break(
        &self,
        id: &str,
        ended_at: &str,
        outcome: BreakOutcome,
    ) -> AppResult<()> {
        sqlx::query(
            "UPDATE break_sessions SET ended_at = ?, outcome = ?, updated_at = ? WHERE id = ?",
        )
        .bind(ended_at)
        .bind(outcome.as_str())
        .bind(now_iso())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(())
    }

    async fn focus_sessions_for_day(
        &self,
        user_id: &str,
        local_date: &str,
    ) -> AppResult<Vec<FocusSessionRow>> {
        let rows = sqlx::query(
            "SELECT id, block_id, started_at, ended_at, planned_seconds, actual_seconds, state,
                    intent, distraction_count
             FROM focus_sessions
             WHERE user_id = ? AND substr(started_at, 1, 10) = ?
             ORDER BY started_at",
        )
        .bind(user_id)
        .bind(local_date)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(rows
            .into_iter()
            .map(|r| FocusSessionRow {
                id: r.get("id"),
                block_id: r.get("block_id"),
                started_at: r.get("started_at"),
                ended_at: r.get("ended_at"),
                planned_seconds: r.get("planned_seconds"),
                actual_seconds: r.get("actual_seconds"),
                state: r.get("state"),
                intent: r.get("intent"),
                distraction_count: r.get::<i64, _>("distraction_count") as i32,
            })
            .collect())
    }

    async fn break_sessions_for_day(
        &self,
        user_id: &str,
        local_date: &str,
    ) -> AppResult<Vec<BreakSessionRow>> {
        let rows = sqlx::query(
            "SELECT id, block_id, started_at, ended_at, planned_seconds, outcome
             FROM break_sessions
             WHERE user_id = ? AND substr(started_at, 1, 10) = ?
             ORDER BY started_at",
        )
        .bind(user_id)
        .bind(local_date)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(rows
            .into_iter()
            .map(|r| BreakSessionRow {
                id: r.get("id"),
                block_id: r.get("block_id"),
                started_at: r.get("started_at"),
                ended_at: r.get("ended_at"),
                planned_seconds: r.get("planned_seconds"),
                outcome: r.get("outcome"),
            })
            .collect())
    }
}
