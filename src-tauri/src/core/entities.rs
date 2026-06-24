//! Core domain entities and the pure schedule-resolution services.
//!
//! Entities are plain data; the functions here are pure (no I/O). Persistence
//! and timing are concerns of the outer layers.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::error::{DomainError, DomainResult};
use super::time::{TimeOfDay, Weekday, MINUTES_PER_DAY};

/// The semantic category of a schedule block. Serialized to the DB `kind` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub enum BlockKind {
    /// Focused, enforced deep-work block.
    DeepWork,
    /// A mandatory rest block with an enforced overlay.
    Break,
    /// Generic working time (meetings, admin) — usually unenforced.
    Work,
    /// Routine (meals, commute, chores).
    Routine,
    /// Sleep.
    Sleep,
    /// Anything user-defined.
    Custom,
}

impl BlockKind {
    /// The DB/string representation.
    pub fn as_str(self) -> &'static str {
        match self {
            BlockKind::DeepWork => "deep_work",
            BlockKind::Break => "break",
            BlockKind::Work => "work",
            BlockKind::Routine => "routine",
            BlockKind::Sleep => "sleep",
            BlockKind::Custom => "custom",
        }
    }

    /// Parse from the DB/string representation.
    pub fn parse(s: &str) -> DomainResult<Self> {
        match s {
            "deep_work" => Ok(BlockKind::DeepWork),
            "break" => Ok(BlockKind::Break),
            "work" => Ok(BlockKind::Work),
            "routine" => Ok(BlockKind::Routine),
            "sleep" => Ok(BlockKind::Sleep),
            "custom" => Ok(BlockKind::Custom),
            other => Err(DomainError::InvalidEnum {
                kind: "BlockKind",
                value: other.to_string(),
            }),
        }
    }
}

/// Lifecycle state of a block within the running day.
///
/// `Upcoming → Active → Completed`, with side-paths `Active → Skipped` and
/// `Active → Violated`. These transitions are produced by pure functions; the
/// engine attaches side effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub enum BlockState {
    /// Not yet started today.
    Upcoming,
    /// Currently the active block.
    Active,
    /// Ran to completion.
    Completed,
    /// User skipped it.
    Skipped,
    /// Ended with a recorded violation.
    Violated,
}

/// State of a real focus session row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub enum FocusSessionState {
    Active,
    Completed,
    Aborted,
}

impl FocusSessionState {
    pub fn as_str(self) -> &'static str {
        match self {
            FocusSessionState::Active => "active",
            FocusSessionState::Completed => "completed",
            FocusSessionState::Aborted => "aborted",
        }
    }
}

/// Compliance outcome of a real break session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub enum BreakOutcome {
    Completed,
    Skipped,
    Partial,
}

impl BreakOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            BreakOutcome::Completed => "completed",
            BreakOutcome::Skipped => "skipped",
            BreakOutcome::Partial => "partial",
        }
    }
}

/// Categories of recorded rule breaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub enum ViolationKind {
    SkippedBreak,
    DistractionAttempt,
    LeftFocus,
    AbortedSession,
}

impl ViolationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ViolationKind::SkippedBreak => "skipped_break",
            ViolationKind::DistractionAttempt => "distraction_attempt",
            ViolationKind::LeftFocus => "left_focus",
            ViolationKind::AbortedSession => "aborted_session",
        }
    }

    pub fn parse(s: &str) -> DomainResult<Self> {
        match s {
            "skipped_break" => Ok(ViolationKind::SkippedBreak),
            "distraction_attempt" => Ok(ViolationKind::DistractionAttempt),
            "left_focus" => Ok(ViolationKind::LeftFocus),
            "aborted_session" => Ok(ViolationKind::AbortedSession),
            other => Err(DomainError::InvalidEnum {
                kind: "ViolationKind",
                value: other.to_string(),
            }),
        }
    }
}

/// An ordered time block within a schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct ScheduleBlock {
    pub id: String,
    pub schedule_id: String,
    pub label: String,
    pub kind: BlockKind,
    /// Minutes from local midnight, `[0, 1440)`.
    pub start_minute: i32,
    /// Minutes from local midnight, `(start, 1440]`.
    pub end_minute: i32,
    pub enforce: bool,
    #[ts(optional)]
    pub intent: Option<String>,
    pub sort_order: i32,
}

impl ScheduleBlock {
    /// Duration of the block in minutes.
    pub fn duration_minutes(&self) -> i32 {
        self.end_minute - self.start_minute
    }

    /// Duration in seconds.
    pub fn duration_seconds(&self) -> i64 {
        self.duration_minutes() as i64 * 60
    }

    /// Whether `minute_of_day` falls inside `[start, end)`.
    pub fn contains(&self, minute_of_day: i32) -> bool {
        minute_of_day >= self.start_minute && minute_of_day < self.end_minute
    }

    /// Validate this block in isolation (range + non-empty label).
    pub fn validate(&self) -> DomainResult<()> {
        if self.label.trim().is_empty() {
            return Err(DomainError::EmptyField { field: "label" });
        }
        let valid_range = self.start_minute >= 0
            && self.start_minute < MINUTES_PER_DAY
            && self.end_minute > self.start_minute
            && self.end_minute <= MINUTES_PER_DAY;
        if !valid_range {
            return Err(DomainError::InvalidBlockRange {
                start: self.start_minute,
                end: self.end_minute,
            });
        }
        Ok(())
    }

    /// Seconds remaining in this block given the current minute-of-day.
    /// Clamped to `[0, duration]`.
    pub fn seconds_remaining(&self, minute_of_day: i32) -> i64 {
        if minute_of_day < self.start_minute {
            self.duration_seconds()
        } else if minute_of_day >= self.end_minute {
            0
        } else {
            (self.end_minute - minute_of_day) as i64 * 60
        }
    }

    /// Second-accurate seconds remaining: like [`Self::seconds_remaining`] but
    /// subtracts the seconds already elapsed into the current minute, giving a
    /// value that counts down every second instead of once per minute. Block
    /// boundaries are minute-aligned, so `second_of_minute` (`0..=59`) refines
    /// within the active minute. Clamped to `[0, duration]`.
    pub fn seconds_remaining_at(&self, minute_of_day: i32, second_of_minute: i32) -> i64 {
        let now = minute_of_day as i64 * 60 + second_of_minute.clamp(0, 59) as i64;
        let end = self.end_minute as i64 * 60;
        (end - now).clamp(0, self.duration_seconds())
    }

    /// Second-accurate seconds until this block *starts* (0 once it has begun).
    /// Used to count down to an upcoming block (e.g. a break about to start).
    pub fn seconds_until_start(&self, minute_of_day: i32, second_of_minute: i32) -> i64 {
        let now = minute_of_day as i64 * 60 + second_of_minute.clamp(0, 59) as i64;
        let start = self.start_minute as i64 * 60;
        (start - now).max(0)
    }
}

/// A named daily plan with its ordered blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct Schedule {
    pub id: String,
    pub user_id: String,
    pub name: String,
    #[ts(optional)]
    pub description: Option<String>,
    pub is_template: bool,
    pub is_active: bool,
    #[ts(optional)]
    pub color: Option<String>,
    pub blocks: Vec<ScheduleBlock>,
}

impl Schedule {
    /// Validate every block and reject overlaps. Blocks may have gaps.
    pub fn validate(&self) -> DomainResult<()> {
        if self.name.trim().is_empty() {
            return Err(DomainError::EmptyField { field: "name" });
        }
        for b in &self.blocks {
            b.validate()?;
        }
        validate_no_overlaps(&self.blocks)?;
        Ok(())
    }

    /// Blocks sorted by start time.
    pub fn sorted_blocks(&self) -> Vec<ScheduleBlock> {
        let mut v = self.blocks.clone();
        v.sort_by_key(|b| b.start_minute);
        v
    }
}

/// Reject overlapping blocks. Touching boundaries (`end == next.start`) are allowed.
pub fn validate_no_overlaps(blocks: &[ScheduleBlock]) -> DomainResult<()> {
    let mut sorted: Vec<&ScheduleBlock> = blocks.iter().collect();
    sorted.sort_by_key(|b| b.start_minute);
    for pair in sorted.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if b.start_minute < a.end_minute {
            return Err(DomainError::OverlappingBlocks {
                a: a.label.clone(),
                a_start: a.start_minute,
                a_end: a.end_minute,
                b: b.label.clone(),
                b_start: b.start_minute,
                b_end: b.end_minute,
            });
        }
    }
    Ok(())
}

/// **Domain service:** which block is active at `minute_of_day`.
///
/// Returns the first block (by start time) that contains the instant, or
/// `None` for unscheduled gaps. Assumes non-overlapping blocks (validated
/// elsewhere); if they overlap the earliest-starting one wins.
pub fn active_block_at(blocks: &[ScheduleBlock], minute_of_day: i32) -> Option<ScheduleBlock> {
    let mut sorted: Vec<&ScheduleBlock> = blocks.iter().collect();
    sorted.sort_by_key(|b| b.start_minute);
    sorted
        .into_iter()
        .find(|b| b.contains(minute_of_day))
        .cloned()
}

/// **Domain service:** the next upcoming block after `minute_of_day`, if any.
pub fn next_block_after(blocks: &[ScheduleBlock], minute_of_day: i32) -> Option<ScheduleBlock> {
    let mut sorted: Vec<&ScheduleBlock> = blocks.iter().collect();
    sorted.sort_by_key(|b| b.start_minute);
    sorted
        .into_iter()
        .find(|b| b.start_minute > minute_of_day)
        .cloned()
}

/// Inputs needed to resolve which schedule applies to a given weekday.
///
/// This mirrors the persisted resolution rule without binding to the DB:
/// active weekly-template weekday assignment → highest-priority matching
/// recurrence → the single active schedule.
#[derive(Debug, Clone, Default)]
pub struct ScheduleResolutionInput {
    /// The active weekly template's assignment for the target weekday, if any.
    pub weekly_template_schedule_id: Option<String>,
    /// Candidate recurrence rows matching the target weekday: `(schedule_id, priority)`.
    pub matching_recurrences: Vec<(String, i32)>,
    /// The single `schedules.is_active = 1` schedule id, if any.
    pub active_schedule_id: Option<String>,
}

/// **Domain service:** resolve the schedule id for a weekday from layered inputs.
///
/// `weekday` is accepted for symmetry / future per-day logic and to make call
/// sites explicit about which day is being resolved.
pub fn resolve_schedule_id(_weekday: Weekday, input: &ScheduleResolutionInput) -> Option<String> {
    if let Some(id) = &input.weekly_template_schedule_id {
        return Some(id.clone());
    }
    if let Some((id, _)) = input
        .matching_recurrences
        .iter()
        .max_by_key(|(_, prio)| *prio)
    {
        return Some(id.clone());
    }
    input.active_schedule_id.clone()
}

/// Helper used by the engine to turn a `TimeOfDay` into the active block.
pub fn active_block_at_time(blocks: &[ScheduleBlock], t: TimeOfDay) -> Option<ScheduleBlock> {
    active_block_at(blocks, t.minutes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blk(id: &str, kind: BlockKind, start: i32, end: i32) -> ScheduleBlock {
        ScheduleBlock {
            id: id.to_string(),
            schedule_id: "s1".to_string(),
            label: format!("Block {id}"),
            kind,
            start_minute: start,
            end_minute: end,
            enforce: true,
            intent: None,
            sort_order: 0,
        }
    }

    #[test]
    fn block_kind_roundtrip() {
        for k in [
            BlockKind::DeepWork,
            BlockKind::Break,
            BlockKind::Work,
            BlockKind::Routine,
            BlockKind::Sleep,
            BlockKind::Custom,
        ] {
            assert_eq!(BlockKind::parse(k.as_str()).unwrap(), k);
        }
        assert!(BlockKind::parse("nope").is_err());
    }

    #[test]
    fn active_block_resolution_and_gaps() {
        let blocks = vec![
            blk("a", BlockKind::DeepWork, 540, 660), // 09:00-11:00
            blk("b", BlockKind::Break, 660, 690),    // 11:00-11:30
            blk("c", BlockKind::Work, 700, 760),     // 11:40-12:40 (gap 11:30-11:40)
        ];
        assert_eq!(active_block_at(&blocks, 600).unwrap().id, "a");
        assert_eq!(active_block_at(&blocks, 660).unwrap().id, "b"); // boundary belongs to next
        assert_eq!(active_block_at(&blocks, 695), None); // in the gap
        assert_eq!(active_block_at(&blocks, 759).unwrap().id, "c");
        assert_eq!(active_block_at(&blocks, 760), None); // end is exclusive
    }

    #[test]
    fn next_block_lookup() {
        let blocks = vec![
            blk("a", BlockKind::DeepWork, 540, 660),
            blk("b", BlockKind::Break, 660, 690),
        ];
        assert_eq!(next_block_after(&blocks, 600).unwrap().id, "b");
        assert_eq!(next_block_after(&blocks, 660), None);
    }

    #[test]
    fn seconds_remaining_clamps() {
        let b = blk("a", BlockKind::DeepWork, 540, 600); // 60 min
        assert_eq!(b.seconds_remaining(500), 3600); // before → full
        assert_eq!(b.seconds_remaining(540), 3600);
        assert_eq!(b.seconds_remaining(570), 1800); // halfway
        assert_eq!(b.seconds_remaining(600), 0); // at end
        assert_eq!(b.seconds_remaining(999), 0); // after
    }

    #[test]
    fn seconds_remaining_at_counts_by_second() {
        let b = blk("a", BlockKind::DeepWork, 540, 600); // 60 min = 3600s
        assert_eq!(b.seconds_remaining_at(540, 0), 3600); // exact start
        assert_eq!(b.seconds_remaining_at(540, 1), 3599); // 1s in
        assert_eq!(b.seconds_remaining_at(570, 30), 1770); // halfway + 30s
        assert_eq!(b.seconds_remaining_at(599, 59), 1); // final second
        assert_eq!(b.seconds_remaining_at(600, 0), 0); // at end
        assert_eq!(b.seconds_remaining_at(500, 0), 3600); // before → full (clamped)
    }

    #[test]
    fn seconds_until_start_counts_down() {
        let b = blk("a", BlockKind::Break, 600, 630);
        assert_eq!(b.seconds_until_start(540, 0), 3600); // 60 min out
        assert_eq!(b.seconds_until_start(599, 0), 60); // 1 min out
        assert_eq!(b.seconds_until_start(599, 30), 30); // 30s out
        assert_eq!(b.seconds_until_start(600, 0), 0); // started
        assert_eq!(b.seconds_until_start(700, 0), 0); // long past
    }

    #[test]
    fn overlap_detection() {
        let ok = vec![
            blk("a", BlockKind::DeepWork, 540, 660),
            blk("b", BlockKind::Break, 660, 690), // touching is fine
        ];
        assert!(validate_no_overlaps(&ok).is_ok());

        let bad = vec![
            blk("a", BlockKind::DeepWork, 540, 660),
            blk("b", BlockKind::Break, 650, 690), // overlaps by 10 min
        ];
        assert!(matches!(
            validate_no_overlaps(&bad),
            Err(DomainError::OverlappingBlocks { .. })
        ));
    }

    #[test]
    fn block_validation_rejects_bad_range_and_empty_label() {
        let mut b = blk("a", BlockKind::DeepWork, 540, 600);
        assert!(b.validate().is_ok());
        b.label = "  ".to_string();
        assert!(matches!(
            b.validate(),
            Err(DomainError::EmptyField { field: "label" })
        ));
        let bad = blk("x", BlockKind::DeepWork, 600, 540);
        assert!(matches!(
            bad.validate(),
            Err(DomainError::InvalidBlockRange { .. })
        ));
    }

    #[test]
    fn empty_schedule_has_no_active_block() {
        assert_eq!(active_block_at(&[], 600), None);
        assert_eq!(next_block_after(&[], 600), None);
    }

    #[test]
    fn schedule_resolution_precedence() {
        // weekly template wins over everything
        let input = ScheduleResolutionInput {
            weekly_template_schedule_id: Some("weekly".into()),
            matching_recurrences: vec![("rec".into(), 99)],
            active_schedule_id: Some("active".into()),
        };
        assert_eq!(
            resolve_schedule_id(Weekday::Monday, &input).as_deref(),
            Some("weekly")
        );

        // else highest-priority recurrence
        let input = ScheduleResolutionInput {
            weekly_template_schedule_id: None,
            matching_recurrences: vec![("low".into(), 1), ("high".into(), 5)],
            active_schedule_id: Some("active".into()),
        };
        assert_eq!(
            resolve_schedule_id(Weekday::Tuesday, &input).as_deref(),
            Some("high")
        );

        // else the active schedule
        let input = ScheduleResolutionInput {
            weekly_template_schedule_id: None,
            matching_recurrences: vec![],
            active_schedule_id: Some("active".into()),
        };
        assert_eq!(
            resolve_schedule_id(Weekday::Sunday, &input).as_deref(),
            Some("active")
        );

        // nothing → None
        assert_eq!(
            resolve_schedule_id(Weekday::Sunday, &ScheduleResolutionInput::default()),
            None
        );
    }
}
