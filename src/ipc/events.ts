/**
 * Typed wrappers around Tauri event subscriptions. Handlers map payloads into
 * Zustand stores — no business logic here (PRD §8).
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type { DomainEvent, EngineSnapshot } from "./generated";

export const onTick = (cb: (s: EngineSnapshot) => void): Promise<UnlistenFn> =>
  listen<EngineSnapshot>("engine://tick", (e) => cb(e.payload));

export const onBlockChanged = (cb: (e: DomainEvent) => void): Promise<UnlistenFn> =>
  listen<DomainEvent>("engine://block-changed", (e) => cb(e.payload));

export const onScoreUpdated = (cb: (e: DomainEvent) => void): Promise<UnlistenFn> =>
  listen<DomainEvent>("engine://score-updated", (e) => cb(e.payload));

export const onViolation = (cb: (e: DomainEvent) => void): Promise<UnlistenFn> =>
  listen<DomainEvent>("engine://violation", (e) => cb(e.payload));

export const onEnforcementChanged = (cb: (e: DomainEvent) => void): Promise<UnlistenFn> =>
  listen<DomainEvent>("enforcement://changed", (e) => cb(e.payload));

export const onScheduleCompleted = (cb: (e: DomainEvent) => void): Promise<UnlistenFn> =>
  listen<DomainEvent>("engine://schedule-completed", (e) => cb(e.payload));

export const onBreakStarted = (cb: (e: DomainEvent) => void): Promise<UnlistenFn> =>
  listen<DomainEvent>("engine://break-started", (e) => cb(e.payload));

export const onBreakStarting = (cb: (e: DomainEvent) => void): Promise<UnlistenFn> =>
  listen<DomainEvent>("engine://break-starting", (e) => cb(e.payload));

export const onBreakEnding = (cb: (e: DomainEvent) => void): Promise<UnlistenFn> =>
  listen<DomainEvent>("engine://break-ending", (e) => cb(e.payload));
