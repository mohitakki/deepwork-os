/** Pure display helpers. No business logic — formatting only. */

/** Coerce a possibly-bigint (i64 over IPC) into a JS number. */
export const num = (v: number | bigint): number => (typeof v === "bigint" ? Number(v) : v);

/** Seconds → `M:SS` or `H:MM:SS` for countdowns. */
export function formatCountdown(secondsIn: number | bigint): string {
  let s = Math.max(0, Math.floor(num(secondsIn)));
  const h = Math.floor(s / 3600);
  s -= h * 3600;
  const m = Math.floor(s / 60);
  const sec = s - m * 60;
  const pad = (n: number) => n.toString().padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(sec)}` : `${m}:${pad(sec)}`;
}

/** Minute-of-day → `HH:MM` (24h). */
export function minuteToHHMM(minute: number): string {
  const h = Math.floor(minute / 60);
  const m = minute % 60;
  return `${h.toString().padStart(2, "0")}:${m.toString().padStart(2, "0")}`;
}

/** Seconds → `Xh Ym` compact. */
export function formatHoursMinutes(secondsIn: number | bigint): string {
  const total = Math.floor(num(secondsIn) / 60);
  const h = Math.floor(total / 60);
  const m = total % 60;
  if (h === 0) return `${m}m`;
  return `${h}h ${m}m`;
}

/** A short human label for a block kind. */
export function kindLabel(kind: string): string {
  switch (kind) {
    case "deep_work":
      return "Deep Work";
    case "break":
      return "Break";
    case "work":
      return "Work";
    case "routine":
      return "Routine";
    case "sleep":
      return "Sleep";
    default:
      return "Custom";
  }
}

/**
 * Block kinds that represent work *at the computer* — the only slots the focus
 * views surface. Life routines (sleep, wake-up, gym, breakfast, meals, family,
 * reading…) are modelled as `sleep`/`routine` and hidden from these views since
 * the app can't (and shouldn't) enforce anything away from the screen.
 */
export const SCREEN_KINDS = new Set(["deep_work", "work", "break", "custom"]);

/** True if a block is screen/computer work the focus views should show. */
export const isScreenBlock = (kind: string): boolean => SCREEN_KINDS.has(kind);

/**
 * A slot the focus views should surface: either screen work by kind, OR any
 * block the user explicitly toggled `enforce` on — an enforced routine (e.g.
 * "Dinner", "Reading + Planning") blocks the screen, so it belongs here too.
 */
export const isFocusSlot = (b: { kind: string; enforce: boolean }): boolean =>
  isScreenBlock(b.kind) || b.enforce;

/** Accent color per block kind (CSS var references). */
export function kindColor(kind: string): string {
  switch (kind) {
    case "deep_work":
      return "var(--color-accent)";
    case "break":
      return "var(--color-teal)";
    case "sleep":
      return "var(--color-faint)";
    default:
      return "var(--color-border-strong)";
  }
}

/** Today's date as `YYYY-MM-DD` (local). */
export function todayLocal(): string {
  const d = new Date();
  const p = (n: number) => n.toString().padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}
