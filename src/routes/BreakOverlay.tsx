import { motion } from "motion/react";
import { Droplets, Footprints, Lock } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";

import { Countdown } from "../components/Countdown";
import { Button } from "../components/primitives";
import { breathing } from "../design/motion";
import * as api from "../ipc/commands";
import { onTick } from "../ipc/events";
import type { EngineSnapshot } from "../ipc/generated";
import { formatCountdown, kindLabel, num } from "../lib/format";

/** Test mode (`#/break-test`): a self-contained 1-minute preview. */
const IS_TEST = typeof window !== "undefined" && window.location.hash.includes("test");
const TEST_SECONDS = 60;

export function BreakOverlay() {
  const [snap, setSnap] = useState<EngineSnapshot | null>(null);
  const [testLeft, setTestLeft] = useState(TEST_SECONDS);

  // Countdown source: a local timer in test mode, the live engine otherwise.
  useEffect(() => {
    if (IS_TEST) {
      const id = window.setInterval(() => setTestLeft((v) => (v > 0 ? v - 1 : 0)), 1000);
      return () => window.clearInterval(id);
    }
    api.engineGetState().then(setSnap).catch(() => {});
    let un: (() => void) | undefined;
    onTick(setSnap).then((u) => (un = u));
    return () => un?.();
  }, []);

  const block = snap?.current_block;
  // The same overlay window is reused for enforced away-blocks (routine/sleep):
  // anything that isn't a break renders the "step away" lock variant.
  const isLock = !IS_TEST && !!block && block.kind !== "break";
  const remaining = IS_TEST ? testLeft : num(snap?.seconds_remaining ?? 0);

  if (isLock && block) {
    return <ScreenLockView label={block.label} kind={block.kind} remaining={remaining} />;
  }

  // MVP: completion enabled only once the full break has elapsed (default policy).
  const canComplete = remaining <= 0;
  const complete = () => (IS_TEST ? api.breakTestStop() : api.breakComplete());
  const skip = () => (IS_TEST ? api.breakTestStop() : api.breakSkip());

  return (
    <Shell tint="var(--color-teal)">
      <p className="text-sm uppercase tracking-[0.2em] text-faint">
        {IS_TEST ? "Break · preview" : "Break time"}
      </p>
      <Countdown seconds={remaining} size="text-8xl" />

      <div className="flex gap-8 text-muted">
        <div className="flex items-center gap-2">
          <Droplets size={18} className="text-teal" /> Drink some water
        </div>
        <div className="flex items-center gap-2">
          <Footprints size={18} className="text-teal" /> Stand &amp; stretch
        </div>
      </div>

      <div className="mt-4 flex flex-col items-center gap-2">
        <Button onClick={complete} disabled={!canComplete}>
          {canComplete ? "I'm done" : `Available in ${formatCountdown(remaining)}`}
        </Button>
        <button onClick={skip} className="text-xs text-faint hover:text-danger">
          {IS_TEST ? "End test" : "Skip break (records a violation)"}
        </button>
      </div>
    </Shell>
  );
}

/** Full-screen lock shown during an enforced away-block (e.g. an enforced routine). */
function ScreenLockView({
  label,
  kind,
  remaining,
}: {
  label: string;
  kind: string;
  remaining: number;
}) {
  return (
    <Shell tint="var(--color-ember)">
      <div className="flex items-center gap-2 text-sm uppercase tracking-[0.2em] text-faint">
        <Lock size={15} className="text-ember" /> Away from the screen · {kindLabel(kind)}
      </div>
      <h2 className="font-display text-4xl text-text">{label}</h2>
      <Countdown seconds={remaining} size="text-8xl" />
      <p className="max-w-sm text-center text-sm text-muted">
        This time is blocked so you can step away. The screen unlocks automatically when it ends.
      </p>
      <button
        onClick={() => api.screenLockOverride()}
        className="mt-2 text-xs text-faint hover:text-danger"
      >
        Override (records a violation)
      </button>
    </Shell>
  );
}

/** Shared full-screen overlay chrome: dim backdrop + a soft breathing glow. */
function Shell({ tint, children }: { tint: string; children: ReactNode }) {
  return (
    <div
      className="flex h-screen w-screen flex-col items-center justify-center text-text"
      style={{
        background: "var(--color-overlay, rgba(8,8,10,0.96))",
        backdropFilter: "blur(20px)",
      }}
    >
      <motion.div
        variants={breathing}
        animate="animate"
        className="absolute h-[420px] w-[420px] rounded-full"
        style={{ background: `radial-gradient(closest-side, ${tint}22, transparent)` }}
      />
      <div className="relative flex flex-col items-center gap-8">{children}</div>
    </div>
  );
}
