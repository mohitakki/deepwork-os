import { Copy, Pencil, Plus, Star, Trash2 } from "lucide-react";

import { Badge, Button, Card, EmptyState } from "../components/primitives";
import * as api from "../ipc/commands";
import { exampleScheduleDraft } from "../lib/exampleSchedule";
import { useScheduleStore } from "../store/scheduleStore";
import { useUiStore } from "../store/uiStore";

export function Schedules() {
  const { schedules, refresh } = useScheduleStore();
  const openEditor = useUiStore((s) => s.openEditor);

  const createExample = async () => {
    const created = await api.scheduleCreate(exampleScheduleDraft());
    await api.scheduleSetActive(created.id);
    await refresh();
  };

  const act = async (fn: () => Promise<unknown>) => {
    await fn();
    await refresh();
  };

  if (schedules.length === 0) {
    return (
      <div className="mx-auto max-w-4xl">
        <EmptyState
          title="No schedules yet"
          description="Load your personal day (14 blocks, wake to wind-down), or start from a blank plan."
          action={
            <div className="flex gap-2">
              <Button onClick={createExample}>Create my schedule</Button>
              <Button variant="ghost" onClick={() => openEditor(null)}>
                Start blank
              </Button>
            </div>
          }
        />
      </div>
    );
  }

  return (
    <div className="mx-auto max-w-5xl">
      <div className="mb-5 flex items-center justify-between">
        <h2 className="text-lg font-medium">Schedules</h2>
        <Button onClick={() => openEditor(null)}>
          <Plus size={16} /> New schedule
        </Button>
      </div>

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {schedules.map((s) => (
          <Card key={s.id} className="flex flex-col gap-4">
            <div className="flex items-start justify-between">
              <div className="flex items-center gap-2">
                <span
                  className="h-3 w-3 rounded-full"
                  style={{ backgroundColor: s.color ?? "var(--color-accent)" }}
                />
                <h3 className="font-medium">{s.name}</h3>
              </div>
              {s.is_active && <Badge color="var(--color-success)">Active</Badge>}
            </div>
            <p className="text-sm text-muted">{s.blocks.length} blocks</p>
            <div className="mt-auto flex flex-wrap gap-2">
              <Button variant="ghost" onClick={() => openEditor(s.id)}>
                <Pencil size={14} /> Edit
              </Button>
              {!s.is_active && (
                <Button variant="ghost" onClick={() => act(() => api.scheduleSetActive(s.id))}>
                  <Star size={14} /> Activate
                </Button>
              )}
              <Button variant="ghost" onClick={() => act(() => api.scheduleDuplicate(s.id))}>
                <Copy size={14} /> Duplicate
              </Button>
              <Button variant="danger" onClick={() => act(() => api.scheduleDelete(s.id))}>
                <Trash2 size={14} /> Delete
              </Button>
            </div>
          </Card>
        ))}
      </div>
    </div>
  );
}
