//! Port definitions: the trait boundaries between `application` and the outside
//! world. Infrastructure provides concrete adapters; the engine and command
//! handlers depend only on these traits (`Arc<dyn Port>`), never on infra types.

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::error::AppResult;
use crate::core::entities::{BreakOutcome, FocusSessionState, Schedule, ViolationKind};
use crate::core::time::Weekday;

// ---------------------------------------------------------------------------
// Clock
// ---------------------------------------------------------------------------

/// The current instant decomposed into the values the domain needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalNow {
    pub now_utc: DateTime<Utc>,
    /// Minutes since local midnight `[0, 1440)`.
    pub minute_of_day: i32,
    pub weekday: Weekday,
    pub local_date: NaiveDate,
}

/// A source of time. Injectable so the engine is testable without real clocks.
pub trait Clock: Send + Sync {
    /// The current instant decomposed into local components.
    fn local_now(&self) -> LocalNow;
}

// ---------------------------------------------------------------------------
// Persistence rows (application-owned DTOs; not tied to SQL)
// ---------------------------------------------------------------------------

/// A persisted focus-session row.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct FocusSessionRow {
    pub id: String,
    #[ts(optional)]
    pub block_id: Option<String>,
    pub started_at: String,
    #[ts(optional)]
    pub ended_at: Option<String>,
    pub planned_seconds: i64,
    pub actual_seconds: i64,
    pub state: String,
    #[ts(optional)]
    pub intent: Option<String>,
    pub distraction_count: i32,
}

/// A persisted break-session row.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct BreakSessionRow {
    pub id: String,
    #[ts(optional)]
    pub block_id: Option<String>,
    pub started_at: String,
    #[ts(optional)]
    pub ended_at: Option<String>,
    pub planned_seconds: i64,
    pub outcome: String,
}

/// A persisted per-day focus-score row.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct FocusScoreRow {
    pub local_date: String,
    pub score: i32,
    pub deep_work_planned_sec: i64,
    pub deep_work_actual_sec: i64,
    pub breaks_planned: i32,
    pub breaks_completed: i32,
    pub distraction_attempts: i32,
    pub violation_count: i32,
}

/// A persisted violation row.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct ViolationRow {
    pub id: String,
    pub kind: String,
    #[ts(optional)]
    pub block_id: Option<String>,
    pub severity: i32,
    pub score_delta: i32,
    pub occurred_at: String,
}

/// Input to record a new violation.
#[derive(Debug, Clone, PartialEq)]
pub struct NewViolation {
    pub kind: ViolationKind,
    pub block_id: Option<String>,
    pub severity: i32,
    pub score_delta: i32,
    pub detail_json: String,
}

/// A weekly template: 7 optional schedule ids, Monday..Sunday.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct WeeklyTemplate {
    pub id: String,
    pub name: String,
    pub days: [Option<String>; 7],
    pub is_active: bool,
}

// ---------------------------------------------------------------------------
// Repositories
// ---------------------------------------------------------------------------

/// Schedule + block + weekly-template persistence.
#[async_trait]
pub trait ScheduleRepository: Send + Sync {
    async fn list(&self, user_id: &str) -> AppResult<Vec<Schedule>>;
    async fn get(&self, id: &str) -> AppResult<Option<Schedule>>;
    async fn get_active(&self, user_id: &str) -> AppResult<Option<Schedule>>;
    /// Resolve the schedule that applies to `weekday` per the layered rule.
    async fn resolve_for_weekday(
        &self,
        user_id: &str,
        weekday: Weekday,
    ) -> AppResult<Option<Schedule>>;
    /// Insert or update a whole schedule (including its blocks).
    async fn save(&self, schedule: &Schedule) -> AppResult<()>;
    async fn delete(&self, id: &str) -> AppResult<()>;
    /// Duplicate a schedule (new ids, name suffixed "(copy)"). Returns the copy.
    async fn duplicate(&self, id: &str) -> AppResult<Schedule>;
    /// Make `id` the single active schedule for the user.
    async fn set_active(&self, user_id: &str, id: &str) -> AppResult<()>;
    async fn delete_block(&self, block_id: &str) -> AppResult<()>;
    async fn weekly_template_get(&self, user_id: &str) -> AppResult<Option<WeeklyTemplate>>;
    async fn weekly_template_set(&self, user_id: &str, template: &WeeklyTemplate) -> AppResult<()>;
}

/// Focus + break session persistence.
#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn start_focus(
        &self,
        user_id: &str,
        block_id: Option<&str>,
        planned_seconds: i64,
        intent: Option<&str>,
        started_at: &str,
    ) -> AppResult<String>;
    async fn finalize_focus(
        &self,
        id: &str,
        ended_at: &str,
        actual_seconds: i64,
        state: FocusSessionState,
    ) -> AppResult<()>;
    async fn touch_focus(&self, id: &str, actual_seconds: i64) -> AppResult<()>;
    async fn start_break(
        &self,
        user_id: &str,
        block_id: Option<&str>,
        planned_seconds: i64,
        started_at: &str,
    ) -> AppResult<String>;
    async fn finalize_break(
        &self,
        id: &str,
        ended_at: &str,
        outcome: BreakOutcome,
    ) -> AppResult<()>;
    async fn focus_sessions_for_day(
        &self,
        user_id: &str,
        local_date: &str,
    ) -> AppResult<Vec<FocusSessionRow>>;
    async fn break_sessions_for_day(
        &self,
        user_id: &str,
        local_date: &str,
    ) -> AppResult<Vec<BreakSessionRow>>;
}

/// Daily focus-score persistence.
#[async_trait]
pub trait ScoreRepository: Send + Sync {
    async fn upsert(&self, user_id: &str, row: &FocusScoreRow) -> AppResult<()>;
    async fn get_day(&self, user_id: &str, local_date: &str) -> AppResult<Option<FocusScoreRow>>;
    async fn get_range(&self, user_id: &str, from: &str, to: &str)
        -> AppResult<Vec<FocusScoreRow>>;
}

/// Violation persistence.
#[async_trait]
pub trait ViolationRepository: Send + Sync {
    async fn record(&self, user_id: &str, occurred_at: &str, v: &NewViolation) -> AppResult<()>;
    async fn list_for_day(&self, user_id: &str, local_date: &str) -> AppResult<Vec<ViolationRow>>;
    /// Sum of positive penalty points (|score_delta|) for non-distraction
    /// violations on a day, used by scoring.
    async fn penalty_total_for_day(&self, user_id: &str, local_date: &str) -> AppResult<i32>;
}

// ---------------------------------------------------------------------------
// Enforcement providers
// ---------------------------------------------------------------------------

/// Capability + activity report for an enforcement provider.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct ProviderStatus {
    pub name: String,
    pub active: bool,
    /// Whether real OS-level enforcement is in effect (false for mocks).
    pub enforcing: bool,
    pub blocked_count: i32,
}

/// Website blocking provider (PRD §F4). The trait hides the mechanism.
#[async_trait]
pub trait BlockProvider: Send + Sync {
    async fn block(&self, domains: &[String]) -> AppResult<()>;
    async fn unblock(&self) -> AppResult<()>;
    async fn status(&self) -> AppResult<ProviderStatus>;
}

/// Capability + activity report for the application blocker.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct AppProviderStatus {
    pub name: String,
    pub active: bool,
    pub enforcing: bool,
    /// Honest capability flag surfaced to the UI (PRD §F5).
    pub can_prevent_launch: bool,
    pub running_blocked: Vec<String>,
}

/// Application blocking provider (PRD §F5).
#[async_trait]
pub trait AppBlockProvider: Send + Sync {
    async fn detect_running(&self) -> AppResult<Vec<String>>;
    async fn close(&self, app: &str) -> AppResult<()>;
    async fn prevent_launch(&self, apps: &[String]) -> AppResult<()>;
    async fn status(&self) -> AppResult<AppProviderStatus>;
}

/// Break completion verification (PRD §F6). MVP: only `ManualVerifier`.
#[async_trait]
pub trait BreakVerifier: Send + Sync {
    /// Whether the break may be marked complete given elapsed/required seconds.
    async fn can_complete(&self, elapsed_seconds: i64, required_seconds: i64) -> bool;
    fn name(&self) -> &'static str;
}

/// OS notification port (PRD §F10).
#[async_trait]
pub trait NotificationService: Send + Sync {
    async fn notify(&self, title: &str, body: &str) -> AppResult<()>;
    /// Toggle whether notifications are delivered (settings-driven).
    fn set_enabled(&self, enabled: bool);
}
