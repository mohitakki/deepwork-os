//! Use-case services: orchestration that sits above repositories but is not the
//! engine. Holds the shared port handles and implements schedule use-cases and
//! analytics aggregation (all aggregation happens in Rust, per the PRD).

use std::sync::Arc;

use serde::Serialize;
use ts_rs::TS;

use super::error::{AppError, AppResult};
use super::ports::{
    AppBlockProvider, BlockProvider, FocusScoreRow, NotificationService, ScheduleRepository,
    ScoreRepository, SessionRepository, ViolationRepository,
};
use crate::core::entities::Schedule;

/// Bundle of port handles shared by the IPC command layer.
#[derive(Clone)]
pub struct AppServices {
    pub schedules: Arc<dyn ScheduleRepository>,
    pub sessions: Arc<dyn SessionRepository>,
    pub scores: Arc<dyn ScoreRepository>,
    pub violations: Arc<dyn ViolationRepository>,
    pub blocker: Arc<dyn BlockProvider>,
    pub app_blocker: Arc<dyn AppBlockProvider>,
    pub notifier: Arc<dyn NotificationService>,
    pub user_id: String,
}

/// A high-level summary for the dashboard / analytics overview.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct AnalyticsOverview {
    pub today_score: i32,
    pub week_avg_score: i32,
    pub deep_work_hours_today: f64,
    pub current_streak_days: i32,
    pub recent: Vec<FocusScoreRow>,
}

impl AppServices {
    /// Validate and persist a schedule (insert or update).
    pub async fn save_schedule(&self, schedule: &Schedule) -> AppResult<()> {
        schedule.validate()?;
        self.schedules.save(schedule).await
    }

    /// Duplicate a schedule, returning the independent copy.
    pub async fn duplicate_schedule(&self, id: &str) -> AppResult<Schedule> {
        self.schedules.duplicate(id).await
    }

    /// Aggregate the analytics overview for a given local date and a recent window.
    pub async fn analytics_overview(
        &self,
        today: &str,
        window_from: &str,
    ) -> AppResult<AnalyticsOverview> {
        let recent = self
            .scores
            .get_range(&self.user_id, window_from, today)
            .await?;

        let today_score = recent
            .iter()
            .find(|r| r.local_date == today)
            .map(|r| r.score)
            .unwrap_or(100);

        let week_avg_score = if recent.is_empty() {
            today_score
        } else {
            (recent.iter().map(|r| r.score as i64).sum::<i64>() / recent.len() as i64) as i32
        };

        let deep_work_hours_today = recent
            .iter()
            .find(|r| r.local_date == today)
            .map(|r| r.deep_work_actual_sec as f64 / 3600.0)
            .unwrap_or(0.0);

        let current_streak_days = compute_streak(&recent, today);

        Ok(AnalyticsOverview {
            today_score,
            week_avg_score,
            deep_work_hours_today,
            current_streak_days,
            recent,
        })
    }

    /// Fetch a raw score range for charts.
    pub async fn analytics_range(&self, from: &str, to: &str) -> AppResult<Vec<FocusScoreRow>> {
        self.scores.get_range(&self.user_id, from, to).await
    }

    /// Resolve the active user's id or error.
    pub fn require_user(&self) -> AppResult<&str> {
        if self.user_id.is_empty() {
            Err(AppError::Internal("no active user".into()))
        } else {
            Ok(&self.user_id)
        }
    }
}

/// Count consecutive days ending at `today` with a score ≥ 70 (a "good" day).
fn compute_streak(rows: &[FocusScoreRow], today: &str) -> i32 {
    use std::collections::HashMap;
    const GOOD: i32 = 70;
    let by_date: HashMap<&str, i32> = rows
        .iter()
        .map(|r| (r.local_date.as_str(), r.score))
        .collect();

    let Ok(mut date) = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d") else {
        return 0;
    };
    let mut streak = 0;
    while let Some(&score) = by_date.get(date.format("%Y-%m-%d").to_string().as_str()) {
        if score >= GOOD {
            streak += 1;
            date = date.pred_opt().unwrap_or(date);
        } else {
            break;
        }
    }
    streak
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(date: &str, score: i32) -> FocusScoreRow {
        FocusScoreRow {
            local_date: date.to_string(),
            score,
            deep_work_planned_sec: 0,
            deep_work_actual_sec: 0,
            breaks_planned: 0,
            breaks_completed: 0,
            distraction_attempts: 0,
            violation_count: 0,
        }
    }

    #[test]
    fn streak_counts_consecutive_good_days() {
        let rows = vec![
            row("2026-06-21", 80),
            row("2026-06-22", 75),
            row("2026-06-23", 90),
        ];
        assert_eq!(compute_streak(&rows, "2026-06-23"), 3);
    }

    #[test]
    fn streak_breaks_on_bad_day() {
        let rows = vec![
            row("2026-06-21", 80),
            row("2026-06-22", 50), // bad
            row("2026-06-23", 90),
        ];
        assert_eq!(compute_streak(&rows, "2026-06-23"), 1);
    }

    #[test]
    fn streak_zero_when_today_missing() {
        let rows = vec![row("2026-06-21", 80)];
        assert_eq!(compute_streak(&rows, "2026-06-23"), 0);
    }
}
