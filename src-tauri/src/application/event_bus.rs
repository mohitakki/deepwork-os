//! In-process event bus and the normative [`DomainEvent`] enum.
//!
//! The engine broadcasts [`DomainEvent`]s; the IPC layer subscribes and
//! re-emits them to the frontend. A `tokio::sync::broadcast` channel allows
//! multiple independent subscribers (IPC, notifications, future AI).

use serde::Serialize;
use tokio::sync::broadcast;
use ts_rs::TS;

use crate::core::entities::{BlockState, ScheduleBlock, ViolationKind};

/// Default broadcast channel capacity. Slow subscribers lag rather than block.
pub const EVENT_CHANNEL_CAPACITY: usize = 256;

/// A reactive snapshot of engine-owned state, sent on every tick and on change.
/// This is the single source of truth the frontend renders.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct EngineSnapshot {
    /// Whether the engine tick loop is actively evaluating.
    pub running: bool,
    /// The resolved active schedule id for today, if any.
    #[ts(optional)]
    pub schedule_id: Option<String>,
    /// The currently active block, if any (None during gaps).
    #[ts(optional)]
    pub current_block: Option<ScheduleBlock>,
    /// Lifecycle state of the current block.
    #[ts(optional)]
    pub block_state: Option<BlockState>,
    /// Seconds remaining in the current block (engine-authoritative).
    pub seconds_remaining: i64,
    /// The next upcoming block today, if any.
    #[ts(optional)]
    pub next_block: Option<ScheduleBlock>,
    /// Second-accurate seconds until `next_block` starts (0 if none). Lets the
    /// UI count down to the next block (e.g. an upcoming break).
    pub seconds_to_next_block: i64,
    /// Today's focus score `0..=100`.
    pub today_score: i32,
    /// Current local minute-of-day (for UI reconciliation).
    pub minute_of_day: i32,
}

impl Default for EngineSnapshot {
    fn default() -> Self {
        Self {
            running: false,
            schedule_id: None,
            current_block: None,
            block_state: None,
            seconds_remaining: 0,
            next_block: None,
            seconds_to_next_block: 0,
            today_score: 100,
            minute_of_day: 0,
        }
    }
}

/// Normative engine domain events (PRD §4.3). Names are part of the contract.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub enum DomainEvent {
    BlockUpserted {
        schedule_id: String,
    },
    BlockActivated {
        block: ScheduleBlock,
    },
    BlockEnded {
        block_id: String,
    },
    BlockTransition {
        #[ts(optional)]
        from: Option<String>,
        #[ts(optional)]
        to: Option<String>,
    },
    DeepWorkStarted {
        session_id: String,
        block_id: String,
    },
    DeepWorkEnded {
        session_id: String,
        block_id: String,
    },
    BreakStarted {
        session_id: String,
        block_id: String,
    },
    /// An enforced *away-from-screen* block (e.g. an enforced routine like
    /// "Dinner") began: the UI covers every screen with a defeatable lock
    /// overlay so the user actually steps away, not just has sites blocked.
    ScreenLockStarted {
        block_id: String,
        label: String,
    },
    /// The screen lock should be dismissed — the block ended or the user
    /// overrode it.
    ScreenLockEnded {
        block_id: String,
    },
    /// An upcoming break is about to begin (warning window before it starts), so
    /// the user can reach a stopping point. Emitted once per upcoming break.
    BreakStarting {
        block_id: String,
        seconds_until: i64,
    },
    BreakEnding {
        block_id: String,
        seconds_left: i64,
    },
    BreakCompleted {
        session_id: String,
    },
    BreakSkipped {
        session_id: String,
    },
    ViolationRecorded {
        kind: ViolationKind,
        score_delta: i32,
    },
    ScheduleCompleted {
        schedule_id: String,
    },
    FocusScoreUpdated {
        score: i32,
    },
    EnforcementChanged {
        active: bool,
        providers: Vec<String>,
    },
    /// Heartbeat carrying the latest snapshot.
    Tick {
        snapshot: EngineSnapshot,
    },
}

/// A clonable handle to publish events.
#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<DomainEvent>,
}

impl EventBus {
    /// Create a new bus with the default capacity.
    pub fn new() -> Self {
        let (tx, _rx) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        Self { tx }
    }

    /// Publish an event. Errors (no subscribers) are intentionally ignored.
    pub fn publish(&self, event: DomainEvent) {
        let _ = self.tx.send(event);
    }

    /// Subscribe to the event stream.
    pub fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.tx.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn publish_and_receive() {
        let bus = EventBus::new();
        let mut rx = bus.subscribe();
        bus.publish(DomainEvent::FocusScoreUpdated { score: 88 });
        let ev = rx.recv().await.unwrap();
        match ev {
            DomainEvent::FocusScoreUpdated { score } => assert_eq!(score, 88),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[tokio::test]
    async fn publish_with_no_subscribers_is_ok() {
        let bus = EventBus::new();
        bus.publish(DomainEvent::ScheduleCompleted {
            schedule_id: "s".into(),
        });
    }
}
