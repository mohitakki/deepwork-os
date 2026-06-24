# DeepWork OS — Product Requirements Document

> **Build target:** A production-grade, local-first desktop application that enforces a predefined daily schedule.
> **Audience for this doc:** An autonomous coding agent (Claude Code CLI) plus the human maintainer.
> **Status:** v1.0 — source of truth for the MVP build.
> **Last updated:** 2026-06-23

---

## 0. How to use this document

This PRD is written to be executed by an AI coding agent. Treat every **MUST** as a hard requirement and every **SHOULD** as a strong default that may only be deviated from with a recorded reason. Build **incrementally and in the phase order defined in §15** — do not attempt all ten features at once. After each phase, the app MUST compile, pass tests, and run.

Conventions:
- `MUST` / `MUST NOT` — non-negotiable.
- `SHOULD` — strong default.
- Code identifiers (commands, events, tables) are **normative**: use these exact names so the frontend and backend contracts line up.

---

## 1. Vision & product principles

DeepWork OS is **not a Pomodoro timer**. It is a **schedule enforcement system**: the user defines a daily schedule once, and the app actively keeps them on it — reducing distractions, enforcing breaks, and making it costly (not merely easy) to ignore the plan. The user should feel they have a *personal operating system for productivity*.

**Principles (in priority order):**

1. **Local-first & private.** All data lives on the user's machine. No telemetry, no accounts, no cloud dependency, no network calls unless the user explicitly enables a future AI provider.
2. **The schedule is the source of truth.** The engine, not the UI, decides what block is active and what enforcement applies.
3. **Friction, not a prison.** A user with admin rights can always defeat any blocker. The goal is to raise the cost of distraction enough to change behavior — measured, escalating friction, never deception or irreversible lockout.
4. **Business logic lives in Rust.** React renders state and sends intents. It MUST NOT compute schedule state, scores, or enforcement decisions.
5. **Premium by default.** The UI is calm, dark, minimal, and animated. Motion communicates state transitions; it is never decorative noise.
6. **Extensible by abstraction.** Blocking, notifications, and AI are trait/interface boundaries with a mock implementation first and real platform implementations behind them.

---

## 2. Target user & non-goals

**Primary user:** A self-directed knowledge worker (developer, writer, founder, student) who already knows their ideal daily structure but fails to follow it because distraction is one click away. Single-user, single-machine. Power-user comfortable granting an app elevated privileges once.

**Non-goals for the MVP (explicitly out of scope):**
- Multi-user / team features, sync, or sharing.
- Mobile or web apps (a future "phone companion" is roadmap only).
- Calendar integration (Google/Outlook).
- Any cloud AI by default. AI layer is scaffolded but ships with a local/mock provider only.
- Hardened anti-tamper (kernel drivers, un-killable processes). Out of scope by principle #3.
- Webcam / step / biometric break verification (roadmap only).

---

## 3. Locked technology decisions

These are decided. Do not substitute without recording a reason in §18.

| Layer | Choice | Notes |
|---|---|---|
| Shell | **Tauri v2** | Multi-window, system tray, global shortcuts, notifications, autostart. |
| Backend language | **Rust (edition 2021)** | All domain + application + infrastructure logic. |
| Async runtime | **Tokio** | Engine tick loop, async DB, event bus. |
| Database | **SQLite** via **SQLx** (`runtime-tokio`, `sqlite` features) | Compile-time-checked queries; file DB in app data dir. |
| Migrations | **SQLx migrations** (`migrations/` dir) | Versioned, forward-only for MVP. |
| Errors | **thiserror** (library/domain) + **anyhow** (top-level binary only) | Typed domain errors; never `unwrap()` in non-test code. |
| Logging | **tracing** + **tracing-subscriber** | Structured spans/events; file + stdout layers. |
| Frontend | **React 18 + TypeScript (strict)** | |
| Bundler | **Vite** | |
| Styling | **TailwindCSS** | Design tokens via CSS variables + Tailwind theme. |
| State | **Zustand** | Thin client-side mirror of Rust state; no business logic. |
| Animation | **Framer Motion** | Primary motion system. |
| Charts | **Recharts** | Analytics dashboard. |
| Icons | **lucide-react** | Consistent, minimal line icons. |
| Tauri↔JS types | **Generated TS types** (e.g. `ts-rs` or `specta`/`tauri-specta`) | Single source of truth for IPC types from Rust. |
| First enforcement platform | **Windows** | macOS/Linux ship with mock providers in MVP. |

---

## 4. System architecture

### 4.1 Clean Architecture layers (Rust)

Dependencies point **inward only**: `ui → application → core`, and `infrastructure → application/core`. `core` depends on nothing but std + small utility crates.

```
core/            Pure domain. No I/O, no Tauri, no SQL.
                 - Entities: Schedule, ScheduleBlock, FocusSession, BreakSession,
                   Violation, FocusScore, BlockState, BlockType.
                 - Value objects: TimeOfDay, BlockKind, SessionState, RecurrenceRule.
                 - Domain services: focus-score calculation, schedule-block resolution
                   ("what block is active at instant T"), consequence rules.
                 - Domain errors (thiserror).

application/     Use cases / orchestration. Depends on `core` + trait ports.
                 - The Schedule Engine (event-driven tick + state machine).
                 - Ports (traits): ScheduleRepository, SessionRepository, ScoreRepository,
                   BlockProvider, AppBlockProvider, NotificationService, Clock, EventBus.
                 - Command handlers (one per Tauri command intent).

infrastructure/  Concrete adapters implementing the ports.
                 - SQLite repositories (SQLx).
                 - SystemClock.
                 - Notification adapter (tauri-plugin-notification).
                 - Block providers: MockBlockProvider, WindowsHostsBlockProvider (Phase 3).
                 - App block providers: MockAppBlockProvider, WindowsProcessBlockProvider.

ui/ (tauri)      Tauri command registration, event emission, window management,
                 tray, global shortcuts, app bootstrap & dependency wiring.
```

> Frontend (`src/`, React) is a separate tree; it is the *delivery mechanism*, equivalent to a controller/presenter, and contains **no business logic**.

### 4.2 Process & privilege model (Windows-first)

- **Main app process** runs at normal user privilege and hosts the UI, engine, and SQLite.
- Enforcement that needs elevation (editing the `hosts` file / Windows Filtering Platform rules, force-closing protected processes) is isolated behind the `BlockProvider` / `AppBlockProvider` traits.
- **Phase 1–2** use mock providers — **no elevation required**, fully testable.
- **Phase 3 (Windows)** introduces a **privileged helper** invoked on demand (UAC elevation once at install/enable time, or a Windows Service installed during onboarding) so the user is not prompted repeatedly. The main process talks to the helper over a local IPC channel (named pipe). This boundary MUST exist from day one as a trait, even while only the mock is implemented.
- The app MUST degrade gracefully: if elevation is denied, enforcement falls back to "log-only" mode and the UI clearly communicates reduced enforcement.

### 4.3 Event-driven engine

The engine is the heart of the system. It owns a single authoritative state and broadcasts changes.

- A **Tokio task** ticks on an interval (default **1s**, configurable) and on external triggers (schedule edited, app resumed from sleep, manual override).
- On each evaluation it computes the **current active block** from the active schedule + wall clock, detects **transitions**, and emits **domain events** onto an in-process **EventBus** (`tokio::sync::broadcast`).
- Tauri subscribes to the EventBus and re-emits events to the frontend via `app.emit(...)`. The frontend is purely reactive.
- The engine MUST be resilient to: system sleep/resume, wall-clock jumps (NTP/timezone/DST), the app starting mid-block, and rapid schedule edits.

**Engine domain events (normative names):**
`BlockUpserted`, `BlockActivated`, `BlockEnded`, `BlockTransition { from, to }`, `DeepWorkStarted`, `DeepWorkEnded`, `BreakStarted`, `BreakEnding`, `BreakCompleted`, `BreakSkipped`, `ViolationRecorded`, `ScheduleCompleted`, `FocusScoreUpdated`, `EnforcementChanged { active, providers }`.

**Block lifecycle states:** `Upcoming → Active → Completed`, with side-paths `Active → Skipped` and `Active → Violated`. Transitions are pure functions in `core`; persistence and notifications are side effects in `application`/`infrastructure`.

---

## 5. Repository & folder structure

A single repo, Tauri-standard layout: React app at the root, Rust under `src-tauri/`.

```
deepwork-os/
├─ README.md
├─ package.json
├─ vite.config.ts
├─ tsconfig.json
├─ tailwind.config.ts
├─ postcss.config.js
├─ index.html
│
├─ src/                              # React + TS frontend (delivery layer only)
│  ├─ main.tsx
│  ├─ App.tsx
│  ├─ routes/                        # Top-level screens
│  │  ├─ Dashboard.tsx
│  │  ├─ Schedules.tsx
│  │  ├─ ScheduleEditor.tsx
│  │  ├─ FocusMode.tsx               # fullscreen deep-work window content
│  │  ├─ BreakOverlay.tsx            # fullscreen mandatory-break window content
│  │  ├─ Analytics.tsx
│  │  └─ Settings.tsx
│  ├─ components/                    # Reusable presentational components
│  │  ├─ primitives/                 # Button, Card, Dialog, Toggle, Tooltip...
│  │  ├─ timeline/                   # Day timeline, block pill, now-indicator
│  │  ├─ charts/                     # Recharts wrappers
│  │  └─ motion/                     # Shared Framer Motion variants & wrappers
│  ├─ store/                         # Zustand stores (thin mirrors of Rust state)
│  │  ├─ engineStore.ts              # current block, countdowns, engine status
│  │  ├─ scheduleStore.ts
│  │  └─ uiStore.ts                  # theme, modals, transient UI only
│  ├─ ipc/                           # Tauri command wrappers + event subscriptions
│  │  ├─ commands.ts                 # typed invoke() wrappers
│  │  ├─ events.ts                   # typed listen() subscriptions
│  │  └─ generated/types.ts          # AUTO-GENERATED from Rust (do not edit)
│  ├─ design/
│  │  ├─ tokens.css                  # CSS variables (colors, spacing, motion)
│  │  └─ motion.ts                   # durations, easings, spring configs
│  └─ lib/                           # pure helpers (formatting, time display)
│
└─ src-tauri/
   ├─ Cargo.toml                     # workspace or single crate (see note)
   ├─ tauri.conf.json
   ├─ build.rs
   ├─ migrations/                    # SQLx migrations (forward-only)
   │  ├─ 0001_init.sql
   │  └─ 0002_recurrence.sql
   ├─ src/
   │  ├─ main.rs                     # thin: build deps, run Tauri
   │  ├─ lib.rs                      # app bootstrap & DI wiring
   │  ├─ core/                       # DOMAIN — no I/O
   │  │  ├─ mod.rs
   │  │  ├─ entities.rs
   │  │  ├─ time.rs                  # TimeOfDay, RecurrenceRule
   │  │  ├─ session_state.rs         # state machine (pure)
   │  │  ├─ scoring.rs               # focus-score calculation (pure)
   │  │  ├─ rules.rs                 # consequence rule engine (pure)
   │  │  └─ error.rs                 # thiserror domain errors
   │  ├─ application/
   │  │  ├─ mod.rs
   │  │  ├─ engine.rs                # the Schedule Engine (tick + transitions)
   │  │  ├─ event_bus.rs             # broadcast channel + DomainEvent enum
   │  │  ├─ ports.rs                 # all trait definitions
   │  │  └─ commands/                # use-case handlers, one module per area
   │  ├─ infrastructure/
   │  │  ├─ mod.rs
   │  │  ├─ db/                      # SQLx pool + repository impls
   │  │  ├─ clock.rs
   │  │  ├─ notifications.rs
   │  │  ├─ blocking/
   │  │  │  ├─ mock.rs
   │  │  │  └─ windows/              # hosts/WFP + process control (Phase 3)
   │  │  └─ ai/                      # AiProvider trait + Ollama/mock (scaffold)
   │  └─ ipc/                        # Tauri commands + event re-emission
   │     ├─ mod.rs
   │     ├─ commands.rs              # #[tauri::command] fns → call application
   │     └─ events.rs               # subscribe EventBus → app.emit
   └─ tests/                         # integration tests (engine + DB)
```

> **Crate organization:** a single `src-tauri` crate with the module tree above is acceptable for the MVP. If compile times or test isolation suffer, promote `core` and `application` into a Cargo workspace member crate (`deepwork-core`) that the Tauri crate depends on. The module boundaries above are designed so this promotion is mechanical.

---

## 6. Data model & database schema

SQLite file stored in the OS app-data dir (`$APPDATA/DeepWorkOS/deepwork.db` on Windows). All timestamps stored as **UTC ISO-8601 text** (`TEXT`, `strftime`-compatible) or Unix epoch integers — pick one and be consistent; this PRD specifies **`TEXT` UTC ISO-8601**. All tables include `created_at` and (where mutable) `updated_at`.

### 6.1 Tables (normative)

`users` — single local profile (supports future multi-profile without schema change).
`schedules` — a named daily plan; may be a template.
`schedule_blocks` — ordered time blocks belonging to a schedule.
`schedule_recurrence` — recurrence rules linking schedules to days/weeks (future recurring schedules).
`focus_sessions` — actual deep-work sessions that occurred (one per activated deep-work block).
`break_sessions` — actual break sessions, with compliance outcome.
`violations` — recorded rule breaches (skipped break, distraction attempt, etc.).
`focus_scores` — one row per local day with the computed daily score and component metrics.

### 6.2 Migration `0001_init.sql`

```sql
-- users: single local profile for MVP; no auth, no PII required.
CREATE TABLE users (
    id            TEXT PRIMARY KEY,            -- UUID v4
    display_name  TEXT NOT NULL DEFAULT 'Me',
    settings_json TEXT NOT NULL DEFAULT '{}',  -- UI prefs, enforcement opts
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

-- schedules: a named daily plan. is_template + is_active flags.
CREATE TABLE schedules (
    id          TEXT PRIMARY KEY,              -- UUID v4
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    description TEXT,
    is_template INTEGER NOT NULL DEFAULT 0,    -- 0/1 boolean
    is_active   INTEGER NOT NULL DEFAULT 0,    -- at most one active per user (enforced in app layer)
    color       TEXT,                          -- accent for UI
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

-- schedule_blocks: ordered blocks within a schedule.
CREATE TABLE schedule_blocks (
    id           TEXT PRIMARY KEY,             -- UUID v4
    schedule_id  TEXT NOT NULL REFERENCES schedules(id) ON DELETE CASCADE,
    label        TEXT NOT NULL,                -- "Deep Work", "Gym", ...
    kind         TEXT NOT NULL,                -- enum: deep_work|break|work|routine|sleep|custom
    start_minute INTEGER NOT NULL,             -- minutes from local midnight [0,1440)
    end_minute   INTEGER NOT NULL,             -- minutes from local midnight (1..1440]; > start
    enforce      INTEGER NOT NULL DEFAULT 1,   -- whether enforcement applies to this block
    sort_order   INTEGER NOT NULL,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    CHECK (start_minute >= 0 AND start_minute < 1440),
    CHECK (end_minute  > start_minute AND end_minute <= 1440)
);
CREATE INDEX idx_blocks_schedule ON schedule_blocks(schedule_id, start_minute);

-- focus_sessions: a real deep-work session instance.
CREATE TABLE focus_sessions (
    id                 TEXT PRIMARY KEY,
    user_id            TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    block_id           TEXT REFERENCES schedule_blocks(id) ON DELETE SET NULL,
    started_at         TEXT NOT NULL,          -- UTC
    ended_at           TEXT,                   -- UTC, null while running
    planned_seconds    INTEGER NOT NULL,
    actual_seconds     INTEGER NOT NULL DEFAULT 0,
    state              TEXT NOT NULL,          -- active|completed|aborted
    distraction_count  INTEGER NOT NULL DEFAULT 0,
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL
);
CREATE INDEX idx_focus_user_day ON focus_sessions(user_id, started_at);

-- break_sessions: a real break instance with compliance outcome.
CREATE TABLE break_sessions (
    id              TEXT PRIMARY KEY,
    user_id         TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    block_id        TEXT REFERENCES schedule_blocks(id) ON DELETE SET NULL,
    started_at      TEXT NOT NULL,
    ended_at        TEXT,
    planned_seconds INTEGER NOT NULL,
    outcome         TEXT NOT NULL,             -- completed|skipped|partial
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);
CREATE INDEX idx_break_user_day ON break_sessions(user_id, started_at);

-- violations: recorded breaches feeding the consequence engine.
CREATE TABLE violations (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind         TEXT NOT NULL,                -- skipped_break|distraction_attempt|left_focus|aborted_session
    block_id     TEXT REFERENCES schedule_blocks(id) ON DELETE SET NULL,
    severity     INTEGER NOT NULL DEFAULT 1,   -- 1..3
    score_delta  INTEGER NOT NULL DEFAULT 0,   -- effect applied to focus score
    detail_json  TEXT NOT NULL DEFAULT '{}',
    occurred_at  TEXT NOT NULL,
    created_at   TEXT NOT NULL
);
CREATE INDEX idx_viol_user_day ON violations(user_id, occurred_at);

-- focus_scores: one row per local day.
CREATE TABLE focus_scores (
    id                    TEXT PRIMARY KEY,
    user_id               TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    local_date            TEXT NOT NULL,        -- 'YYYY-MM-DD' local
    score                 INTEGER NOT NULL,     -- 0..100
    deep_work_planned_sec INTEGER NOT NULL DEFAULT 0,
    deep_work_actual_sec  INTEGER NOT NULL DEFAULT 0,
    breaks_planned        INTEGER NOT NULL DEFAULT 0,
    breaks_completed      INTEGER NOT NULL DEFAULT 0,
    distraction_attempts  INTEGER NOT NULL DEFAULT 0,
    violation_count       INTEGER NOT NULL DEFAULT 0,
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL,
    UNIQUE (user_id, local_date)
);
```

### 6.3 Migration `0002_recurrence.sql` (future-ready recurring schedules)

The schema MUST support recurring schedules even though the MVP UI may only expose "active schedule" + weekly templates.

```sql
-- schedule_recurrence: when does a given schedule apply?
-- Designed so a weekly template = 7 rows (or one row with a weekday bitmask).
CREATE TABLE schedule_recurrence (
    id            TEXT PRIMARY KEY,
    schedule_id   TEXT NOT NULL REFERENCES schedules(id) ON DELETE CASCADE,
    rrule         TEXT,                          -- optional iCal RRULE string for full flexibility
    weekday_mask  INTEGER NOT NULL DEFAULT 0,    -- bit0=Mon ... bit6=Sun; 0 = use rrule/none
    valid_from    TEXT,                          -- optional local date
    valid_until   TEXT,                          -- optional local date
    priority      INTEGER NOT NULL DEFAULT 0,    -- higher wins when multiple match a day
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);
CREATE INDEX idx_recurrence_schedule ON schedule_recurrence(schedule_id);

-- A "weekly template" assignment table mapping a user's week to schedules.
CREATE TABLE weekly_templates (
    id          TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    -- 7 nullable schedule references, Monday..Sunday
    mon_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    tue_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    wed_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    thu_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    fri_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    sat_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    sun_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    is_active   INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
```

**Schedule resolution rule (domain service):** given a local date, the engine resolves the active schedule as: active `weekly_template` weekday assignment → else highest-priority matching `schedule_recurrence` → else the single `schedules.is_active = 1` row. This is a pure function in `core` and MUST be unit-tested across DST and week boundaries.

---

## 7. Feature specifications

Each feature lists **Requirements**, the **IPC surface** it adds, and **Acceptance criteria**. Build them in the phase order of §16, not in this listing order.

### F1 — Schedule Management

**Requirements**
- Create, edit, delete, and **duplicate** schedules.
- A schedule is an ordered list of `schedule_blocks` covering a 24h day. Blocks SHOULD be contiguous but MAY have gaps (unscheduled = no enforcement).
- Validation (in `core`): no overlapping blocks; `end > start`; labels non-empty; `kind` is a valid enum.
- Weekly templates: assign a schedule to each weekday (`weekly_templates`).
- "Active schedule view": the currently-resolved schedule for today, rendered as a day timeline.
- Editing the active schedule MUST trigger an engine re-evaluation immediately (no restart).

**IPC:** `schedule_list`, `schedule_get`, `schedule_create`, `schedule_update`, `schedule_delete`, `schedule_duplicate`, `schedule_set_active`, `block_upsert`, `block_delete`, `weekly_template_get`, `weekly_template_set`.

**Acceptance**
- Creating the example schedule (Wake 09:00 → Sleep 01:00) persists 13 blocks and renders on the timeline.
- Duplicating produces an independent copy (new IDs) named "… (copy)".
- Overlapping blocks are rejected with a typed validation error surfaced in the UI.

### F2 — Session / Schedule Engine

**Requirements**
- Central engine (see §4.3) computes the active block every tick and on triggers.
- Emits all engine events in §4.3 over the EventBus; Tauri re-emits to frontend.
- Persists session rows: on `DeepWorkStarted` create a `focus_sessions` row; on end, finalize it. Same pattern for breaks.
- Tracks block state (`Upcoming/Active/Completed/Skipped/Violated`).
- Robust to sleep/resume and clock jumps: on resume, reconcile by recomputing from wall clock rather than assuming elapsed ticks.

**IPC:** events `engine://block-changed`, `engine://tick`, `engine://session-updated`, `engine://score-updated`; commands `engine_get_state`, `engine_override` (manual skip/complete a block), `engine_pause`, `engine_resume`.

**Acceptance**
- With a schedule loaded, advancing the clock into a deep-work block emits `DeepWorkStarted` exactly once and creates one `focus_sessions` row.
- Crossing midnight and DST does not double-fire or drop transitions (covered by integration tests with an injectable `Clock`).

### F3 — Deep Work Mode

**Requirements**
- When a `deep_work` block activates, the system enters **Focus Mode**: open a dedicated **fullscreen, always-on-top** Tauri window (`FocusMode.tsx`) announcing the block, with a start affordance and a live focus timer.
- Track focus duration in real time; persist to the `focus_sessions` row.
- Future-ready domain hooks `on_deep_work_start()` / `on_deep_work_end()` exist as engine extension points (trait methods / event subscribers), even if their only subscriber today is logging + the focus window.
- The focus window communicates the block's purpose and remaining time; a minimal "what am I working on?" intent field SHOULD be captured and stored in `focus_sessions` (add `intent TEXT` if desired — record as migration).

**IPC:** `focus_window_open`, `focus_window_close`, `focus_session_heartbeat`, event `engine://focus-tick`.

**Acceptance**
- Deep-work activation opens the fullscreen focus window within 1s and starts a visible, smooth countdown.
- Timer continues correctly across window minimize/restore and reflects real elapsed time.

### F4 — Website Blocking (provider abstraction)

**Requirements**
- A `BlockProvider` **trait** with `block(&self, domains)`, `unblock(&self)`, `status(&self)`.
- **MockBlockProvider** first: records intended blocks in memory/DB and emits events; performs no OS changes. This is the MVP default and what the UI is validated against.
- Real Windows provider (Phase 3): `WindowsHostsBlockProvider` (edit `hosts` via the privileged helper) and/or a Windows Filtering Platform approach for browsers that bypass hosts. The trait MUST hide which mechanism is used.
- Block list is user-configured (`youtube.com`, `instagram.com`, …), stored in user settings.
- Policy: **block during `deep_work`**, **allow during `break`** and unscheduled time. The engine drives `block()`/`unblock()` on transitions.
- Attempting to reach a blocked site during deep work SHOULD be recordable as a `distraction_attempt` violation (real detection is Phase 3; mock can simulate).

**IPC:** `blocklist_get`, `blocklist_set`, `blocking_status`, event `enforcement://changed`.

**Acceptance**
- On `DeepWorkStarted`, the active provider's `block()` is called with the configured domains; on `BreakStarted`/block end, `unblock()` is called.
- Switching providers (mock ↔ windows) requires no change to engine or UI code.

### F5 — Application Blocking (platform abstraction)

**Requirements**
- An `AppBlockProvider` **trait**: `detect_running(&self)`, `close(&self, app)`, `prevent_launch(&self, apps)` (best-effort), `status(&self)`.
- **MockAppBlockProvider** first. Real Windows provider (Phase 3) uses process enumeration (`sysinfo`) to detect, and the privileged helper to terminate; `prevent_launch` is **best-effort** and explicitly may be unavailable — the trait reports capability.
- User configures blocked apps (Discord, Telegram, WhatsApp, Steam) by executable/display name.
- During `deep_work` with enforcement on, detected blocked apps are closed and the attempt recorded as a `distraction_attempt` violation.
- MUST be allow-listed/safe: never terminate system-critical processes; operate only on the user-configured set.

**IPC:** `appblock_get`, `appblock_set`, `appblock_status`.

**Acceptance**
- Mock provider reports a simulated "Discord running" → engine issues `close()` during deep work and logs a violation.
- Capability flags (`can_prevent_launch`) are surfaced to the UI so it can show honest state.

### F6 — Break Enforcement

**Requirements**
- When a `break` block starts, open a **fullscreen overlay** (`BreakOverlay.tsx`) that the user **cannot immediately dismiss**.
- Overlay shows: a **countdown timer** for the break duration, a **water reminder**, and a **walk/stretch reminder**, with calm motion.
- The dismiss/"I'm done" button is **disabled until a minimum portion of the break elapses** (configurable, default: full break duration for MVP; SHOULD support an early-finish after e.g. 80%). Closing the window early or killing focus is recorded.
- Completion methods — MVP: **manual completion button** after the timer. Roadmap: step detection, phone companion, webcam verification (scaffold the `BreakVerifier` trait; only `ManualVerifier` implemented).
- Outcome persisted to `break_sessions.outcome` (`completed|skipped|partial`).

**IPC:** `break_window_open`, `break_complete`, `break_status`, events `engine://break-started`, `engine://break-ending`, `engine://break-completed`.

**Acceptance**
- Break activation shows the fullscreen overlay; the completion button is disabled until the timer condition is met.
- Completing writes `outcome='completed'`; force-closing writes `outcome='skipped'` and a `skipped_break` violation.

### F7 — Consequence System (rule engine)

**Requirements**
- Extensible, **data-driven rule engine** in `core`: a rule is `(trigger event, condition, effect)`. Effects: emit warning, apply `score_delta`, escalate severity.
- MVP rules: `skipped_break → score_delta = -10, warning`; `aborted deep-work session → score_delta = -15`; `distraction_attempt → score_delta = -2 each` (capped).
- Rules MUST be expressed as data (a `Vec<Rule>` or table-driven), not hard-coded `if` branches scattered through the engine, so new rules are added in one place.
- Every effect writes a `violations` row and emits `ViolationRecorded`.

**IPC:** `violations_list`, event `engine://violation`.

**Acceptance**
- Skipping a break creates exactly one `violations` row with `score_delta = -10` and decrements the day's score on recompute.
- Adding a new rule requires touching only the rules table/list and its unit test.

### F8 — Focus Score

**Requirements**
- Pure scoring function in `core::scoring` producing **0–100** for a local day from: deep-work completion ratio, break compliance ratio, distraction attempts, and violations.
- Suggested model (tunable, document the weights): start at 100; `score = round(100 * (0.6*deep_work_ratio + 0.4*break_ratio)) − distraction_penalty − violation_penalty`, clamped to [0,100]. Exact weights live in one constant block.
- Recompute on relevant events and at day rollover; upsert one `focus_scores` row per `local_date`.
- Store daily history for analytics.

**IPC:** `score_today`, `score_history { from, to }`, event `engine://score-updated`.

**Acceptance**
- A day with all deep-work completed and all breaks taken yields 100; skipping one break and aborting one session produces a deterministic, test-asserted lower score.

### F9 — Analytics Dashboard

**Requirements**
- Charts (Recharts): **daily focus score** (line/area over time), **deep-work hours** (bar per day), **weekly consistency** (heatmap or radial). All read from `focus_scores` + session tables via commands.
- Dashboard summarizes today + trends; all aggregation happens in Rust commands, frontend only renders.

**IPC:** `analytics_overview`, `analytics_range { from, to }`.

**Acceptance**
- With ≥7 days of seeded history, all three charts render correct values and update when a new day's score is written.

### F10 — Notification System

**Requirements**
- `NotificationService` **trait**; default impl wraps `tauri-plugin-notification`.
- System notifications for: **Deep Work Started**, **Break Started**, **Break Ending** (e.g., 60s warning), **Schedule Complete**.
- Notifications are driven by engine events; the service is swappable (e.g., future in-app toast or DND-aware impl).

**IPC:** internal (engine → service); setting `notifications_enabled`.

**Acceptance**
- Each engine event fires exactly one corresponding OS notification with correct copy; disabling in settings suppresses them without affecting enforcement.

---

## 8. Tauri IPC contract (normative)

The Rust↔TS boundary is typed and **generated** (ts-rs/specta). Frontend MUST import from `src/ipc/generated/types.ts`; never hand-redeclare DTOs.

**Command naming:** `snake_case`, grouped by domain (`schedule_*`, `block_*`, `engine_*`, `break_*`, `score_*`, `analytics_*`, settings). Each command returns `Result<T, AppError>` where `AppError` serializes to `{ code, message, details? }`.

**Event naming:** namespaced strings (`engine://block-changed`, `enforcement://changed`, `engine://score-updated`, …). Payloads are typed DTOs. The frontend subscribes in `src/ipc/events.ts` and updates Zustand stores; **no business logic in the handler** beyond mapping payload → store.

**Golden rule:** the frontend may only *read* engine-derived state (current block, countdowns, scores) from events/commands. It never computes them. If a value can be derived from the schedule + clock, Rust derives it.

---

## 9. UI/UX & motion design spec

**Direction: Dark, minimal, focus-first.** Near-black canvas, a single restrained accent, generous whitespace, and purposeful micro-animation. Reference feel: Linear's precision + Things 3's calm. The app should feel like a quiet instrument, not a dashboard. Motion exists to make state changes *legible* — every transition answers "what just changed and why."

### 9.1 Design tokens (define in `src/design/tokens.css`, consume via Tailwind theme)

**Color — dark theme is the default and primary.** Define as CSS variables so a future light theme is a token swap.

```
--bg-base:      #0A0A0B   /* app canvas, near-black */
--bg-surface:   #121214   /* cards, panels */
--bg-elevated:  #1A1A1E   /* popovers, dialogs */
--bg-overlay:   rgba(8,8,10,0.72)  /* scrims, break overlay base */
--border-subtle:#232327
--border-strong:#34343A
--text-primary: #F4F4F5
--text-muted:   #A1A1AA
--text-faint:   #6B6B73
--accent:       #6E56CF   /* single focus accent (calm indigo/violet) */
--accent-soft:  rgba(110,86,207,0.14)
--success:      #3FB950
--warning:      #D29922
--danger:       #F85149
```

- **One accent only.** Deep-work = accent; break = a cool teal/green (`--success`-adjacent); violations = `--danger`. Never introduce a second brand color for decoration.
- Contrast MUST meet WCAG AA for text. `--text-muted` on `--bg-surface` is the floor for body text.

**Typography**
- Font: **Inter** (or a near-identical variable sans) for UI; a **monospace** (e.g., JetBrains Mono / SF Mono) for timers and numeric stats so digits don't jitter (`font-variant-numeric: tabular-nums`).
- Scale (rem): 12 / 13 / 14(base) / 16 / 20 / 28 / 40 / 64(focus countdown). Tight, deliberate hierarchy — avoid more than 3 sizes per screen.
- Weight: 400 body, 500 labels, 600 headings. No heavy/black weights.

**Spacing & radius**
- 4px base grid; common steps 4/8/12/16/24/32/48/64.
- Radius: 8px (controls), 12px (cards), 16px (modals), full (pills/avatars).
- Borders are 1px and subtle; rely on background elevation, not heavy outlines, for depth.

**Elevation**
- Depth via subtle layered backgrounds + soft shadows, never harsh drop shadows. Example dialog shadow: `0 8px 40px rgba(0,0,0,0.5)`. Focus/break overlays use a backdrop blur (`backdrop-filter: blur(20px)`).

### 9.2 Motion system (define in `src/design/motion.ts`; implement with Framer Motion)

Motion is **fast, soft, and consistent**. Centralize all durations/easings/variants — components import them, never inline magic numbers.

**Timing**
- Micro (hover, toggle, press): **120–160ms**.
- Standard (enter/exit, panel, list item): **200–280ms**.
- Expressive (route change, focus/break overlay entrance): **350–500ms**.
- Easing: standard `cubic-bezier(0.22, 1, 0.36, 1)` (easeOutExpo-ish) for entrances; `cubic-bezier(0.4, 0, 1, 1)` for exits. Springs for physical elements (timeline now-indicator, score gauge): Framer `type:"spring", stiffness: 260, damping: 30`.

**Rules**
- Respect **`prefers-reduced-motion`**: provide a reduced variant set that swaps transforms for instant/opacity-only. This MUST be wired globally.
- Animate `transform` and `opacity` only (GPU-friendly). Avoid animating layout-affecting properties except via Framer's `layout` where intended.
- **Stagger** list/timeline entrances (`staggerChildren: 0.03–0.05`).
- Number transitions (scores, countdowns): animate value with a tween, not a hard swap; timers tick smoothly (no flashing).
- Page/route transitions: shared-layout where natural (Framer `layoutId`) — e.g., a schedule card expanding into the editor.

**Signature moments (must feel premium):**
1. **Focus Mode entrance** — canvas dims, the focus card scales up from 0.96 with a soft blur-in over ~450ms; the countdown's first digit set animates in. The world visibly "narrows."
2. **Break overlay** — backdrop blur ramps in, a breathing ring (gentle scale loop) anchors the screen, water/walk reminders fade/slide in staggered. Calm, not alarming.
3. **Score update** — the daily score gauge springs to its new value with a brief accent glow; deltas (+/–) rise and fade.
4. **Block transition on the timeline** — the now-indicator glides (spring) to the new block; the active block pill subtly pulses once.

### 9.3 Screens

**Global shell:** left rail nav (Dashboard, Schedules, Analytics, Settings) — icon + label, collapsible; thin top bar showing the current block + time remaining as a persistent "status pill"; system tray icon mirrors state. Empty states are designed, not blank.

1. **Dashboard (Today)** — hero: current block, large monospace countdown, today's focus score gauge. Below: today's timeline (horizontal or vertical), next-up block, quick "enter focus / start break" affordances, today's compliance summary. This is the default window.
2. **Schedules** — list/grid of schedule cards (name, block count, accent, active badge) with create/duplicate/delete. Weekly template assignment view (Mon–Sun → schedule pickers).
3. **Schedule Editor** — the day as an editable timeline; add/drag/resize blocks; per-block kind, label, enforcement toggle, times. Live validation (overlaps flagged inline). Card→editor uses shared-layout transition.
4. **Focus Mode (separate fullscreen window)** — minimal: block label, optional intent line, giant tabular-nums countdown, subtle progress ring, "what's blocked" affordance. Nothing else competes for attention.
5. **Break Overlay (separate fullscreen window)** — breathing ring, countdown, water + walk reminders, disabled-until-eligible completion button with a clear "available in mm:ss" hint.
6. **Analytics** — score-over-time, deep-work hours, weekly consistency; range selector; calm, sparse charts (thin lines, muted gridlines, accent highlights).
7. **Settings** — blocklist (websites), app blocklist, enforcement strictness, notifications toggle, theme, data export/wipe (local), provider/enforcement status with honest capability flags, AI provider (scaffold: "Local Ollama — coming soon").

### 9.4 Component inventory (build in `components/primitives` first)
Button (primary/ghost/danger), Toggle, Slider, Select, Dialog/Sheet, Tooltip, Tabs, Card, Pill/Badge, ProgressRing, ScoreGauge, Countdown (monospace), Timeline + BlockPill + NowIndicator, Toast, EmptyState, StatPill. All themed from tokens; all motion from the central variants.

### 9.5 Accessibility & polish bar
- Full keyboard nav; visible focus rings (accent, 2px). 
- All interactive targets ≥ 32px.
- `prefers-reduced-motion` honored everywhere.
- No layout shift on data load (skeletons or reserved space).
- 60fps target for all animations; never block the main thread on engine events.

---

## 10. Frontend state management (Zustand)

- Stores are **thin mirrors** of Rust-owned state, updated by event subscriptions. No derivation of schedule/score logic on the client.
- `engineStore`: `currentBlock`, `blockState`, `secondsRemaining`, `engineStatus`, `todayScore`. Updated by `engine://*` events.
- `scheduleStore`: cached schedule list + active schedule for editor UX; mutations go through commands and re-read.
- `uiStore`: theme, open dialogs, transient UI only.
- Countdown display: the store holds the authoritative `endsAt` (from Rust); the UI computes the *displayed* tick locally for smoothness but reconciles to engine truth on every `engine://tick`.

---

## 11. Error handling, logging, testing

**Error handling**
- Domain/library code uses `thiserror` typed errors (`core::Error`, `application::Error`, per-adapter errors). Top-level binary may use `anyhow`.
- **No `unwrap()`/`expect()`/`panic!` in non-test code paths.** Recoverable failures return `Result`; the IPC layer maps them to `AppError { code, message }`.
- The engine MUST never crash the app: a failing tick logs an error event and continues.

**Logging (`tracing`)**
- Structured spans around: engine ticks/transitions, command handlers, DB ops, provider calls.
- Two subscriber layers: pretty stdout (dev) + rolling file in app-data dir (`logs/`). Log level via env (`RUST_LOG`), default `info`.
- Log every enforcement action and violation at `info`; never log user content beyond what's needed.

**Testing**
- **Unit (core):** schedule resolution, block-at-instant, state-machine transitions, scoring (incl. clamp/edge), rule engine — all pure, fully covered, including DST/midnight/empty-schedule cases.
- **Integration (application + infra):** engine against an **injectable `Clock`** and an in-memory/temp SQLite DB; assert correct events, session rows, and idempotency (no double-fire). SQLx queries verified at compile time.
- **Provider tests:** mock providers assert the engine calls `block`/`unblock`/`close` at the right transitions.
- **Frontend:** component tests for primitives + a smoke test that event payloads update stores correctly (mock IPC).
- CI MUST run `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `tsc --noEmit`, `eslint`, and frontend tests.
- **Rust docs:** every public item in `core`/`application` has a doc comment; `cargo doc` builds clean.

---

## 12. Security & privacy (hard requirements)

- **No telemetry. No analytics SDKs. No crash reporting to third parties. No accounts.**
- **Local-first:** all data in the local SQLite file; nothing leaves the device. The only permitted future network egress is a user-explicitly-enabled AI provider (off by default; not in MVP).
- Tauri allowlist/capabilities scoped to the minimum (DB path, notifications, windowing, autostart, the privileged-helper pipe). No broad shell/HTTP capabilities.
- The privileged helper (Phase 3) MUST validate every request, operate only on the user-configured block sets, refuse system-critical targets, and be fully auditable in logs.
- Provide **local data export and wipe** in Settings.

---

## 13. Build, run & tooling

**Prerequisites:** Rust (stable) + Cargo, Node ≥ 20 + pnpm (or npm), the Tauri v2 prerequisites for the OS (on Windows: MSVC build tools + WebView2, which ships with Windows 11).

**Dev**
```bash
pnpm install
pnpm tauri dev          # runs Vite + Rust with hot reload
```

**DB migrations** run automatically on app start via SQLx migrator against the app-data DB. For local dev, optionally seed demo data behind a `--seed` flag / dev-only command.

**Quality gates (run before commit / in CI)**
```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
pnpm tsc --noEmit && pnpm lint && pnpm test
```

**Build / package**
```bash
pnpm tauri build        # produces installers; Windows: .msi / NSIS .exe
```
- Windows release SHOULD be code-signed (document the signing step; not required for local dev).
- Generate TS types from Rust as part of the build (ts-rs/specta step) so `src/ipc/generated/types.ts` is never stale.

---

## 14. Definition of done (per feature)
A feature is "done" only when: it compiles with zero clippy warnings; has unit/integration tests for its core logic; its IPC types are generated (not hand-written); its UI honors the design tokens + motion system + reduced-motion; errors are typed and surfaced; and its acceptance criteria (§7) pass.

---

## 15. Phased roadmap — build in this order

> Each phase ends with a **compiling, runnable, tested** app. Do not start a phase before the previous phase's exit criteria pass.

### Phase 1 — The reliable core (no enforcement, no elevation)
**Scope:** Project scaffold (Tauri v2 + React/Vite/Tailwind/Zustand); clean-architecture module tree; SQLite + migrations `0001`+`0002`; `core` entities + schedule resolution + state machine + scoring (all unit-tested); the **engine** with EventBus and injectable Clock; schedule CRUD/duplicate + weekly templates (F1); session engine (F2); focus score (F8); notifications (F10); Dashboard, Schedules, Schedule Editor, Analytics, Settings screens with the full design system + motion. Deep Work (F3) and Break (F6) windows open and run timers. Enforcement (F4/F5) and consequences (F7) are **present as traits with mock providers** and wired to the engine, but do nothing to the OS.
**Exit criteria:** Create the example schedule; the engine drives the day; deep-work/break windows appear on transitions; scores compute and chart; all tests + quality gates green. A genuinely usable, premium-feeling, *non-adversarial* app.

### Phase 2 — Enforcement behind mocks + consequence engine
**Scope:** Flesh out `BlockProvider` / `AppBlockProvider` / `BreakVerifier` traits and the **data-driven rule engine** (F7); break overlay enforces the no-early-dismiss rule and records outcomes; distraction-attempt simulation via mock providers; full consequence → violation → score-delta loop; Settings exposes blocklists, app blocklist, strictness, and honest capability flags. Everything testable with **zero OS-level risk**.
**Exit criteria:** Skipping a break and aborting a session produce the correct violations and score changes; provider swap requires no engine/UI change; overlay cannot be dismissed early.

### Phase 3 — Real Windows enforcement
**Scope:** Privileged helper (UAC-once or Windows Service) + named-pipe IPC; `WindowsHostsBlockProvider` (+ WFP fallback for browsers that bypass hosts); `WindowsProcessBlockProvider` (detect via `sysinfo`, terminate via helper, best-effort prevent-launch with capability reporting); graceful degradation to log-only if elevation denied; real distraction-attempt detection feeding violations.
**Exit criteria:** During deep work on Windows, configured sites are unreachable and configured apps are closed; during breaks they're restored; denial of elevation degrades safely with clear UI.

### Phase 4+ — Future roadmap (scaffold-only in MVP)
macOS enforcement (signing/notarization, TCC, hosts/network extension) and Linux enforcement; **AI layer** (real `AiProvider` + local Ollama: schedule suggestions, end-of-day review, adaptive rules) — off by default, local-only; advanced break verification (step/phone-companion/webcam); recurring-schedule UI on top of the existing recurrence schema; richer anti-distraction analytics; optional encrypted local backup/export.

---

## 16. Cross-cutting acceptance for the MVP (Phases 1–2)
- App launches to Dashboard, dark/minimal/premium, ≤ 2s cold start.
- The example schedule runs a full simulated day (with an injectable/debug clock) producing correct transitions, sessions, breaks, violations, and a daily score.
- Zero business logic in React; all derived state comes from Rust.
- All quality gates green; `cargo doc` builds; no `unwrap` in app code.
- No network calls; data export + wipe work.

---

## 17. Decisions & open questions log
**Decided:** Tauri v2; SQLx/SQLite with TEXT-UTC timestamps; Windows-first real enforcement; dark/minimal/focus-first UI; Framer Motion + Recharts; mock-first providers; friction-not-prison enforcement philosophy.

**Open (resolve before the relevant phase):**
- Single crate vs Cargo workspace for `core`/`application` (default: single crate, promote if needed) — Phase 1.
- ts-rs vs specta/tauri-specta for type generation — Phase 1.
- Break early-finish threshold (default: full duration; consider 80%) — Phase 2.
- Privileged helper: UAC-on-demand vs installed Windows Service — Phase 3.
- Browser-bypass strategy for website blocking (hosts file vs WFP vs extension) — Phase 3.
- Exact focus-score weights (start with §F8 model; tune with real usage) — Phase 1, revisit Phase 4.

---

*End of PRD v1.0.*
