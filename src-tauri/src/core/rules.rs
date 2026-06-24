//! Data-driven consequence rule engine (PRD §F7).
//!
//! A rule is `(trigger, effect)`. Rules are expressed as **data** in
//! [`default_rules`], never as scattered `if` branches, so a new consequence is
//! added in exactly one place (plus its unit test). The engine looks up the
//! effect for a triggering [`ViolationKind`] and turns it into a violation record.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::entities::ViolationKind;

/// The consequence applied when a rule fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct RuleEffect {
    /// Score delta to apply (negative = penalty). Stored on the violation row.
    pub score_delta: i32,
    /// Severity 1..=3.
    pub severity: i32,
    /// Whether to surface a user-facing warning.
    pub warn: bool,
}

/// A single consequence rule: when `trigger` occurs, apply `effect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub trigger: ViolationKind,
    pub effect: RuleEffect,
}

/// The MVP rule set. **Add new rules here only.**
pub fn default_rules() -> Vec<Rule> {
    vec![
        Rule {
            trigger: ViolationKind::SkippedBreak,
            effect: RuleEffect {
                score_delta: -10,
                severity: 2,
                warn: true,
            },
        },
        Rule {
            trigger: ViolationKind::AbortedSession,
            effect: RuleEffect {
                score_delta: -15,
                severity: 3,
                warn: true,
            },
        },
        Rule {
            trigger: ViolationKind::DistractionAttempt,
            effect: RuleEffect {
                score_delta: -2,
                severity: 1,
                warn: false,
            },
        },
        Rule {
            trigger: ViolationKind::LeftFocus,
            effect: RuleEffect {
                score_delta: -5,
                severity: 2,
                warn: true,
            },
        },
    ]
}

/// Find the effect for a triggering violation kind within a rule set.
pub fn effect_for(rules: &[Rule], kind: ViolationKind) -> Option<RuleEffect> {
    rules.iter().find(|r| r.trigger == kind).map(|r| r.effect)
}

/// Convenience: evaluate against the default rule set.
pub fn evaluate(kind: ViolationKind) -> Option<RuleEffect> {
    effect_for(&default_rules(), kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mvp_rules_have_expected_deltas() {
        assert_eq!(
            evaluate(ViolationKind::SkippedBreak).unwrap().score_delta,
            -10
        );
        assert_eq!(
            evaluate(ViolationKind::AbortedSession).unwrap().score_delta,
            -15
        );
        assert_eq!(
            evaluate(ViolationKind::DistractionAttempt)
                .unwrap()
                .score_delta,
            -2
        );
    }

    #[test]
    fn every_violation_kind_has_a_rule() {
        for k in [
            ViolationKind::SkippedBreak,
            ViolationKind::AbortedSession,
            ViolationKind::DistractionAttempt,
            ViolationKind::LeftFocus,
        ] {
            assert!(evaluate(k).is_some(), "missing rule for {k:?}");
        }
    }

    #[test]
    fn severity_is_in_range() {
        for rule in default_rules() {
            assert!((1..=3).contains(&rule.effect.severity));
        }
    }

    #[test]
    fn adding_a_rule_is_localized() {
        // A custom rule set demonstrates the engine is data-driven: callers can
        // supply their own rules without touching the lookup logic.
        let custom = vec![Rule {
            trigger: ViolationKind::LeftFocus,
            effect: RuleEffect {
                score_delta: -1,
                severity: 1,
                warn: false,
            },
        }];
        assert_eq!(
            effect_for(&custom, ViolationKind::LeftFocus)
                .unwrap()
                .score_delta,
            -1
        );
        assert!(effect_for(&custom, ViolationKind::SkippedBreak).is_none());
    }
}
