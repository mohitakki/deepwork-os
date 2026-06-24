//! The Schedule Engine.
//!
//! Owns the single authoritative runtime state, evaluates the active block from
//! the wall clock on every tick/trigger, drives transitions, persists sessions,
//! applies enforcement via provider ports, and broadcasts [`DomainEvent`]s.
//!
//! Resilience: every evaluation **recomputes from the wall clock** rather than
//! assuming elapsed ticks, so sleep/resume, clock jumps, DST and mid-block
//! starts reconcile correctly. A failing evaluation logs and continues — it
//! must never crash the app.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::{NaiveDate, Timelike};
use tokio::sync::{mpsc, Mutex};
use tracing::{error, info, instrument, warn};

use super::error::{AppError, AppResult};
use super::event_bus::{DomainEvent, EngineSnapshot, EventBus};
use super::ports::{
    AppBlockProvider, BlockProvider, BreakVerifier, Clock, FocusScoreRow, NewViolation,
    NotificationService, ScheduleRepository, ScoreRepository, SessionRepository,
    ViolationRepository,
};
use crate::core::entities::{
    active_block_at, next_block_after, BlockKind, BlockState, BreakOutcome, FocusSessionState,
    Schedule, ScheduleBlock, ViolationKind,
};
use crate::core::rules;
use crate::core::scoring::{compute_score, ScoreInput};

/// How many ticks between application-enforcement sweeps (≈ seconds at a 1s tick).
const APP_CHECK_TICKS: u64 = 5;

/// How many ticks between website-enforcement re-checks. Coarser than app
/// sweeps so a denied/unavailable helper doesn't spam, while still self-healing
/// once the elevated helper becomes available after the UAC prompt.
const WEBSITE_RECHECK_TICKS: u64 = 15;

/// Static configuration for an engine instance.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub user_id: String,
    pub tick: Duration,
    pub blocklist: Vec<String>,
    pub app_blocklist: Vec<String>,
    pub enforcement_on: bool,
    /// Seconds before a break ends at which to emit the `BreakEnding` warning.
    pub break_warning_seconds: i64,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            user_id: String::new(),
            tick: Duration::from_secs(1),
            blocklist: Vec::new(),
            app_blocklist: Vec::new(),
            enforcement_on: true,
            break_warning_seconds: 60,
        }
    }
}

/// Injected dependencies (ports) for the engine.
#[derive(Clone)]
pub struct EngineDeps {
    pub clock: Arc<dyn Clock>,
    pub schedules: Arc<dyn ScheduleRepository>,
    pub sessions: Arc<dyn SessionRepository>,
    pub scores: Arc<dyn ScoreRepository>,
    pub violations: Arc<dyn ViolationRepository>,
    pub blocker: Arc<dyn BlockProvider>,
    pub app_blocker: Arc<dyn AppBlockProvider>,
    pub verifier: Arc<dyn BreakVerifier>,
    pub notifier: Arc<dyn NotificationService>,
    pub bus: EventBus,
    pub config: EngineConfig,
}

/// Internal mutable runtime state.
#[derive(Default)]
struct EngineState {
    paused: bool,
    schedule: Option<Schedule>,
    resolved_date: Option<NaiveDate>,
    current_block_id: Option<String>,
    block_states: HashMap<String, BlockState>,
    active_focus_session: Option<String>,
    active_break_session: Option<String>,
    break_warned: bool,
    /// Id of the upcoming break we've already announced as "starting soon", so
    /// the pre-break warning fires once per break rather than every tick.
    break_starting_warned_id: Option<String>,
    schedule_completed_announced: bool,
    today_score: i32,
    /// Monotonic evaluation counter (used to throttle app enforcement).
    tick_count: u64,
    /// Apps already closed (and logged) during the current block, to avoid
    /// recording a fresh violation every tick for the same offender.
    apps_closed_this_block: std::collections::HashSet<String>,
}

/// Manual commands the engine reacts to between ticks.
#[derive(Debug)]
pub enum EngineCommand {
    /// Re-evaluate now (e.g. after a schedule edit or resume).
    Reevaluate,
    /// Pause evaluation (no transitions/enforcement until resumed).
    Pause,
    /// Resume evaluation.
    Resume,
    /// Manually skip the current block.
    SkipCurrent,
    /// Manually complete the current block.
    CompleteCurrent,
    /// Complete the active break (verified).
    CompleteBreak,
    /// Mark the active break as skipped (e.g. overlay force-closed).
    SkipBreak,
    /// Defeat the screen lock of an enforced away-block (records a violation).
    OverrideLock,
    /// Simulate / record a distraction attempt (mock providers, Phase 2).
    RecordDistraction,
    /// Stop the loop.
    Shutdown,
}

/// The engine. Wrapped in `Arc` and shared with the tick loop.
pub struct Engine {
    deps: EngineDeps,
    state: Mutex<EngineState>,
    snapshot: Mutex<EngineSnapshot>,
}

/// A clonable handle used by the IPC layer to query and command the engine.
#[derive(Clone)]
pub struct EngineHandle {
    cmd_tx: mpsc::Sender<EngineCommand>,
    engine: Arc<Engine>,
}

impl EngineHandle {
    /// Read the latest engine snapshot.
    pub async fn snapshot(&self) -> EngineSnapshot {
        self.engine.snapshot.lock().await.clone()
    }

    /// Send a command; errors only if the loop has shut down.
    pub async fn send(&self, cmd: EngineCommand) -> AppResult<()> {
        self.cmd_tx
            .send(cmd)
            .await
            .map_err(|e| AppError::Internal(format!("engine channel closed: {e}")))
    }

    /// Access to the underlying engine (for direct evaluation in tests).
    pub fn engine(&self) -> Arc<Engine> {
        self.engine.clone()
    }
}

impl Engine {
    /// Construct a new engine with its dependencies.
    pub fn new(deps: EngineDeps) -> Self {
        Self {
            deps,
            state: Mutex::new(EngineState {
                today_score: 100,
                ..Default::default()
            }),
            snapshot: Mutex::new(EngineSnapshot::default()),
        }
    }

    /// Read the latest published snapshot (used by IPC `engine_get_state` and tests).
    pub async fn current_snapshot(&self) -> EngineSnapshot {
        self.snapshot.lock().await.clone()
    }

    /// Spawn the tick loop and return a handle. The loop owns the `Arc<Engine>`.
    pub fn spawn(self: Arc<Self>) -> EngineHandle {
        let (cmd_tx, mut cmd_rx) = mpsc::channel::<EngineCommand>(64);
        let engine = self.clone();

        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(engine.deps.config.tick);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            info!("engine loop started");
            loop {
                tokio::select! {
                    _ = ticker.tick() => {
                        if let Err(e) = engine.evaluate().await {
                            error!(error = %e, "engine evaluation failed (continuing)");
                        }
                    }
                    maybe_cmd = cmd_rx.recv() => {
                        match maybe_cmd {
                            Some(EngineCommand::Shutdown) | None => {
                                info!("engine loop stopping");
                                break;
                            }
                            Some(cmd) => {
                                if let Err(e) = engine.handle_command(cmd).await {
                                    error!(error = %e, "engine command failed");
                                }
                            }
                        }
                    }
                }
            }
        });

        EngineHandle {
            cmd_tx,
            engine: self,
        }
    }

    /// Handle a manual command, then re-evaluate.
    async fn handle_command(&self, cmd: EngineCommand) -> AppResult<()> {
        match cmd {
            EngineCommand::Reevaluate => {}
            EngineCommand::Pause => {
                self.state.lock().await.paused = true;
            }
            EngineCommand::Resume => {
                self.state.lock().await.paused = false;
            }
            EngineCommand::SkipCurrent => self.skip_current().await?,
            EngineCommand::CompleteCurrent => self.complete_current().await?,
            EngineCommand::CompleteBreak => self.complete_break().await?,
            EngineCommand::SkipBreak => self.skip_break().await?,
            EngineCommand::OverrideLock => self.override_lock().await?,
            EngineCommand::RecordDistraction => {
                let block_id = self.state.lock().await.current_block_id.clone();
                self.record_violation(ViolationKind::DistractionAttempt, block_id)
                    .await?;
            }
            EngineCommand::Shutdown => {}
        }
        self.evaluate().await
    }

    /// Core evaluation: recompute everything from the wall clock.
    #[instrument(skip(self), name = "engine_evaluate")]
    pub async fn evaluate(&self) -> AppResult<()> {
        let now = self.deps.clock.local_now();
        let local_date = now.local_date;
        let minute = now.minute_of_day;

        // Seconds elapsed into the current minute (`0..=59`). Timezone offsets
        // are whole minutes, so the UTC seconds component equals local seconds —
        // this is what makes countdowns tick by the second, not by the minute.
        let sec = now.now_utc.second() as i32;

        let mut state = self.state.lock().await;
        state.tick_count = state.tick_count.wrapping_add(1);
        if state.paused {
            self.publish_snapshot(&state, minute, sec).await;
            return Ok(());
        }

        // (Re)load the resolved schedule on first run or at day rollover.
        if state.resolved_date != Some(local_date) {
            let resolved = self
                .deps
                .schedules
                .resolve_for_weekday(&self.deps.config.user_id, now.weekday)
                .await?;
            state.schedule = resolved;
            state.resolved_date = Some(local_date);
            state.block_states.clear();
            state.current_block_id = None;
            state.break_warned = false;
            state.break_starting_warned_id = None;
            state.schedule_completed_announced = false;
            state.today_score = self
                .deps
                .scores
                .get_day(&self.deps.config.user_id, &date_str(local_date))
                .await?
                .map(|r| r.score)
                .unwrap_or(100);
        }

        let blocks: Vec<ScheduleBlock> = state
            .schedule
            .as_ref()
            .map(|s| s.sorted_blocks())
            .unwrap_or_default();

        let active = active_block_at(&blocks, minute);
        let active_id = active.as_ref().map(|b| b.id.clone());

        if active_id != state.current_block_id {
            // End the previous block (time-driven natural end).
            let prev_id = state.current_block_id.clone();
            if let Some(prev) = prev_id.as_ref().and_then(|id| find_block(&blocks, id)) {
                self.end_block(&mut state, &prev, BlockState::Completed, &now)
                    .await?;
            }

            // Begin the new block.
            if let Some(block) = active.as_ref() {
                self.begin_block(&mut state, block, &now).await?;
            }

            self.deps.bus.publish(DomainEvent::BlockTransition {
                from: prev_id,
                to: active_id.clone(),
            });

            state.current_block_id = active_id.clone();
            state.apps_closed_this_block.clear();
            self.recompute_score(&mut state, local_date).await?;
        } else if let Some(block) = active.as_ref() {
            // Same block still active — update progress / warnings.
            self.tick_active_block(&mut state, block, minute, &now)
                .await?;
        }

        // Warn once when an upcoming break is about to start, so the user can
        // reach a stopping point and watch the countdown.
        self.maybe_warn_break_starting(&mut state, &blocks, minute, sec)
            .await;

        // Announce schedule completion once, after the final block ends.
        if active.is_none() && !blocks.is_empty() && !state.schedule_completed_announced {
            let last_end = blocks.iter().map(|b| b.end_minute).max().unwrap_or(0);
            if minute >= last_end {
                if let Some(sched) = state.schedule.as_ref() {
                    self.deps.bus.publish(DomainEvent::ScheduleCompleted {
                        schedule_id: sched.id.clone(),
                    });
                    let _ = self
                        .deps
                        .notifier
                        .notify("Schedule complete", "You've finished today's plan.")
                        .await;
                    state.schedule_completed_announced = true;
                }
            }
        }

        self.publish_snapshot(&state, minute, sec).await;
        Ok(())
    }

    /// Emit a one-shot `BreakStarting` warning (and notification) when the next
    /// upcoming block is a break whose start falls within the configured warning
    /// window. Deduped by block id so it fires once per break.
    async fn maybe_warn_break_starting(
        &self,
        state: &mut EngineState,
        blocks: &[ScheduleBlock],
        minute: i32,
        sec: i32,
    ) {
        let Some(next) = next_block_after(blocks, minute) else {
            return;
        };
        if next.kind != BlockKind::Break {
            return;
        }
        let seconds_until = next.seconds_until_start(minute, sec);
        let within_window =
            seconds_until > 0 && seconds_until <= self.deps.config.break_warning_seconds;
        let already_warned = state.break_starting_warned_id.as_deref() == Some(next.id.as_str());
        if within_window && !already_warned {
            state.break_starting_warned_id = Some(next.id.clone());
            self.deps.bus.publish(DomainEvent::BreakStarting {
                block_id: next.id.clone(),
                seconds_until,
            });
            let _ = self
                .deps
                .notifier
                .notify(
                    "Break starting soon",
                    &format!("{} in {}s", next.label, seconds_until),
                )
                .await;
        }
    }

    /// Whether `block` should actively block distractions right now: the global
    /// switch is on, the block opted in via `enforce`, and it isn't a break
    /// (breaks always lift enforcement so the user can step away). Applies to
    /// every kind — an enforced Work/Routine/Custom block blocks the screen just
    /// like Deep Work, since the user explicitly asked for it.
    fn enforces(&self, block: &ScheduleBlock) -> bool {
        self.deps.config.enforcement_on && block.enforce && block.kind != BlockKind::Break
    }

    /// Whether an enforced block should *cover the screen* rather than just block
    /// distractions in the background. True for enforced away-from-keyboard kinds
    /// (routine, sleep): the user is meant to step away, so we lock the screen.
    /// Screen-work kinds (deep work, work, custom) keep the screen usable.
    fn locks_screen(&self, block: &ScheduleBlock) -> bool {
        self.enforces(block) && matches!(block.kind, BlockKind::Routine | BlockKind::Sleep)
    }

    /// Begin a newly-active block: mark Active, persist, enforce, notify.
    async fn begin_block(
        &self,
        state: &mut EngineState,
        block: &ScheduleBlock,
        now: &super::ports::LocalNow,
    ) -> AppResult<()> {
        state
            .block_states
            .insert(block.id.clone(), BlockState::Active);
        self.deps.bus.publish(DomainEvent::BlockActivated {
            block: block.clone(),
        });

        match block.kind {
            BlockKind::DeepWork => {
                let session_id = self
                    .deps
                    .sessions
                    .start_focus(
                        &self.deps.config.user_id,
                        Some(&block.id),
                        block.duration_seconds(),
                        block.intent.as_deref(),
                        &now.now_utc.to_rfc3339(),
                    )
                    .await?;
                state.active_focus_session = Some(session_id.clone());
                self.deps.bus.publish(DomainEvent::DeepWorkStarted {
                    session_id,
                    block_id: block.id.clone(),
                });
                if self.enforces(block) {
                    self.apply_enforcement(true).await;
                }
                let _ = self
                    .deps
                    .notifier
                    .notify("Deep Work started", &block.label)
                    .await;
            }
            BlockKind::Break => {
                let session_id = self
                    .deps
                    .sessions
                    .start_break(
                        &self.deps.config.user_id,
                        Some(&block.id),
                        block.duration_seconds(),
                        &now.now_utc.to_rfc3339(),
                    )
                    .await?;
                state.active_break_session = Some(session_id.clone());
                state.break_warned = false;
                self.deps.bus.publish(DomainEvent::BreakStarted {
                    session_id,
                    block_id: block.id.clone(),
                });
                // Breaks lift website/app enforcement.
                self.apply_enforcement(false).await;
                let _ = self.deps.notifier.notify("Break time", &block.label).await;
            }
            _ => {
                // Work / Routine / Custom (and Sleep): block distractions iff
                // the user enabled `enforce` on this block — so an enforced
                // routine takes over the screen the same way Deep Work does.
                if self.enforces(block) {
                    self.apply_enforcement(true).await;
                    // Enforced away-blocks (routine/sleep) cover the screen so the
                    // user actually steps away; screen-work just blocks distractions.
                    if self.locks_screen(block) {
                        self.deps.bus.publish(DomainEvent::ScreenLockStarted {
                            block_id: block.id.clone(),
                            label: block.label.clone(),
                        });
                    }
                    let _ = self
                        .deps
                        .notifier
                        .notify("Focus enforced", &block.label)
                        .await;
                } else {
                    self.apply_enforcement(false).await;
                }
            }
        }
        Ok(())
    }

    /// End a block by time: finalize sessions, lift enforcement, mark state.
    async fn end_block(
        &self,
        state: &mut EngineState,
        block: &ScheduleBlock,
        end_state: BlockState,
        now: &super::ports::LocalNow,
    ) -> AppResult<()> {
        match block.kind {
            BlockKind::DeepWork => {
                if let Some(sid) = state.active_focus_session.take() {
                    self.deps
                        .sessions
                        .finalize_focus(
                            &sid,
                            &now.now_utc.to_rfc3339(),
                            block.duration_seconds(),
                            FocusSessionState::Completed,
                        )
                        .await?;
                    self.deps.bus.publish(DomainEvent::DeepWorkEnded {
                        session_id: sid,
                        block_id: block.id.clone(),
                    });
                }
                self.apply_enforcement(false).await;
            }
            BlockKind::Break => {
                if let Some(sid) = state.active_break_session.take() {
                    // Natural end without explicit completion counts as completed.
                    self.deps
                        .sessions
                        .finalize_break(&sid, &now.now_utc.to_rfc3339(), BreakOutcome::Completed)
                        .await?;
                    self.deps
                        .bus
                        .publish(DomainEvent::BreakCompleted { session_id: sid });
                }
            }
            _ => {
                // Lift enforcement for an ending Work/Routine/Custom block
                // (no-op if it wasn't enforcing).
                self.apply_enforcement(false).await;
                // Dismiss the screen lock if this was an away-block (no-op if no
                // overlay is showing).
                if matches!(block.kind, BlockKind::Routine | BlockKind::Sleep) {
                    self.deps.bus.publish(DomainEvent::ScreenLockEnded {
                        block_id: block.id.clone(),
                    });
                }
            }
        }
        state.block_states.insert(block.id.clone(), end_state);
        self.deps.bus.publish(DomainEvent::BlockEnded {
            block_id: block.id.clone(),
        });
        Ok(())
    }

    /// Progress update while a block stays active.
    async fn tick_active_block(
        &self,
        state: &mut EngineState,
        block: &ScheduleBlock,
        minute: i32,
        _now: &super::ports::LocalNow,
    ) -> AppResult<()> {
        // Deep Work also accrues session time toward analytics.
        if let BlockKind::DeepWork = block.kind {
            if let Some(sid) = state.active_focus_session.clone() {
                let elapsed = ((minute - block.start_minute).max(0) as i64) * 60;
                self.deps.sessions.touch_focus(&sid, elapsed).await?;
            }
        }

        // Maintain real enforcement for ANY actively-enforced block (Deep Work
        // or an enforced Work/Routine/Custom). Website blocking self-heals (the
        // elevated helper may lag the UAC prompt) and apps are swept for
        // offenders. Throttled by tick count.
        if self.enforces(block) {
            if state.tick_count % WEBSITE_RECHECK_TICKS == 0 {
                self.ensure_website_enforced().await;
            }
            if state.tick_count % APP_CHECK_TICKS == 0 {
                self.enforce_apps(state, block).await?;
            }
        }

        // Breaks warn before they end.
        if let BlockKind::Break = block.kind {
            let seconds_left = block.seconds_remaining(minute);
            if !state.break_warned
                && seconds_left > 0
                && seconds_left <= self.deps.config.break_warning_seconds
            {
                state.break_warned = true;
                self.deps.bus.publish(DomainEvent::BreakEnding {
                    block_id: block.id.clone(),
                    seconds_left,
                });
                let _ = self
                    .deps
                    .notifier
                    .notify("Break ending soon", &format!("{seconds_left}s left"))
                    .await;
            }
        }
        Ok(())
    }

    /// Apply or lift enforcement across providers, emitting `EnforcementChanged`.
    async fn apply_enforcement(&self, active: bool) {
        let mut providers = Vec::new();
        if active {
            if let Err(e) = self.deps.blocker.block(&self.deps.config.blocklist).await {
                warn!(error=%e, "blocker.block failed");
            } else {
                providers.push("website".to_string());
            }
            if let Err(e) = self
                .deps
                .app_blocker
                .prevent_launch(&self.deps.config.app_blocklist)
                .await
            {
                warn!(error=%e, "app_blocker.prevent_launch failed");
            } else {
                providers.push("application".to_string());
            }
        } else {
            let _ = self.deps.blocker.unblock().await;
        }
        self.deps
            .bus
            .publish(DomainEvent::EnforcementChanged { active, providers });
    }

    /// Re-assert website blocking if the provider isn't currently enforcing.
    /// Lets enforcement recover after the elevated helper finishes starting
    /// (the first attempt at block activation can race the UAC prompt).
    async fn ensure_website_enforced(&self) {
        let enforcing = matches!(self.deps.blocker.status().await, Ok(s) if s.enforcing);
        if enforcing {
            return;
        }
        if self
            .deps
            .blocker
            .block(&self.deps.config.blocklist)
            .await
            .is_ok()
        {
            info!("website enforcement applied");
            self.deps.bus.publish(DomainEvent::EnforcementChanged {
                active: true,
                providers: vec!["website".to_string()],
            });
        }
    }

    /// Record a violation via the data-driven rules, persist it, recompute score.
    /// Locks engine state internally — do **not** call while holding the lock.
    pub async fn record_violation(
        &self,
        kind: ViolationKind,
        block_id: Option<String>,
    ) -> AppResult<()> {
        let now = self.deps.clock.local_now();
        let mut state = self.state.lock().await;
        self.record_violation_inner(&mut state, kind, block_id, now.local_date)
            .await
    }

    /// Inner variant usable when the engine state lock is already held.
    async fn record_violation_inner(
        &self,
        state: &mut EngineState,
        kind: ViolationKind,
        block_id: Option<String>,
        local_date: NaiveDate,
    ) -> AppResult<()> {
        let Some(effect) = rules::evaluate(kind) else {
            return Ok(());
        };
        let now = self.deps.clock.local_now();
        self.deps
            .violations
            .record(
                &self.deps.config.user_id,
                &now.now_utc.to_rfc3339(),
                &NewViolation {
                    kind,
                    block_id,
                    severity: effect.severity,
                    score_delta: effect.score_delta,
                    detail_json: "{}".to_string(),
                },
            )
            .await?;
        self.deps.bus.publish(DomainEvent::ViolationRecorded {
            kind,
            score_delta: effect.score_delta,
        });
        self.recompute_score(state, local_date).await
    }

    /// Detect and terminate blocked apps during an enforced deep-work block,
    /// recording a distraction violation the first time each app is closed
    /// within the block. Failures degrade quietly (log + continue).
    async fn enforce_apps(&self, state: &mut EngineState, block: &ScheduleBlock) -> AppResult<()> {
        let running = self
            .deps
            .app_blocker
            .detect_running()
            .await
            .unwrap_or_default();
        let now = self.deps.clock.local_now();
        for app in running {
            if let Err(e) = self.deps.app_blocker.close(&app).await {
                warn!(app, error = %e, "app close failed");
                continue;
            }
            if state.apps_closed_this_block.insert(app.clone()) {
                self.record_violation_inner(
                    state,
                    ViolationKind::DistractionAttempt,
                    Some(block.id.clone()),
                    now.local_date,
                )
                .await?;
            }
        }
        Ok(())
    }

    /// Recompute today's focus score from persisted sessions + violations.
    async fn recompute_score(
        &self,
        state: &mut EngineState,
        local_date: NaiveDate,
    ) -> AppResult<()> {
        let user = &self.deps.config.user_id;
        let date = date_str(local_date);

        let focus = self
            .deps
            .sessions
            .focus_sessions_for_day(user, &date)
            .await?;
        let breaks = self
            .deps
            .sessions
            .break_sessions_for_day(user, &date)
            .await?;
        let violations = self.deps.violations.list_for_day(user, &date).await?;

        let deep_work_planned_sec: i64 = focus.iter().map(|f| f.planned_seconds).sum();
        let deep_work_actual_sec: i64 = focus.iter().map(|f| f.actual_seconds).sum();
        let breaks_planned = breaks.len() as i32;
        let breaks_completed = breaks.iter().filter(|b| b.outcome == "completed").count() as i32;
        let distraction_attempts = violations
            .iter()
            .filter(|v| v.kind == "distraction_attempt")
            .count() as i32;
        let violation_penalty = self
            .deps
            .violations
            .penalty_total_for_day(user, &date)
            .await?;

        let input = ScoreInput {
            deep_work_planned_sec,
            deep_work_actual_sec,
            breaks_planned,
            breaks_completed,
            distraction_attempts,
            violation_penalty,
        };
        let score = compute_score(&input);
        state.today_score = score;

        self.deps
            .scores
            .upsert(
                user,
                &FocusScoreRow {
                    local_date: date,
                    score,
                    deep_work_planned_sec,
                    deep_work_actual_sec,
                    breaks_planned,
                    breaks_completed,
                    distraction_attempts,
                    violation_count: violations.len() as i32,
                },
            )
            .await?;
        self.deps
            .bus
            .publish(DomainEvent::FocusScoreUpdated { score });
        Ok(())
    }

    /// Manually skip the current block (records the matching violation).
    async fn skip_current(&self) -> AppResult<()> {
        let now = self.deps.clock.local_now();
        let mut state = self.state.lock().await;
        let Some(block) = self.current_block(&state) else {
            return Ok(());
        };
        match block.kind {
            BlockKind::DeepWork => {
                if let Some(sid) = state.active_focus_session.take() {
                    self.deps
                        .sessions
                        .finalize_focus(
                            &sid,
                            &now.now_utc.to_rfc3339(),
                            0,
                            FocusSessionState::Aborted,
                        )
                        .await?;
                }
                drop(state);
                self.record_violation(ViolationKind::AbortedSession, Some(block.id.clone()))
                    .await?;
                let mut state = self.state.lock().await;
                state.block_states.insert(block.id, BlockState::Violated);
            }
            BlockKind::Break => {
                drop(state);
                self.skip_break().await?;
            }
            _ => {
                state.block_states.insert(block.id, BlockState::Skipped);
            }
        }
        Ok(())
    }

    /// Manually complete the current block.
    async fn complete_current(&self) -> AppResult<()> {
        let now = self.deps.clock.local_now();
        let mut state = self.state.lock().await;
        let Some(block) = self.current_block(&state) else {
            return Ok(());
        };
        self.end_block(&mut state, &block, BlockState::Completed, &now)
            .await?;
        state.current_block_id = None;
        let date = now.local_date;
        self.recompute_score(&mut state, date).await
    }

    /// Complete the active break if the verifier allows it.
    async fn complete_break(&self) -> AppResult<()> {
        let now = self.deps.clock.local_now();
        let mut state = self.state.lock().await;
        let Some(block) = self.current_block(&state) else {
            return Err(AppError::InvalidInput("no active break".into()));
        };
        if block.kind != BlockKind::Break {
            return Err(AppError::InvalidInput(
                "current block is not a break".into(),
            ));
        }
        let elapsed = ((now.minute_of_day - block.start_minute).max(0) as i64) * 60;
        if !self
            .deps
            .verifier
            .can_complete(elapsed, block.duration_seconds())
            .await
        {
            return Err(AppError::InvalidInput("break not yet completable".into()));
        }
        if let Some(sid) = state.active_break_session.take() {
            self.deps
                .sessions
                .finalize_break(&sid, &now.now_utc.to_rfc3339(), BreakOutcome::Completed)
                .await?;
            self.deps
                .bus
                .publish(DomainEvent::BreakCompleted { session_id: sid });
        }
        state.block_states.insert(block.id, BlockState::Completed);
        let date = now.local_date;
        self.recompute_score(&mut state, date).await
    }

    /// Mark the active break skipped and record the violation.
    async fn skip_break(&self) -> AppResult<()> {
        let now = self.deps.clock.local_now();
        let block_id;
        {
            let mut state = self.state.lock().await;
            let Some(block) = self.current_block(&state) else {
                return Ok(());
            };
            block_id = block.id.clone();
            if let Some(sid) = state.active_break_session.take() {
                self.deps
                    .sessions
                    .finalize_break(&sid, &now.now_utc.to_rfc3339(), BreakOutcome::Skipped)
                    .await?;
                self.deps
                    .bus
                    .publish(DomainEvent::BreakSkipped { session_id: sid });
            }
            state.block_states.insert(block.id, BlockState::Violated);
        }
        self.record_violation(ViolationKind::SkippedBreak, Some(block_id))
            .await
    }

    /// Defeat the screen lock of the active enforced away-block: dismiss the
    /// overlay, lift enforcement, and record a violation. Friction, not a prison
    /// (PRD §1) — always defeatable, never a hard lockout.
    async fn override_lock(&self) -> AppResult<()> {
        let block_id;
        {
            let mut state = self.state.lock().await;
            let Some(block) = self.current_block(&state) else {
                return Ok(());
            };
            block_id = block.id.clone();
            state
                .block_states
                .insert(block_id.clone(), BlockState::Violated);
        }
        self.deps.bus.publish(DomainEvent::ScreenLockEnded {
            block_id: block_id.clone(),
        });
        self.apply_enforcement(false).await;
        self.record_violation(ViolationKind::DistractionAttempt, Some(block_id))
            .await
    }

    fn current_block(&self, state: &EngineState) -> Option<ScheduleBlock> {
        let id = state.current_block_id.as_ref()?;
        let sched = state.schedule.as_ref()?;
        sched.blocks.iter().find(|b| &b.id == id).cloned()
    }

    /// Build and publish the reactive snapshot. `sec` is the seconds elapsed
    /// into the current minute (`0..=59`), which makes the countdowns
    /// second-accurate rather than minute-stepped.
    async fn publish_snapshot(&self, state: &EngineState, minute: i32, sec: i32) {
        let blocks: Vec<ScheduleBlock> = state
            .schedule
            .as_ref()
            .map(|s| s.sorted_blocks())
            .unwrap_or_default();
        let current = active_block_at(&blocks, minute);
        let next = next_block_after(&blocks, minute);
        let seconds_remaining = current
            .as_ref()
            .map(|b| b.seconds_remaining_at(minute, sec))
            .unwrap_or(0);
        let seconds_to_next_block = next
            .as_ref()
            .map(|b| b.seconds_until_start(minute, sec))
            .unwrap_or(0);
        let block_state = current
            .as_ref()
            .and_then(|b| state.block_states.get(&b.id).copied());

        let snap = EngineSnapshot {
            running: !state.paused,
            schedule_id: state.schedule.as_ref().map(|s| s.id.clone()),
            current_block: current,
            block_state,
            seconds_remaining,
            next_block: next,
            seconds_to_next_block,
            today_score: state.today_score,
            minute_of_day: minute,
        };
        *self.snapshot.lock().await = snap.clone();
        self.deps.bus.publish(DomainEvent::Tick { snapshot: snap });
    }
}

fn find_block(blocks: &[ScheduleBlock], id: &str) -> Option<ScheduleBlock> {
    blocks.iter().find(|b| b.id == id).cloned()
}

fn date_str(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_default_is_idle() {
        let s = EngineSnapshot::default();
        assert!(!s.running);
        assert_eq!(s.today_score, 100);
        assert!(s.current_block.is_none());
    }
}
