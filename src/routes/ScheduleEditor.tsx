import { Plus, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { Button, Card, Toggle } from "../components/primitives";
import * as api from "../ipc/commands";
import type { BlockKind, Schedule } from "../ipc/generated";
import { minuteToHHMM } from "../lib/format";
import { useScheduleStore } from "../store/scheduleStore";
import { useUiStore } from "../store/uiStore";

interface EditBlock {
  id?: string;
  label: string;
  kind: BlockKind;
  start_minute: number;
  end_minute: number;
  enforce: boolean;
}

const KINDS: BlockKind[] = ["deep_work", "break", "work", "routine", "sleep", "custom"];

function parseHHMM(v: string): number {
  const [h, m] = v.split(":").map((n) => parseInt(n, 10));
  return (h || 0) * 60 + (m || 0);
}

function validate(blocks: EditBlock[]): string | null {
  for (const b of blocks) {
    if (!b.label.trim()) return "Every block needs a label.";
    if (b.end_minute <= b.start_minute) return `"${b.label}" ends before it starts.`;
  }
  const sorted = [...blocks].sort((a, b) => a.start_minute - b.start_minute);
  for (let i = 1; i < sorted.length; i++) {
    if (sorted[i].start_minute < sorted[i - 1].end_minute) {
      return `"${sorted[i - 1].label}" overlaps "${sorted[i].label}".`;
    }
  }
  return null;
}

export function ScheduleEditor() {
  const editingId = useUiStore((s) => s.editingScheduleId);
  const setRoute = useUiStore((s) => s.setRoute);
  const refresh = useScheduleStore((s) => s.refresh);

  const [loaded, setLoaded] = useState<Schedule | null>(null);
  const [name, setName] = useState("New schedule");
  const [color, setColor] = useState("#6e56cf");
  const [blocks, setBlocks] = useState<EditBlock[]>([]);
  const [serverError, setServerError] = useState<string | null>(null);

  useEffect(() => {
    if (!editingId) return;
    api.scheduleGet(editingId).then((s) => {
      if (!s) return;
      setLoaded(s);
      setName(s.name);
      setColor(s.color ?? "#6e56cf");
      setBlocks(
        [...s.blocks]
          .sort((a, b) => a.start_minute - b.start_minute)
          .map((b) => ({
            id: b.id,
            label: b.label,
            kind: b.kind,
            start_minute: b.start_minute,
            end_minute: b.end_minute,
            enforce: b.enforce,
          })),
      );
    });
  }, [editingId]);

  const error = useMemo(() => validate(blocks), [blocks]);

  const update = (i: number, patch: Partial<EditBlock>) =>
    setBlocks((bs) => bs.map((b, idx) => (idx === i ? { ...b, ...patch } : b)));

  const addBlock = () => {
    const last = blocks[blocks.length - 1];
    const start = last ? last.end_minute : 540;
    setBlocks((bs) => [
      ...bs,
      { label: "New block", kind: "deep_work", start_minute: start, end_minute: Math.min(start + 60, 1440), enforce: true },
    ]);
  };

  const save = async () => {
    setServerError(null);
    try {
      if (loaded) {
        const schedule: Schedule = {
          ...loaded,
          name,
          color,
          blocks: blocks.map((b, i) => ({
            id: b.id ?? crypto.randomUUID(),
            schedule_id: loaded.id,
            label: b.label,
            kind: b.kind,
            start_minute: b.start_minute,
            end_minute: b.end_minute,
            enforce: b.enforce,
            intent: undefined,
            sort_order: i,
          })),
        };
        await api.scheduleUpdate(schedule);
      } else {
        await api.scheduleCreate({
          name,
          description: undefined,
          color,
          blocks: blocks.map((b) => ({
            id: undefined,
            label: b.label,
            kind: b.kind,
            start_minute: b.start_minute,
            end_minute: b.end_minute,
            enforce: b.enforce,
            intent: undefined,
          })),
        });
      }
      await refresh();
      setRoute("schedules");
    } catch (e) {
      setServerError(String(e));
    }
  };

  return (
    <div className="mx-auto max-w-3xl">
      <div className="mb-5 flex items-center justify-between">
        <div className="flex items-center gap-3">
          <input
            type="color"
            value={color}
            onChange={(e) => setColor(e.target.value)}
            className="h-8 w-8 cursor-pointer rounded border border-border bg-transparent"
          />
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            className="rounded-[var(--radius-control)] border border-border bg-surface px-3 py-1.5 text-lg font-medium"
          />
        </div>
        <div className="flex gap-2">
          <Button variant="ghost" onClick={() => setRoute("schedules")}>
            Cancel
          </Button>
          <Button onClick={save} disabled={!!error}>
            Save
          </Button>
        </div>
      </div>

      {(error || serverError) && (
        <div className="mb-4 rounded-[var(--radius-control)] border border-[color:var(--color-danger)]/40 bg-[color:var(--color-danger)]/10 px-4 py-2 text-sm text-danger">
          {error ?? serverError}
        </div>
      )}

      <Card className="flex flex-col gap-2">
        {blocks.map((b, i) => (
          <div
            key={i}
            className="grid grid-cols-[1fr_120px_88px_88px_auto_auto] items-center gap-2 rounded-[var(--radius-control)] bg-elevated px-3 py-2"
          >
            <input
              value={b.label}
              onChange={(e) => update(i, { label: e.target.value })}
              className="rounded bg-surface px-2 py-1 text-sm"
            />
            <select
              value={b.kind}
              onChange={(e) => update(i, { kind: e.target.value as BlockKind })}
              className="rounded bg-surface px-2 py-1 text-sm capitalize"
            >
              {KINDS.map((k) => (
                <option key={k} value={k}>
                  {k.replace("_", " ")}
                </option>
              ))}
            </select>
            <input
              type="time"
              value={minuteToHHMM(b.start_minute)}
              onChange={(e) => update(i, { start_minute: parseHHMM(e.target.value) })}
              className="rounded bg-surface px-2 py-1 text-sm tabular"
            />
            <input
              type="time"
              value={minuteToHHMM(Math.min(b.end_minute, 1439))}
              onChange={(e) => update(i, { end_minute: parseHHMM(e.target.value) })}
              className="rounded bg-surface px-2 py-1 text-sm tabular"
            />
            <Toggle checked={b.enforce} onChange={(v) => update(i, { enforce: v })} />
            <button
              onClick={() => setBlocks((bs) => bs.filter((_, idx) => idx !== i))}
              className="text-faint hover:text-danger"
              aria-label="Delete block"
            >
              <Trash2 size={16} />
            </button>
          </div>
        ))}
        <Button variant="ghost" className="mt-2 self-start" onClick={addBlock}>
          <Plus size={16} /> Add block
        </Button>
      </Card>
    </div>
  );
}
