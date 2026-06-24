//! Pure block-lifecycle state machine.
//!
//! `Upcoming → Active → Completed`, with side-paths `Active → Skipped` and
//! `Active → Violated`. All transitions are total, pure functions — the engine
//! decides *when* to apply an action; this module decides *whether* the
//! transition is legal and what the resulting state is.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::entities::BlockState;

/// Actions that can drive a block between lifecycle states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub enum BlockAction {
    /// The wall clock entered this block's window.
    Activate,
    /// The block's window elapsed normally.
    Complete,
    /// The user (or engine) skipped the block.
    Skip,
    /// A violation ended the block abnormally.
    Violate,
}

/// A legal transition outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transition {
    pub from: BlockState,
    pub to: BlockState,
}

/// Apply an action to a state. Returns `Some(Transition)` for legal moves and
/// `None` when the action is not valid from the current state (idempotency: the
/// engine treats `None` as "nothing to do").
pub fn apply(state: BlockState, action: BlockAction) -> Option<Transition> {
    use BlockAction::*;
    use BlockState::*;

    let to = match (state, action) {
        (Upcoming, Activate) => Active,
        (Active, Complete) => Completed,
        (Active, Skip) => Skipped,
        (Active, Violate) => Violated,
        // Skipping a not-yet-started block is allowed (user opts out early).
        (Upcoming, Skip) => Skipped,
        // Everything else is a no-op (already terminal, or illegal).
        _ => return None,
    };

    Some(Transition { from: state, to })
}

/// Whether a state is terminal (no further transitions expected).
pub fn is_terminal(state: BlockState) -> bool {
    matches!(
        state,
        BlockState::Completed | BlockState::Skipped | BlockState::Violated
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use BlockState::*;

    #[test]
    fn happy_path() {
        let t = apply(Upcoming, BlockAction::Activate).unwrap();
        assert_eq!(t.to, Active);
        let t = apply(Active, BlockAction::Complete).unwrap();
        assert_eq!(t.to, Completed);
    }

    #[test]
    fn side_paths() {
        assert_eq!(apply(Active, BlockAction::Skip).unwrap().to, Skipped);
        assert_eq!(apply(Active, BlockAction::Violate).unwrap().to, Violated);
        assert_eq!(apply(Upcoming, BlockAction::Skip).unwrap().to, Skipped);
    }

    #[test]
    fn illegal_transitions_are_noops() {
        assert!(apply(Completed, BlockAction::Activate).is_none());
        assert!(apply(Upcoming, BlockAction::Complete).is_none());
        assert!(apply(Skipped, BlockAction::Violate).is_none());
        assert!(apply(Active, BlockAction::Activate).is_none()); // already active → idempotent
    }

    #[test]
    fn terminality() {
        assert!(!is_terminal(Upcoming));
        assert!(!is_terminal(Active));
        assert!(is_terminal(Completed));
        assert!(is_terminal(Skipped));
        assert!(is_terminal(Violated));
    }
}
