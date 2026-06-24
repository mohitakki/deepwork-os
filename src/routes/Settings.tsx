import { useEffect, useState } from "react";

import { Button, Card, Toggle } from "../components/primitives";
import * as api from "../ipc/commands";
import type { Settings as SettingsModel } from "../ipc/generated";
import { playBreakRing } from "../lib/breakRing";

function ListEditor({
  title,
  items,
  onChange,
  placeholder,
}: {
  title: string;
  items: string[];
  onChange: (v: string[]) => void;
  placeholder: string;
}) {
  const [draft, setDraft] = useState("");
  return (
    <div>
      <h4 className="mb-2 text-sm font-medium text-text">{title}</h4>
      <div className="flex flex-wrap gap-2">
        {items.map((it) => (
          <span
            key={it}
            className="inline-flex items-center gap-2 rounded-full bg-elevated px-3 py-1 text-sm text-muted"
          >
            {it}
            <button
              onClick={() => onChange(items.filter((x) => x !== it))}
              className="text-faint hover:text-danger"
            >
              ×
            </button>
          </span>
        ))}
      </div>
      <div className="mt-3 flex gap-2">
        <input
          value={draft}
          placeholder={placeholder}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && draft.trim()) {
              onChange([...items, draft.trim()]);
              setDraft("");
            }
          }}
          className="flex-1 rounded-[var(--radius-control)] border border-border bg-surface px-3 py-1.5 text-sm"
        />
        <Button
          variant="ghost"
          onClick={() => {
            if (draft.trim()) {
              onChange([...items, draft.trim()]);
              setDraft("");
            }
          }}
        >
          Add
        </Button>
      </div>
    </div>
  );
}

export function Settings() {
  const [settings, setSettings] = useState<SettingsModel | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    api.settingsGet().then(setSettings).catch(() => {});
  }, []);

  if (!settings) return <p className="text-sm text-muted">Loading…</p>;

  const patch = (p: Partial<SettingsModel>) => setSettings({ ...settings, ...p });

  const save = async () => {
    const next = await api.settingsSet({
      blocklist: settings.blocklist,
      app_blocklist: settings.app_blocklist,
      notifications_enabled: settings.notifications_enabled,
      enforcement_on: settings.enforcement_on,
      autostart_on: settings.autostart_on,
    });
    setSettings(next);
    setSaved(true);
    setTimeout(() => setSaved(false), 1500);
  };

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-5">
      <Card className="flex flex-col gap-5">
        <ListEditor
          title="Blocked websites (during deep work)"
          items={settings.blocklist}
          onChange={(blocklist) => patch({ blocklist })}
          placeholder="youtube.com"
        />
        <ListEditor
          title="Blocked applications"
          items={settings.app_blocklist}
          onChange={(app_blocklist) => patch({ app_blocklist })}
          placeholder="Discord"
        />
      </Card>

      <Card className="flex flex-col gap-4">
        <div className="flex items-center justify-between">
          <div>
            <h4 className="text-sm font-medium">Enforcement</h4>
            <p className="text-xs text-muted">
              Mock providers are active in this build — no OS changes are made yet.
            </p>
          </div>
          <Toggle
            checked={settings.enforcement_on}
            onChange={(enforcement_on) => patch({ enforcement_on })}
          />
        </div>
        <div className="flex items-center justify-between">
          <div>
            <h4 className="text-sm font-medium">Notifications</h4>
            <p className="text-xs text-muted">Deep work, breaks, and schedule completion.</p>
          </div>
          <Toggle
            checked={settings.notifications_enabled}
            onChange={(notifications_enabled) => patch({ notifications_enabled })}
          />
        </div>
        <div className="flex items-center justify-between">
          <div>
            <h4 className="text-sm font-medium">Launch on startup</h4>
            <p className="text-xs text-muted">
              Start DeepWork OS automatically when you sign in to your computer.
            </p>
          </div>
          <Toggle
            checked={settings.autostart_on}
            onChange={(autostart_on) => patch({ autostart_on })}
          />
        </div>
      </Card>

      <Card className="flex items-center justify-between gap-4">
        <div>
          <h4 className="text-sm font-medium">Test break</h4>
          <p className="text-xs text-muted">
            Preview the full-screen break overlay and ring for one minute. Doesn't touch your
            schedule, score, or enforcement.
          </p>
        </div>
        <Button
          variant="ghost"
          onClick={() => {
            // This click is a user gesture, so the ring is allowed to play.
            playBreakRing(10_000);
            api.breakTest().catch((e) => {
              // Most likely a stale backend (command missing) — surface it
              // instead of failing silently.
              console.error("break_test failed", e);
              window.alert(
                "Couldn't open the test break. If you're in dev, fully restart `pnpm tauri dev` so the backend rebuilds.",
              );
            });
          }}
        >
          Start 1-min test
        </Button>
      </Card>

      <Card>
        <h4 className="mb-1 text-sm font-medium">AI assistant</h4>
        <p className="text-xs text-muted">Local Ollama — coming soon. Off by default, local-only.</p>
      </Card>

      <div className="flex items-center gap-3">
        <Button onClick={save}>Save settings</Button>
        {saved && <span className="text-sm text-success">Saved</span>}
      </div>
    </div>
  );
}
