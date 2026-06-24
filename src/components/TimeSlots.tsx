/**
 * Focus agenda (PRD §9.3, redesigned). A clean vertical rail that shows only
 * *screen* work — the current slot pinned on top and focused, the upcoming
 * slots beneath it. Past slots and off-screen life routines (sleep, gym, meals…)
 * are filtered out, so the list always answers "what now, what next".
 */
import { motion } from "motion/react";
import { ShieldCheck } from "lucide-react";

import { spring, staggerContainer, staggerItem } from "../design/motion";
import type { ScheduleBlock } from "../ipc/generated";
import {
  formatCountdown,
  formatHoursMinutes,
  isFocusSlot,
  kindColor,
  kindLabel,
  minuteToHHMM,
  num,
} from "../lib/format";
import { Countdown } from "./Countdown";

type Props = {
  blocks: ScheduleBlock[];
  nowMinute: number;
  /** Engine-active block id (authoritative around boundaries). */
  activeId?: string | null;
  /** Engine `seconds_remaining` — second-accurate for the active block. */
  remainingSec?: number | bigint;
  /** Engine `next_block` id — lets the first upcoming slot tick precisely. */
  nextId?: string | null;
  /** Engine `seconds_to_next_block` — second-accurate. */
  nextInSec?: number | bigint;
};

/** "in 2h 5m" for far slots, live "in 12:30" within the hour. */
function startsIn(seconds: number): string {
  return seconds >= 3600 ? formatHoursMinutes(seconds) : formatCountdown(seconds);
}

export function TimeSlots({ blocks, nowMinute, activeId, remainingSec, nextId, nextInSec }: Props) {
  const screen = blocks
    .filter((b) => isFocusSlot(b))
    .sort((a, b) => a.start_minute - b.start_minute);

  // Hide the past; keep anything still running or yet to come.
  const visible = screen.filter((b) => b.end_minute > nowMinute);
  const current = visible.find((b) => b.start_minute <= nowMinute && nowMinute < b.end_minute) ?? null;
  const upcoming = visible.filter((b) => b.start_minute > nowMinute);

  if (visible.length === 0) {
    return (
      <div className="rounded-[var(--radius-card)] border border-dashed border-border px-5 py-10 text-center">
        <p className="text-sm text-text">No focus blocks left today</p>
        <p className="mt-1 text-xs text-faint">Enjoy the rest of your day — the schedule resumes tomorrow.</p>
      </div>
    );
  }

  const list = current ? [current, ...upcoming] : upcoming;

  return (
    <motion.ol variants={staggerContainer} initial="hidden" animate="visible" className="flex flex-col">
      {list.map((b, i) => {
        const color = kindColor(b.kind);
        const isCurrent = b.id === current?.id;
        const isLast = i === list.length - 1;
        const durationSec = (b.end_minute - b.start_minute) * 60;

        // Second-accurate where the engine gives us truth, minute-accurate otherwise.
        const remaining =
          isCurrent && b.id === activeId ? num(remainingSec ?? 0) : (b.end_minute - nowMinute) * 60;
        const elapsedPct =
          durationSec > 0 ? Math.min(100, Math.max(0, (1 - remaining / durationSec) * 100)) : 0;

        const firstUpcoming = !current && i === 0;
        const isNext = (i === 1 && current) || firstUpcoming;
        const untilSec =
          isNext && b.id === nextId ? num(nextInSec ?? 0) : (b.start_minute - nowMinute) * 60;

        return (
          <motion.li variants={staggerItem} key={b.id} className="relative flex gap-4">
            {/* time column */}
            <div className="w-12 shrink-0 pt-2.5 text-right">
              <span className="tabular text-xs text-faint">{minuteToHHMM(b.start_minute % 1440)}</span>
            </div>

            {/* rail */}
            <div className="relative flex w-3 shrink-0 justify-center">
              <span
                className="z-10 mt-3 h-2.5 w-2.5 rounded-full ring-4 ring-[color:var(--color-surface)]"
                style={{
                  background: color,
                  boxShadow: isCurrent ? `0 0 0 3px color-mix(in srgb, ${color} 35%, transparent)` : undefined,
                }}
              />
              {!isLast && <span className="absolute top-5 bottom-[-6px] w-px bg-border" />}
            </div>

            {/* content */}
            <div className="min-w-0 flex-1 pb-3">
              {isCurrent ? (
                <div
                  className="surface-card rounded-[var(--radius-card)] border p-4"
                  style={{
                    borderColor: `color-mix(in srgb, ${color} 45%, transparent)`,
                    background: `color-mix(in srgb, ${color} 9%, transparent)`,
                  }}
                >
                  <div className="flex items-center justify-between gap-3">
                    <div className="flex items-center gap-2">
                      <span
                        className="rounded-md px-2 py-0.5 text-[10px] font-semibold uppercase tracking-[0.1em]"
                        style={{
                          color,
                          background: `color-mix(in srgb, ${color} 16%, transparent)`,
                          boxShadow: `inset 0 0 0 1px color-mix(in srgb, ${color} 32%, transparent)`,
                        }}
                      >
                        {kindLabel(b.kind)}
                      </span>
                      <span className="inline-flex items-center gap-1.5 text-[11px] font-medium" style={{ color }}>
                        <motion.span
                          className="h-1.5 w-1.5 rounded-full"
                          style={{ background: color }}
                          animate={{ opacity: [0.5, 1, 0.5] }}
                          transition={{ duration: 2.4, repeat: Infinity, ease: "easeInOut" }}
                        />
                        In progress
                      </span>
                      {b.enforce && (
                        <span className="inline-flex items-center gap-1 text-[11px] text-faint">
                          <ShieldCheck size={12} /> Screen blocked
                        </span>
                      )}
                    </div>
                    <Countdown seconds={remaining} size="text-xl" />
                  </div>

                  <h4 className="mt-2 truncate font-sans text-[15px] font-semibold text-text">{b.label}</h4>
                  {b.intent && <p className="mt-0.5 truncate text-xs text-muted">{b.intent}</p>}

                  <div className="mt-3 h-1.5 overflow-hidden rounded-full bg-[color:var(--color-border)]">
                    <motion.span
                      className="block h-full rounded-full"
                      style={{ background: color }}
                      initial={false}
                      animate={{ width: `${elapsedPct}%` }}
                      transition={spring}
                    />
                  </div>
                </div>
              ) : (
                <div className="surface-card flex items-center justify-between gap-3 rounded-[var(--radius-card)] border border-border bg-surface px-4 py-3 transition-colors hover:border-border-strong">
                  <div className="min-w-0">
                    <div className="truncate text-sm font-medium text-text">{b.label}</div>
                    <div className="mt-0.5 flex items-center gap-1.5 text-xs">
                      <span style={{ color }}>{kindLabel(b.kind)}</span>
                      {b.enforce && (
                        <span className="inline-flex items-center gap-1 text-faint" title="Screen blocked during this slot">
                          <ShieldCheck size={12} /> blocked
                        </span>
                      )}
                    </div>
                  </div>
                  {isNext ? (
                    <span className="shrink-0 rounded-full bg-[color:var(--color-accent-soft)] px-2.5 py-1 text-xs font-medium text-accent">
                      in {startsIn(untilSec)}
                    </span>
                  ) : (
                    <span className="tabular shrink-0 text-xs text-faint">{formatHoursMinutes(durationSec)}</span>
                  )}
                </div>
              )}
            </div>
          </motion.li>
        );
      })}
    </motion.ol>
  );
}
