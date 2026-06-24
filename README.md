<div align="center">

<img src="landing/favicon.svg" alt="DeepWork OS" width="84" height="84" />

# DeepWork OS

**Make your schedule impossible to ignore.**

A local-first desktop app that turns your daily plan into a system that enforces itself —
measured, escalating, *always-defeatable* friction that keeps you on task.
Not a Pomodoro timer: the engine decides what block is active and applies real
consequences. No accounts, no telemetry, no network.

[![License: MIT](https://img.shields.io/badge/License-MIT-43e0bd.svg)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11-08090b)
![Built with Tauri](https://img.shields.io/badge/built%20with-Tauri%20v2%20%C2%B7%20Rust%20%C2%B7%20React-14a98c)

[**Website**](https://landing-taupe-gamma.vercel.app) ·
[**Download for Windows**](https://landing-taupe-gamma.vercel.app/downloads/DeepWork-OS-Setup.exe)

</div>

---

## Why

Most focus tools are easy to ignore — you start a timer and quietly close it. DeepWork OS
treats your **schedule as the source of truth**. A Rust engine continuously computes which
block should be active from the wall clock and applies exactly as much friction as the moment
calls for. The guiding principle is **friction, not a prison**: every consequence is
proportionate and can be overridden deliberately — never deception, never a hard lockout.

## Features

- **Second-accurate schedule engine** — a Tokio loop ticks every second and reconciles to the
  wall clock, surviving sleep/resume, clock jumps, and DST.
- **Website blocking** — during enforced blocks, a managed `hosts` region is rewritten via an
  on-demand elevated helper, and self-heals if bypassed.
- **App enforcement** — blocked apps are detected and closed mid-block, with a hard-coded
  safelist that never touches the system or DeepWork itself.
- **Breaks that actually happen** — mandatory breaks take over every monitor with a calm
  full-screen overlay, ring a bell, and warn you before they start.
- **Screen-lock for away-time** — enforced routines (meals, family, reading) cover the screen
  so you step away; defeatable with a recorded override.
- **Focus score & analytics** — every violation and completed block feeds a daily score,
  deep-work hours, streaks, and weekly trends.
- **Runs from boot** — launches with Windows into the tray, controllable any time.
- **Local-first & private** — SQLite on your machine; no accounts, no telemetry, no network.

> **Status.** The core engine, breaks, screen-lock, analytics, and Windows enforcement are
> implemented and run under `pnpm tauri dev`. Packaged website-blocking requires shipping the
> elevated helper as a sidecar (tracked in `CLAUDE.md`); app/screen enforcement work in
> packaged builds today. See `PRD.md` §15 for the full roadmap.

## Tech stack

Tauri v2 · Rust · React 19 · TypeScript · Tailwind CSS v4 · Zustand · SQLite (SQLx) ·
Motion. IPC types are generated from Rust via `ts-rs` — never hand-written.

## Architecture

Clean Architecture, dependencies pointing inward
(`ipc → application → core`, `infrastructure → application/core`):

```
src-tauri/src/
  core/            Pure domain — entities, time, state machine, scoring, rules. No I/O.
  application/     The Schedule Engine, event bus, port traits, use-case services.
  infrastructure/  SQLite repos (SQLx), system clock, notifications, enforcement providers.
  ipc/             Tauri commands, event re-emission, windows, tray, bootstrap.
src/               React delivery layer — design system, Zustand stores, screens. No logic.
landing/           Marketing site (static; deployed to Vercel).
```

All schedule/score/enforcement logic lives in **Rust**; React only renders engine state and
sends intents.

## Getting started

**Prerequisites:** Rust (stable) + Cargo · Node ≥ 20 + pnpm · Windows: MSVC build tools +
WebView2 (bundled with Windows 11).

```bash
pnpm install
pnpm tauri dev          # Vite + Rust, hot reload
```

On first run you have no schedule — the app guides you to create one (or load a template).
Migrations run automatically against `%APPDATA%/com.deepworkos.app/deepwork.db`.

## Build

```bash
pnpm tauri build        # Windows: .msi + NSIS .exe in src-tauri/target/release/bundle/
```

## Quality gates

```bash
# Rust (in src-tauri/)
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test

# Frontend
pnpm tsc --noEmit
pnpm lint
pnpm test

pnpm gen:types          # regenerate IPC types from Rust
```

## Contributing

Issues and PRs are welcome. Please keep the architecture boundaries intact (no business logic
in React), run the quality gates above before opening a PR, and see `CLAUDE.md` for
conventions, the pinned toolchain, and the decisions log.

## License

[MIT](LICENSE) © mohitakki
