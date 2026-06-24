/**
 * Typed wrappers around Tauri `invoke`. The frontend calls these — never
 * `invoke` directly — so the command surface is discoverable and typed against
 * the generated Rust types.
 */
import { invoke } from "@tauri-apps/api/core";

import type {
  AnalyticsOverview,
  EngineSnapshot,
  FocusScoreRow,
  Schedule,
  ScheduleDraft,
  Settings,
  SettingsPatch,
  ViolationRow,
  WeeklyTemplate,
} from "./generated";

// --- Schedules ---
export const scheduleList = () => invoke<Schedule[]>("schedule_list");
export const scheduleGet = (id: string) => invoke<Schedule | null>("schedule_get", { id });
export const scheduleActive = () => invoke<Schedule | null>("schedule_active");
export const scheduleCreate = (draft: ScheduleDraft) =>
  invoke<Schedule>("schedule_create", { draft });
export const scheduleUpdate = (schedule: Schedule) =>
  invoke<void>("schedule_update", { schedule });
export const scheduleDelete = (id: string) => invoke<void>("schedule_delete", { id });
export const scheduleDuplicate = (id: string) => invoke<Schedule>("schedule_duplicate", { id });
export const scheduleSetActive = (id: string) => invoke<void>("schedule_set_active", { id });
export const blockDelete = (blockId: string) => invoke<void>("block_delete", { blockId });
export const weeklyTemplateGet = () =>
  invoke<WeeklyTemplate | null>("weekly_template_get");
export const weeklyTemplateSet = (template: WeeklyTemplate) =>
  invoke<void>("weekly_template_set", { template });

// --- Engine ---
export const engineGetState = () => invoke<EngineSnapshot>("engine_get_state");
export const engineOverride = (action: "skip" | "complete") =>
  invoke<void>("engine_override", { action });
export const enginePause = () => invoke<void>("engine_pause");
export const engineResume = () => invoke<void>("engine_resume");

// --- Break / Focus windows ---
export const breakComplete = () => invoke<void>("break_complete");
export const breakSkip = () => invoke<void>("break_skip");
export const breakTest = () => invoke<void>("break_test");
export const breakTestStop = () => invoke<void>("break_test_stop");
export const screenLockOverride = () => invoke<void>("screen_lock_override");
export const focusWindowOpen = () => invoke<void>("focus_window_open");
export const focusWindowClose = () => invoke<void>("focus_window_close");

// --- Score / Analytics ---
export const scoreToday = () => invoke<FocusScoreRow | null>("score_today");
export const scoreHistory = (from: string, to: string) =>
  invoke<FocusScoreRow[]>("score_history", { from, to });
export const analyticsOverview = () => invoke<AnalyticsOverview>("analytics_overview");
export const analyticsRange = (from: string, to: string) =>
  invoke<FocusScoreRow[]>("analytics_range", { from, to });

// --- Violations ---
export const violationsList = () => invoke<ViolationRow[]>("violations_list");

// --- Settings ---
export const settingsGet = () => invoke<Settings>("settings_get");
export const settingsSet = (patch: SettingsPatch) => invoke<Settings>("settings_set", { patch });
