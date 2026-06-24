//! Integration tests for the Schedule Engine against a real SQLite DB and an
//! injectable manual clock (PRD §11). Asserts correct events, session rows, and
//! idempotency (no double-fire).

use std::sync::Arc;

use chrono::{Datelike, Utc};

use deepwork_os_lib::application::engine::{Engine, EngineConfig, EngineDeps};
use deepwork_os_lib::application::event_bus::{DomainEvent, EventBus};
use deepwork_os_lib::application::ports::{LocalNow, ScheduleRepository, SessionRepository};
use deepwork_os_lib::core::entities::{BlockKind, Schedule, ScheduleBlock};
use deepwork_os_lib::core::time::Weekday;
use deepwork_os_lib::infrastructure::ai::MockAiProvider;
use deepwork_os_lib::infrastructure::blocking::mock::{
    ManualVerifier, MockAppBlockProvider, MockBlockProvider,
};
use deepwork_os_lib::infrastructure::clock::ManualClock;
use deepwork_os_lib::infrastructure::db::{
    connect_and_migrate, ensure_default_user, schedule_repo::SqliteScheduleRepo,
    score_repo::SqliteScoreRepo, session_repo::SqliteSessionRepo,
    violation_repo::SqliteViolationRepo,
};
use deepwork_os_lib::infrastructure::notifications::LoggingNotifier;

fn fixed_now(minute_of_day: i32) -> LocalNow {
    let utc = chrono::DateTime::parse_from_rfc3339("2026-06-22T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    LocalNow {
        now_utc: utc,
        minute_of_day,
        weekday: Weekday::from_index(utc.weekday().num_days_from_monday()).unwrap(),
        local_date: utc.date_naive(),
    }
}

fn block(id: &str, kind: BlockKind, start: i32, end: i32, sched: &str) -> ScheduleBlock {
    ScheduleBlock {
        id: id.to_string(),
        schedule_id: sched.to_string(),
        label: format!("{kind:?}"),
        kind,
        start_minute: start,
        end_minute: end,
        enforce: true,
        intent: None,
        sort_order: 0,
    }
}

struct Harness {
    engine: Arc<Engine>,
    clock: Arc<ManualClock>,
    bus: EventBus,
    user_id: String,
    sessions: Arc<SqliteSessionRepo>,
}

async fn setup() -> Harness {
    // Temp file DB (robust vs. in-memory pool quirks).
    let mut path = std::env::temp_dir();
    path.push(format!("deepwork_test_{}.db", uuid::Uuid::new_v4()));
    let pool = connect_and_migrate(&path).await.unwrap();
    let user_id = ensure_default_user(&pool).await.unwrap();

    let schedules = Arc::new(SqliteScheduleRepo::new(pool.clone()));
    let sessions = Arc::new(SqliteSessionRepo::new(pool.clone()));
    let scores = Arc::new(SqliteScoreRepo::new(pool.clone()));
    let violations = Arc::new(SqliteViolationRepo::new(pool.clone()));

    // Active schedule: deep work 09:00-11:00, break 11:00-11:15.
    let sched_id = "sched-1".to_string();
    let schedule = Schedule {
        id: sched_id.clone(),
        user_id: user_id.clone(),
        name: "Test".into(),
        description: None,
        is_template: false,
        is_active: true,
        color: None,
        blocks: vec![
            block("b-deep", BlockKind::DeepWork, 540, 660, &sched_id),
            block("b-break", BlockKind::Break, 660, 675, &sched_id),
        ],
    };
    schedules.save(&schedule).await.unwrap();
    schedules.set_active(&user_id, &sched_id).await.unwrap();

    let clock = Arc::new(ManualClock::new(fixed_now(480))); // 08:00
    let bus = EventBus::new();

    let deps = EngineDeps {
        clock: clock.clone(),
        schedules,
        sessions: sessions.clone(),
        scores,
        violations,
        blocker: Arc::new(MockBlockProvider::default()),
        app_blocker: Arc::new(MockAppBlockProvider::default()),
        verifier: Arc::new(ManualVerifier::default()),
        notifier: Arc::new(LoggingNotifier::new(true)),
        bus: bus.clone(),
        config: EngineConfig {
            user_id: user_id.clone(),
            blocklist: vec!["youtube.com".into()],
            ..Default::default()
        },
    };
    // Keep MockAiProvider referenced so the scaffold is part of the build graph.
    let _ai = MockAiProvider;

    Harness {
        engine: Arc::new(Engine::new(deps)),
        clock,
        bus,
        user_id,
        sessions,
    }
}

/// Drain all currently-buffered events into a Vec (so multiple counts are safe).
fn drain(rx: &mut tokio::sync::broadcast::Receiver<DomainEvent>) -> Vec<DomainEvent> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.push(ev);
    }
    out
}

fn count<F: Fn(&DomainEvent) -> bool>(events: &[DomainEvent], pred: F) -> usize {
    events.iter().filter(|e| pred(e)).count()
}

#[tokio::test]
async fn deep_work_activates_once_and_creates_one_session() {
    let h = setup().await;
    let mut rx = h.bus.subscribe();

    // 08:00 — before any block.
    h.engine.evaluate().await.unwrap();
    let evs = drain(&mut rx);
    assert_eq!(
        count(&evs, |e| matches!(e, DomainEvent::DeepWorkStarted { .. })),
        0
    );

    // Enter deep work at 10:00.
    h.clock.set(fixed_now(600));
    h.engine.evaluate().await.unwrap();
    let evs = drain(&mut rx);
    assert_eq!(
        count(&evs, |e| matches!(e, DomainEvent::DeepWorkStarted { .. })),
        1,
        "DeepWorkStarted must fire exactly once"
    );

    let focus = h
        .sessions
        .focus_sessions_for_day(&h.user_id, "2026-06-22")
        .await
        .unwrap();
    assert_eq!(focus.len(), 1, "exactly one focus session row");
    assert_eq!(focus[0].state, "active");

    // Re-evaluate at the same minute — must NOT re-fire or create another row.
    h.engine.evaluate().await.unwrap();
    let evs = drain(&mut rx);
    let started_again = count(&evs, |e| matches!(e, DomainEvent::DeepWorkStarted { .. }));
    assert_eq!(started_again, 0, "no double-fire on repeated evaluation");
    let focus = h
        .sessions
        .focus_sessions_for_day(&h.user_id, "2026-06-22")
        .await
        .unwrap();
    assert_eq!(focus.len(), 1);
}

#[tokio::test]
async fn transition_deep_work_to_break_finalizes_and_starts_break() {
    let h = setup().await;

    // Start deep work.
    h.clock.set(fixed_now(600));
    h.engine.evaluate().await.unwrap();

    // Cross into the break at 11:00.
    let mut rx = h.bus.subscribe();
    h.clock.set(fixed_now(661));
    h.engine.evaluate().await.unwrap();

    let evs = drain(&mut rx);
    assert_eq!(
        count(&evs, |e| matches!(e, DomainEvent::DeepWorkEnded { .. })),
        1
    );
    assert_eq!(
        count(&evs, |e| matches!(e, DomainEvent::BreakStarted { .. })),
        1
    );

    let focus = h
        .sessions
        .focus_sessions_for_day(&h.user_id, "2026-06-22")
        .await
        .unwrap();
    assert_eq!(focus.len(), 1);
    assert_eq!(focus[0].state, "completed", "focus session finalized");

    let breaks = h
        .sessions
        .break_sessions_for_day(&h.user_id, "2026-06-22")
        .await
        .unwrap();
    assert_eq!(breaks.len(), 1, "one break session created");
}

#[tokio::test]
async fn empty_minute_has_no_active_block() {
    let h = setup().await;
    let mut rx = h.bus.subscribe();
    h.clock.set(fixed_now(60)); // 01:00 — outside all blocks
    h.engine.evaluate().await.unwrap();
    let snap = h.engine.current_snapshot().await;
    assert!(snap.current_block.is_none());
    // No transition events for an empty time.
    let evs = drain(&mut rx);
    assert_eq!(
        count(&evs, |e| matches!(e, DomainEvent::BlockActivated { .. })),
        0
    );
}
