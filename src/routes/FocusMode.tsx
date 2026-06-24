import { motion } from "motion/react";
import { useEffect, useState } from "react";

import { Countdown } from "../components/Countdown";
import { ProgressRing } from "../components/ProgressRing";
import { focusEntrance } from "../design/motion";
import * as api from "../ipc/commands";
import { onTick } from "../ipc/events";
import type { EngineSnapshot } from "../ipc/generated";
import { num } from "../lib/format";

export function FocusMode() {
  const [snap, setSnap] = useState<EngineSnapshot | null>(null);

  useEffect(() => {
    api.engineGetState().then(setSnap).catch(() => {});
    let un: (() => void) | undefined;
    onTick(setSnap).then((u) => (un = u));
    return () => un?.();
  }, []);

  const block = snap?.current_block;
  const duration = block ? (block.end_minute - block.start_minute) * 60 : 0;
  const remaining = num(snap?.seconds_remaining ?? 0);
  const progress = duration > 0 ? (duration - remaining) / duration : 0;

  return (
    <div className="flex h-screen w-screen flex-col items-center justify-center bg-canvas text-text">
      <motion.div variants={focusEntrance} initial="hidden" animate="visible" className="flex flex-col items-center gap-10">
        <div className="text-center">
          <p className="text-sm uppercase tracking-[0.2em] text-faint">Deep Work</p>
          <h1 className="mt-2 text-4xl font-semibold">{block?.label ?? "Focus"}</h1>
          {block?.intent && <p className="mt-2 text-muted">{block.intent}</p>}
        </div>

        <ProgressRing progress={progress}>
          <Countdown seconds={remaining} size="text-7xl" />
          <span className="mt-2 text-xs uppercase tracking-wide text-faint">remaining</span>
        </ProgressRing>

        <p className="text-sm text-faint">Distractions are blocked while you focus.</p>
      </motion.div>
    </div>
  );
}
