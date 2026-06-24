import { useEffect, useState } from "react";

import { Countdown } from "../components/Countdown";
import { Badge, Button, Card, EmptyState, StatPill } from "../components/primitives";
import { ScoreGauge } from "../components/ScoreGauge";
import { TimeSlots } from "../components/TimeSlots";
import * as api from "../ipc/commands";
import { onScoreUpdated } from "../ipc/events";
import type { AnalyticsOverview } from "../ipc/generated";
import { isFocusSlot, kindLabel, num } from "../lib/format";
import { useEngineStore } from "../store/engineStore";
import { useScheduleStore } from "../store/scheduleStore";
import { useUiStore } from "../store/uiStore";

export function Dashboard() {
  const snapshot = useEngineStore((s) => s.snapshot);
  const active = useScheduleStore((s) => s.active);
  const hasSchedules = useScheduleStore((s) => s.schedules.length > 0);
  const scheduleLoaded = useScheduleStore((s) => s.loaded);
  const openEditor = useUiStore((s) => s.openEditor);
  const setRoute = useUiStore((s) => s.setRoute);
  const [overview, setOverview] = useState<AnalyticsOverview | null>(null);

  useEffect(() => {
    const load = () => api.analyticsOverview().then(setOverview).catch(() => {});
    void load();
    let unlisten: (() => void) | undefined;
    onScoreUpdated(load).then((u) => (unlisten = u));
    return () => unlisten?.();
  }, []);

  const block = snapshot?.current_block;
  const next = snapshot?.next_block;
  const score = snapshot?.today_score ?? overview?.today_score ?? 100;
  const secsToNext = num(snapshot?.seconds_to_next_block ?? 0);
  // Surface a prominent live countdown once a break is within 5 minutes so the
  // user can reach a stopping point before it takes over the screen.
  const breakImminent = next?.kind === "break" && secsToNext > 0 && secsToNext <= 300;

  // The next *screen* block (skips life routines) for the "Next up" stat.
  const nowMinute = snapshot?.minute_of_day ?? 0;
  const nextScreen = (active?.blocks ?? [])
    .filter((b) => isFocusSlot(b) && b.start_minute > nowMinute)
    .sort((a, b) => a.start_minute - b.start_minute)[0];

  // First run: no schedule yet — guide the user to build one before anything
  // can be enforced. (Wait for the first load so this doesn't flash.)
  if (scheduleLoaded && !hasSchedules) {
    return (
      <div className="mx-auto max-w-3xl pt-10">
        <EmptyState
          title="Set up your day"
          description="DeepWork OS runs on a schedule — it decides what block is active and keeps you on it. Create your daily plan to get started."
          action={
            <div className="flex gap-2">
              <Button onClick={() => openEditor(null)}>Create schedule</Button>
              <Button variant="ghost" onClick={() => setRoute("schedules")}>
                Use a template
              </Button>
            </div>
          }
        />
      </div>
    );
  }

  return (
    <div className="mx-auto flex max-w-6xl flex-col gap-6">
      {breakImminent && next && (
        <Card className="flex items-center justify-between border-[color:var(--color-teal)]">
          <div>
            <p className="text-[11px] uppercase tracking-[0.16em] text-teal">Break starting soon</p>
            <h3 className="mt-1 text-lg text-text">{next.label} — wrap up what you're doing</h3>
          </div>
          <Countdown seconds={secsToNext} size="text-4xl" className="text-teal" />
        </Card>
      )}

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-[1fr_auto]">
        {/* Hero */}
        <Card className="flex flex-col justify-between gap-6">
          <div>
            <p className="text-[11px] uppercase tracking-[0.16em] text-faint">
              {block ? "Currently" : "Right now"}
            </p>
            <h2 className="mt-2 text-[2.6rem] leading-[1.05]">
              {block ? block.label : "Unscheduled time"}
            </h2>
            {block && (
              <div className="mt-3">
                <Badge color="var(--color-accent-bright)">{kindLabel(block.kind)}</Badge>
              </div>
            )}
          </div>
          <div className="flex items-end justify-between">
            <Countdown seconds={snapshot?.seconds_remaining ?? 0} />
            <div className="flex gap-2">
              {block?.kind === "deep_work" && (
                <Button onClick={() => api.focusWindowOpen()}>Enter focus</Button>
              )}
              {block && (
                <>
                  <Button variant="ghost" onClick={() => api.engineOverride("complete")}>
                    Complete
                  </Button>
                  <Button variant="danger" onClick={() => api.engineOverride("skip")}>
                    Skip
                  </Button>
                </>
              )}
            </div>
          </div>
        </Card>

        {/* Score */}
        <Card className="flex items-center justify-center">
          <ScoreGauge score={score} />
        </Card>
      </div>

      {/* Stats */}
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <StatPill
          label="Deep work today"
          accent="var(--color-accent)"
          value={overview ? `${overview.deep_work_hours_today.toFixed(1)}h` : "—"}
        />
        <StatPill label="Week avg" accent="var(--color-teal)" value={overview ? overview.week_avg_score : "—"} />
        <StatPill
          label="Streak"
          accent="var(--color-ember)"
          value={overview ? `${overview.current_streak_days}d` : "—"}
        />
        <StatPill label="Next up" accent="var(--color-faint)" value={nextScreen ? nextScreen.label : "—"} />
      </div>

      {/* Focus schedule — current + upcoming screen blocks only */}
      <Card>
        <div className="mb-5 flex items-center justify-between">
          <div>
            <h3 className="text-base font-medium">Focus schedule</h3>
            <p className="mt-0.5 text-xs text-faint">
              Now &amp; what's next{active ? ` · ${active.name}` : ""}
            </p>
          </div>
          <span className="rounded-full border border-border px-2.5 py-1 text-xs text-muted">
            Focus &amp; enforced
          </span>
        </div>
        <TimeSlots
          blocks={active?.blocks ?? []}
          nowMinute={nowMinute}
          activeId={block?.id}
          remainingSec={snapshot?.seconds_remaining}
          nextId={next?.id}
          nextInSec={snapshot?.seconds_to_next_block}
        />
      </Card>
    </div>
  );
}
