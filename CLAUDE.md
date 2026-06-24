# CLAUDE.md — DeepWork OS

Operating guide for AI coding agents and human maintainers. The **source of truth for *what* to build is `PRD.md`**; this file records *how* we build it here, the **pinned toolchain**, conventions, and the decisions log. When `PRD.md` and reality disagree (e.g. a library moved to a new major), this file records the resolved decision.

> Read `PRD.md` §15 (phased roadmap) before starting work. Build **in phase order**. After every phase the app MUST compile, pass tests, and run.

---

## 1. What this is

DeepWork OS is a **local-first desktop schedule-enforcement app** (Tauri v2 + Rust + React). Not a Pomodoro timer — a system that decides what block is active and applies escalating, defeatable friction to keep the user on plan. All business logic lives in **Rust**; React only renders state and sends intents.

Core principles (from PRD §1, do not violate):
1. Local-first & private — no telemetry, no accounts, no network calls (except a future opt-in AI provider).
2. The schedule is the source of truth — the **engine**, not the UI, decides the active block & enforcement.
3. Friction, not a prison — measured, escalating, always defeatable. Never deception or irreversible lockout.
4. Business logic in Rust — React MUST NOT compute schedule state, scores, or enforcement decisions.
5. Premium-by-default UI — calm, dark, minimal, animated. Motion communicates state, never decoration.
6. Extensible by abstraction — blocking, notifications, AI are trait boundaries with a mock impl first.

---

## 2. Pinned toolchain & dependency versions

Versions resolved against the registries on **2026-06-23** and pinned to **latest stable**, per the user's "use the latest version of each package" directive. The PRD names libraries but not versions; where "latest" forced a **major** bump beyond what the PRD assumed, it is recorded in the Decisions Log (§8).

Local environment verified: Node 20.20, pnpm 10.33, npm 10.8, Rust 1.95, cargo 1.95, tauri-cli 2.11.

### Frontend (npm)
| Package | Version | Notes |
|---|---|---|
| react / react-dom | `19.2.7` | **PRD said React 18 → using 19** (latest). |
| typescript | `6.0.3` | strict mode on. |
| vite | `8.0.16` | |
| @vitejs/plugin-react | `6.0.2` | |
| tailwindcss | `4.3.1` | **v4** — CSS-first config, no `tailwind.config.ts`/`postcss.config.js`. |
| @tailwindcss/vite | `4.3.1` | Tailwind v4 Vite plugin (replaces PostCSS pipeline). |
| zustand | `5.0.14` | thin client mirror only. |
| motion | `12.40.0` | The package formerly published as `framer-motion`. Import from `motion/react`. |
| recharts | `3.8.1` | analytics charts. |
| lucide-react | `1.21.0` | icons (lucide moved to 1.x). |
| @tauri-apps/api | `2.11.1` | |
| @tauri-apps/cli | `2.11.3` | |
| @tauri-apps/plugin-notification | `2.3.3` | |
| @tauri-apps/plugin-autostart | `2.5.1` | |
| @tauri-apps/plugin-global-shortcut | `2.3.2` | |
| vitest | `4.1.9` | frontend tests. |
| @testing-library/react | `16.3.2` | |
| jsdom | `29.1.1` | test DOM. |
| eslint | `10.5.0` | flat config. |

### Backend (crates) — `src-tauri/Cargo.toml`
| Crate | Version | Features |
|---|---|---|
| tauri | `2.11.3` | |
| tauri-build | `2.6.3` | build dep |
| tokio | `1.52.3` | `rt-multi-thread`, `macros`, `sync`, `time` |
| sqlx | `0.9.0` | `runtime-tokio`, `sqlite`, `macros`, `migrate`, `chrono`, `uuid` |
| thiserror | `2.0.18` | domain errors |
| anyhow | `1.0.102` | top-level binary only |
| tracing | `0.1.44` | |
| tracing-subscriber | `0.3.23` | `env-filter`, `fmt` |
| tracing-appender | `0.2.5` | rolling file logs |
| serde / serde_json | `1.0.228` / `1.0.150` | `derive` |
| uuid | `1.23.3` | `v4`, `serde` |
| chrono | `0.4.45` | `serde` |
| sysinfo | `0.39.5` | process enumeration (Phase 3) |
| ts-rs | `12.0.1` | **chosen over specta/tauri-specta** for IPC type gen (see §8). |
| tauri-plugin-notification | `2.3.3` | |
| tauri-plugin-autostart | `2.5.1` | |
| tauri-plugin-global-shortcut | `2.3.2` | |
| tauri-plugin-single-instance | `2.4.2` | |

> When adding a dependency, pin to the latest stable and add a row here.

---

## 3. Architecture (Clean Architecture, dependencies point inward)

```
core/            Pure domain. No I/O, no Tauri, no SQL. std + tiny utils only.
application/     Use cases. Engine, EventBus, ports (traits), command handlers. Depends on core.
infrastructure/  Adapters implementing ports: SQLx repos, clock, notifications, mock providers, AI scaffold.
ui (ipc/)        Tauri commands, event re-emission, window mgmt, tray, DI wiring.
src/ (React)     Delivery layer only. Renders state, sends intents. ZERO business logic.
```

Dependency rule: `ipc → application → core`, `infrastructure → application/core`. `core` depends on nothing inward.

**Crate layout:** single `src-tauri` crate with a module tree (PRD §5 default). Promote `core`+`application` to a workspace member only if compile/test isolation demands it; module boundaries are drawn so this is mechanical.

**Engine (the heart, PRD §4.3):** a Tokio task ticks (default 1s, configurable) + reacts to triggers (schedule edited, resume, override). Each evaluation computes the active block from active schedule + wall clock (pure fn in `core`), detects transitions, emits **DomainEvents** on a `tokio::sync::broadcast` bus. Tauri subscribes and re-emits to the frontend via `app.emit`. Must survive sleep/resume, clock jumps, DST, mid-block start, rapid edits — reconcile by **recomputing from wall clock**, never by assuming elapsed ticks.

Engine event names (normative, do not rename): `BlockUpserted`, `BlockActivated`, `BlockEnded`, `BlockTransition{from,to}`, `DeepWorkStarted`, `DeepWorkEnded`, `BreakStarted`, `BreakStarting{block_id,seconds_until}`, `BreakEnding`, `BreakCompleted`, `BreakSkipped`, `ScreenLockStarted{block_id,label}`, `ScreenLockEnded{block_id}`, `ViolationRecorded`, `ScheduleCompleted`, `FocusScoreUpdated`, `EnforcementChanged{active,providers}`.

Block lifecycle: `Upcoming → Active → Completed`, side-paths `Active → Skipped`, `Active → Violated`. Transitions are pure functions in `core`; persistence/notifications are side effects in `application`/`infrastructure`.

---

## 4. IPC contract (normative)

- Commands: `snake_case`, grouped by domain (`schedule_*`, `block_*`, `engine_*`, `break_*`, `score_*`, `analytics_*`, settings). Each returns `Result<T, AppError>`; `AppError` serializes to `{ code, message, details? }`.
- Events: namespaced strings (`engine://block-changed`, `enforcement://changed`, `engine://score-updated`, …). Typed DTO payloads.
- **Types are generated, never hand-written.** Rust DTOs derive `ts-rs::TS`; generated output lands in `src/ipc/generated/types.ts` (do not edit). Frontend imports only from there.
- **Golden rule:** frontend only *reads* engine-derived state (current block, countdowns, scores). If it's derivable from schedule + clock, **Rust derives it**. The countdown UI may locally interpolate for smoothness but reconciles to engine truth on every `engine://tick`.

---

## 5. Conventions & guardrails

- **No `unwrap()`/`expect()`/`panic!` in non-test code.** Recoverable failures return `Result`. IPC maps domain errors → `AppError`. The engine tick MUST never crash the app: log + continue.
- Domain/library code uses `thiserror`; the top-level binary may use `anyhow`.
- Timestamps: **UTC ISO-8601 TEXT** in SQLite. Local-date columns are `'YYYY-MM-DD'` local.
- Every public item in `core`/`application` has a doc comment; `cargo doc` builds clean.
- `tracing` spans around engine ticks/transitions, command handlers, DB ops, provider calls. Two layers: pretty stdout (dev) + rolling file (`<app-data>/logs/`). Level via `RUST_LOG`, default `info`. Log every enforcement action & violation; never log user content beyond necessity.
- Frontend: TypeScript strict; no business logic; all styling from design tokens; all motion from the central variants in `src/design/motion.ts`; honor `prefers-reduced-motion` globally; animate only `transform`/`opacity`.
- Tauri capabilities scoped to the minimum (DB path, notifications, windowing, autostart, future helper pipe). No broad shell/HTTP.

---

## 6. Commands

```bash
# Install
pnpm install

# Dev (Vite + Rust hot reload)
pnpm tauri dev

# Generate TS types from Rust (runs the ts-rs export tests)
pnpm gen:types          # → cargo test --manifest-path src-tauri/Cargo.toml export_bindings

# Quality gates (must be green before commit / in CI)
cargo fmt --all
cargo clippy --all-targets -- -D warnings        # (run inside src-tauri/)
cargo test                                        # (run inside src-tauri/)
pnpm tsc --noEmit && pnpm lint && pnpm test

# Build installers (Windows: .msi / NSIS .exe)
pnpm tauri build
```

DB migrations (`src-tauri/migrations/`, forward-only) run automatically on app start via the SQLx migrator against `<app-data>/DeepWorkOS/deepwork.db`. Dev seed behind a dev-only command / `--seed`.

---

## 7. Data model (see PRD §6 for full DDL)

Tables: `users`, `schedules`, `schedule_blocks`, `schedule_recurrence`, `weekly_templates`, `focus_sessions`, `break_sessions`, `violations`, `focus_scores`. All have `created_at` (+ `updated_at` where mutable). Booleans are `INTEGER 0/1`. IDs are UUID v4 TEXT. Migration `0001_init.sql` = base; `0002_recurrence.sql` = recurrence + weekly templates. Add new migrations forward-only; never edit a shipped one.

Schedule resolution (pure fn in `core`, must be DST/week-boundary tested): active `weekly_template` weekday assignment → else highest-priority matching `schedule_recurrence` → else the single `schedules.is_active = 1` row.

---

## 8. Decisions log (extends PRD §17)

| Date | Decision | Reason |
|---|---|---|
| 2026-06-23 | **React 19.2** (PRD said 18) | "Use latest" directive; 19 is current stable. No API used here is 18-only. |
| 2026-06-23 | **Tailwind CSS v4** (CSS-first) | Latest major. No `tailwind.config.ts`/`postcss.config.js`; tokens via `@theme` in `tokens.css` + `@tailwindcss/vite`. Deviates from PRD §5 file list. |
| 2026-06-23 | **`motion` v12** instead of `framer-motion` | Same library, current package name. Imports use `motion/react`. |
| 2026-06-23 | **ts-rs** for IPC type generation (resolves PRD §17 open Q) | specta 2 / tauri-specta 2 are still pre-release (RC); ts-rs 12 is stable and sufficient for DTO export. Revisit if rich command-typing is needed. |
| 2026-06-23 | **Single crate** for `core`/`application` (PRD §17 default) | Simplest for MVP; module boundaries keep promotion mechanical. |
| 2026-06-23 | sqlx **0.9** | Latest; compile-time-checked queries via `query!`/offline `.sqlx` data. |
| 2026-06-23 | Vite **8**, TypeScript **6** | Latest majors; no blocking incompatibilities found. |
| 2026-06-23 | SQLx **runtime queries** (`query`/`query_as` + `.bind`) for MVP, not the compile-time `query!` macros | Compile-time checking needs a live `DATABASE_URL` or a committed offline `.sqlx` cache, which makes a clean checkout fail to build without setup. Runtime queries keep the build self-contained. Migrations are still embedded via `sqlx::migrate!`. **Revisit**: add `cargo sqlx prepare` offline cache + switch hot queries to `query!` once the schema stabilizes (PRD §3/§11 intent). |
| 2026-06-23 | `async-trait` **0.1.89** added | Ports are `Arc<dyn Trait>` with async methods; native async-fn-in-trait isn't dyn-compatible yet. |
| 2026-06-23 | **Phase 3 privileged helper = UAC-on-demand named-pipe helper** (resolves PRD §17 open Q) | A separate elevated `deepwork-helper.exe` serves `\\.\pipe\deepworkos-helper`; the app spawns it via `ShellExecuteW("runas")` (one UAC prompt) the first time a deep-work block needs website blocking. Simpler than installing a Windows Service; the helper idle-exits (600s) so no elevated process lingers. |
| 2026-06-23 | **Website blocking = `hosts` file** (resolves PRD §17 browser-bypass Q) | The helper rewrites only a marked managed region (`# >>> DeepWork OS (managed) >>>`) → `0.0.0.0`, then flushes DNS. **Known limitation**: browsers using DNS-over-HTTPS/secure-DNS can bypass `hosts`; WFP is the future hardening path. |
| 2026-06-23 | **App blocking = process termination, no elevation** | `WindowsProcessBlockProvider` enumerates via `sysinfo` and kills same-user processes (works at normal privilege). Hard-coded `CRITICAL` denylist never terminates system processes or DeepWork itself. `prevent_launch` is honestly reported as unavailable (`can_prevent_launch = false`). |
| 2026-06-24 | **Autostart is a persisted setting, default on** | App should launch on PC boot with no manual action after install (user directive), but be user-controllable. New `Settings.autostart_on` (default `true`, `#[serde(default)]` so old stored JSON upgrades cleanly). On the Tauri `setup` hook, `ensure_autostart()` reconciles the OS-level `tauri-plugin-autostart` entry to the saved preference; the `settings_set` command applies changes live via the shared `apply_autostart()` helper (idempotent, only writes on diff, best-effort — startup logs & continues, the command surfaces an `autostart_error`). A "Launch on startup" Toggle lives in the Settings screen. On Windows this writes the main exe path to `HKCU\...\Run`. Capabilities already grant `autostart:allow-enable/disable/is-enabled`. |
| 2026-06-23 | **Engine app-enforcement loop** | During an enforced deep-work block the engine sweeps every `APP_CHECK_TICKS` (5s): detect → close → record **one** `distraction_attempt` per app per block (deduped via `apps_closed_this_block`). `record_violation` split into a lock-free `_inner` to avoid re-locking engine state. |
| 2026-06-24 | **Overlay windows need `set-position`/`set-size` capability** | The break/focus overlays cover each monitor by creating borderless windows and calling `set_position`/`set_size` (`windows.rs::place`). The capability set was missing `core:window:allow-set-position` and `core:window:allow-set-size`, so those calls were silently denied and the break overlay never covered the screen ("break didn't block"). Added both perms; `place()` now logs failures instead of swallowing them. |
| 2026-06-24 | **No forced main-window reveal on every block transition** | `BlockTransition` previously called `windows::reveal_main`, popping/refocusing the main window on every time-slot change (read as an unexpected prompt, and stole focus from the break overlay). Removed; the UI updates reactively and overlays open via their own events. Tray "show" still reveals on demand. |
| 2026-06-24 | **Second-accurate countdowns + pre-break warning** | The engine ticks 1s but evaluated at minute resolution, so `seconds_remaining` stepped by 60s. Added `ScheduleBlock::seconds_remaining_at`/`seconds_until_start` (refined by the sub-minute seconds from `now_utc.second()` — TZ offsets are whole minutes, so UTC seconds == local seconds). Snapshot gains `seconds_to_next_block`; new one-shot `BreakStarting{block_id,seconds_until}` event + notification fires within `break_warning_seconds` of an upcoming break; the Dashboard shows a live "Break starting soon" countdown banner. |

| 2026-06-24 | **Break ring + 1-minute test-break preview** | A bell "ring" plays when a break starts: the bundled `src/assets/break-bell.mp3` (imported so Vite fingerprints/bundles it — offline-first, no CDN), looped to fill ~10s with a fade-out, via `lib/breakRing.ts`. (`src/vite-env.d.ts` adds `vite/client` types so the asset import typechecks.) It's played from the **main window** (App listens for `engine://break-started`; the Settings test button plays it on click) because overlay windows have no user gesture and WebView2 would suppress autoplay there. The **"Start 1-min test"** button (Settings) opens the break overlay via `break_test` → `windows::open_break_test` (URL `index.html#/break?test=1`); the overlay runs a self-contained 60s countdown and its buttons call `break_test_stop` (closes the overlay). The test deliberately bypasses the engine — no session, score, enforcement, or schedule side-effects — so it's a safe pure-UI preview. `open_overlay` was refactored into `open_overlay_url` to reuse the per-monitor machinery for the test URL. |
| 2026-06-24 | **Enforcement is driven by the per-block `enforce` flag, not the kind** | Previously only `DeepWork` blocks blocked sites/apps; an enforced `Work`/`Routine`/`Custom` block was ignored. Now `Engine::enforces(block)` (`enforcement_on && block.enforce && kind != Break`) gates blocking for *any* kind, in `begin_block`, the per-tick maintenance sweep (`tick_active_block`), and lift-on-end (`end_block`). So a routine the user toggled to enforce (e.g. "Dinner", "Reading + Planning") takes over the screen like Deep Work. Deep Work still uniquely owns focus sessions / analytics. UI: focus views now surface a slot when `isFocusSlot(b)` = screen-kind **or** `b.enforce`, with a "Screen blocked" shield indicator. |
| 2026-06-24 | **Enforced away-blocks (routine/sleep) lock the screen, not just block sites** | An enforced `Routine`/`Sleep` block is away-from-keyboard time, so it now covers every screen with a defeatable full-screen overlay (reusing the break overlay window). `Engine::locks_screen(block)` = `enforces(block) && kind ∈ {Routine, Sleep}`; `begin_block` publishes `ScreenLockStarted`, `end_block` publishes `ScreenLockEnded`, and `events.rs` opens/closes the break overlay for them. `BreakOverlay` renders the "step away" lock variant (ember tint, Override button) whenever the active block's kind isn't `break`. Override = `screen_lock_override` → `EngineCommand::OverrideLock` (dismiss overlay, lift enforcement, record a `distraction_attempt` violation) — friction, not a prison. Screen-work kinds (deep work/work/custom) still enforce distraction-blocking only, leaving the screen usable. |
| 2026-06-24 | **Design system retuned to match the marketing site ("Focus Instrument")** | The app's PRD "Observatory" theme (iris/violet accent, Fraunces serif display, Geist Mono) diverged from the landing page. Re-themed `src/design/tokens.css` to a teal-primary / ember-counterpoint palette on near-black surfaces (`#08090b`/`#0f1216`/`#14181d`) with low-alpha white hairline borders, and swapped fonts to **Bricolage Grotesque** (display) + Hanken Grotesk (body) + **JetBrains Mono** (tabular). Fonts load via bundled `@fontsource-variable/*` weight-axis subsets (offline-first; no CDN). Primary-button/logo ink switched to dark (`#04130f`) for contrast on the lighter teal. Components are token-driven, so the swap cascades; only white-on-accent contrast spots were touched. The marketing site (`landing/`) self-hosts the same three families under `landing/fonts/`. |

Open questions still deferred to their phase (PRD §17): break early-finish threshold (Phase 2), focus-score weight tuning (Phase 4).

### Phase 3 packaging follow-up (not yet done)
Real enforcement is wired and works under `pnpm tauri dev` (both `deepwork-os.exe` and `deepwork-helper.exe` build into `target/debug` side-by-side, and the app locates the helper next to its own exe). For a **packaged installer**, the helper must ship alongside the main exe: add it as a Tauri **`bundle.externalBin`** sidecar (`deepwork-helper`) so the MSI/NSIS bundle includes the triple-suffixed binary. Until then, the installed app's website blocking will fall back to log-only (process/app blocking still works). App-blocking and the whole engine are unaffected.

---

## 9. Definition of done (per feature, PRD §14)

Compiles with zero clippy warnings; unit/integration tests for its core logic; IPC types generated (not hand-written); UI honors tokens + motion + reduced-motion; errors typed & surfaced; acceptance criteria (PRD §7) pass.
