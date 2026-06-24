import type { ScheduleDraft } from "../ipc/generated";

/**
 * The owner's personal daily schedule (14 blocks). Times are minutes from local
 * midnight; the model is single-day, so "sleep at 01:00" is the early-morning
 * sleep block (01:00–09:00) with midnight–01:00 as an unscheduled wind-down gap.
 * Kept in sync with the Rust first-run seed (`src-tauri/src/ipc/seed.rs`).
 */
export function exampleScheduleDraft(): ScheduleDraft {
  const b = (
    label: string,
    kind: ScheduleDraft["blocks"][number]["kind"],
    start: number,
    end: number,
    enforce = false,
  ) => ({ label, kind, start_minute: start, end_minute: end, enforce });

  return {
    name: "My Day",
    description: "Personal daily schedule.",
    color: "#6e56cf",
    blocks: [
      b("Sleep", "sleep", 60, 540),
      b("Wake up", "routine", 540, 570),
      b("Gym", "routine", 570, 645),
      b("Breakfast", "routine", 645, 675),
      b("Deep Work #1", "deep_work", 675, 810, true),
      b("Maggie + Lunch", "routine", 810, 840),
      b("Deep Work #2", "deep_work", 840, 960, true),
      b("Walk / Break", "break", 960, 990),
      b("Deep Work #3", "deep_work", 990, 1110, true),
      b("Maggie / Family", "routine", 1110, 1155),
      b("Light Work", "work", 1155, 1230),
      b("Dinner", "routine", 1230, 1290),
      b("Learning / Side Projects / AI", "deep_work", 1290, 1380, true),
      b("Reading + Planning", "routine", 1380, 1440),
    ],
  };
}
