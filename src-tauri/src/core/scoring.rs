//! Pure focus-score calculation.
//!
//! Produces a `0..=100` score for a single local day. All tunable weights live
//! in the [`weights`] constant block so they can be adjusted in exactly one
//! place (PRD §F8). The function is total and deterministic.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Tunable scoring weights and penalties. Documented and centralized.
pub mod weights {
    /// Weight of the deep-work completion ratio in the base score.
    pub const DEEP_WORK_WEIGHT: f64 = 0.6;
    /// Weight of the break-compliance ratio in the base score.
    pub const BREAK_WEIGHT: f64 = 0.4;
    /// Penalty points subtracted per distraction attempt.
    pub const DISTRACTION_PENALTY_EACH: i32 = 2;
    /// Maximum total penalty from distraction attempts.
    pub const DISTRACTION_PENALTY_CAP: i32 = 20;
    /// Inclusive score bounds.
    pub const MIN_SCORE: i32 = 0;
    pub const MAX_SCORE: i32 = 100;
}

/// The component metrics a day's score is derived from. Mirrors the mutable
/// columns of `focus_scores` plus an aggregate violation penalty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct ScoreInput {
    pub deep_work_planned_sec: i64,
    pub deep_work_actual_sec: i64,
    pub breaks_planned: i32,
    pub breaks_completed: i32,
    pub distraction_attempts: i32,
    /// Total positive penalty points from non-distraction violations
    /// (e.g. skipped break = 10, aborted session = 15). Supplied by the rules layer.
    pub violation_penalty: i32,
}

/// Ratio in `[0, 1]`. When nothing is planned the ratio is `1.0` (there was
/// nothing to fail at), so an empty day is not penalized.
fn ratio(actual: f64, planned: f64) -> f64 {
    if planned <= 0.0 {
        1.0
    } else {
        (actual / planned).clamp(0.0, 1.0)
    }
}

/// Compute the `0..=100` daily focus score from its components.
pub fn compute_score(input: &ScoreInput) -> i32 {
    let dw = ratio(
        input.deep_work_actual_sec as f64,
        input.deep_work_planned_sec as f64,
    );
    let br = ratio(input.breaks_completed as f64, input.breaks_planned as f64);

    let base = 100.0 * (weights::DEEP_WORK_WEIGHT * dw + weights::BREAK_WEIGHT * br);
    let base = base.round() as i32;

    let distraction_penalty = (input.distraction_attempts.max(0)
        * weights::DISTRACTION_PENALTY_EACH)
        .min(weights::DISTRACTION_PENALTY_CAP);

    let raw = base - distraction_penalty - input.violation_penalty.max(0);
    raw.clamp(weights::MIN_SCORE, weights::MAX_SCORE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfect_day_is_100() {
        let input = ScoreInput {
            deep_work_planned_sec: 4 * 3600,
            deep_work_actual_sec: 4 * 3600,
            breaks_planned: 3,
            breaks_completed: 3,
            distraction_attempts: 0,
            violation_penalty: 0,
        };
        assert_eq!(compute_score(&input), 100);
    }

    #[test]
    fn empty_day_is_100_not_zero() {
        // Nothing planned → nothing to fail.
        assert_eq!(compute_score(&ScoreInput::default()), 100);
    }

    #[test]
    fn skipped_break_and_aborted_session_is_deterministic() {
        // 4h planned deep work, 1h lost to an aborted session → 3h actual.
        // 4 breaks planned, 3 completed (one skipped).
        // Penalties: skipped break (10) + aborted session (15) = 25.
        let input = ScoreInput {
            deep_work_planned_sec: 4 * 3600,
            deep_work_actual_sec: 3 * 3600,
            breaks_planned: 4,
            breaks_completed: 3,
            distraction_attempts: 0,
            violation_penalty: 25,
        };
        // dw = 0.75, br = 0.75 → base = round(100*(0.45+0.30)) = 75; 75 - 0 - 25 = 50.
        assert_eq!(compute_score(&input), 50);
    }

    #[test]
    fn distraction_penalty_caps() {
        let input = ScoreInput {
            deep_work_planned_sec: 3600,
            deep_work_actual_sec: 3600,
            breaks_planned: 1,
            breaks_completed: 1,
            distraction_attempts: 100, // would be 200 pts uncapped
            violation_penalty: 0,
        };
        // base 100 - cap 20 = 80.
        assert_eq!(compute_score(&input), 80);
    }

    #[test]
    fn score_clamps_to_zero() {
        let input = ScoreInput {
            deep_work_planned_sec: 3600,
            deep_work_actual_sec: 0,
            breaks_planned: 1,
            breaks_completed: 0,
            distraction_attempts: 0,
            violation_penalty: 999,
        };
        assert_eq!(compute_score(&input), 0);
    }

    #[test]
    fn partial_ratios() {
        let input = ScoreInput {
            deep_work_planned_sec: 7200,
            deep_work_actual_sec: 3600, // 0.5
            breaks_planned: 2,
            breaks_completed: 1, // 0.5
            distraction_attempts: 0,
            violation_penalty: 0,
        };
        // round(100*(0.3+0.2)) = 50.
        assert_eq!(compute_score(&input), 50);
    }
}
