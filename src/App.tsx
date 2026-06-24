import { AnimatePresence, motion } from "motion/react";
import { BarChart3, CalendarDays, LayoutDashboard, Settings as SettingsIcon } from "lucide-react";
import { useEffect } from "react";

import { duration, easing, livePulse, navIndicator } from "./design/motion";
import * as api from "./ipc/commands";
import { onBreakStarted, onTick } from "./ipc/events";
import { playBreakRing } from "./lib/breakRing";
import { cx } from "./lib/cx";
import { formatCountdown, kindLabel } from "./lib/format";
import { Analytics } from "./routes/Analytics";
import { Dashboard } from "./routes/Dashboard";
import { ScheduleEditor } from "./routes/ScheduleEditor";
import { Schedules } from "./routes/Schedules";
import { Settings } from "./routes/Settings";
import { useEngineStore } from "./store/engineStore";
import { useScheduleStore } from "./store/scheduleStore";
import { useUiStore, type Route } from "./store/uiStore";

const NAV: { route: Route; label: string; icon: typeof LayoutDashboard }[] = [
  { route: "dashboard", label: "Dashboard", icon: LayoutDashboard },
  { route: "schedules", label: "Schedules", icon: CalendarDays },
  { route: "analytics", label: "Analytics", icon: BarChart3 },
  { route: "settings", label: "Settings", icon: SettingsIcon },
];

/** The "observatory" mark — concentric apertures around a focal point. */
function LogoMark() {
  return (
    <div className="relative grid h-7 w-7 place-items-center rounded-[7px] [background-image:linear-gradient(140deg,var(--color-accent-bright),var(--color-accent))] shadow-[var(--shadow-accent)]">
      <span className="h-3.5 w-3.5 rounded-full border border-[#04130f]/75" />
      <span className="absolute h-1.5 w-1.5 rounded-full bg-[#04130f]" />
    </div>
  );
}

function StatusPill() {
  const snapshot = useEngineStore((s) => s.snapshot);
  const block = snapshot?.current_block;
  const live = Boolean(block);
  return (
    <div className="surface-card flex items-center gap-3 rounded-full border border-border bg-surface px-4 h-9">
      <motion.span
        className="h-2 w-2 rounded-full"
        style={{ backgroundColor: live ? "var(--color-accent-bright)" : "var(--color-faint)" }}
        variants={livePulse}
        animate={live ? "animate" : undefined}
      />
      <span className="text-sm text-text">{block ? kindLabel(block.kind) : "No active block"}</span>
      {snapshot && block && (
        <span className="text-sm text-muted tabular">{formatCountdown(snapshot.seconds_remaining)}</span>
      )}
    </div>
  );
}

export default function App() {
  const route = useUiStore((s) => s.route);
  const setRoute = useUiStore((s) => s.setRoute);
  const setSnapshot = useEngineStore((s) => s.setSnapshot);
  const setConnected = useEngineStore((s) => s.setConnected);
  const refresh = useScheduleStore((s) => s.refresh);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        setSnapshot(await api.engineGetState());
        setConnected(true);
      } catch {
        setConnected(false);
      }
      void refresh();
      unlisten = await onTick((s) => setSnapshot(s));
    })();
    return () => unlisten?.();
  }, [setSnapshot, setConnected, refresh]);

  // Ring the bell (~10s) whenever a real break starts. Lives in the main window
  // so the audio context can run; the engine drives it via `break-started`.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onBreakStarted(() => playBreakRing(10_000)).then((u) => (unlisten = u));
    return () => unlisten?.();
  }, []);

  return (
    <div className="relative flex h-screen w-screen overflow-hidden bg-canvas text-text">
      {/* Atmosphere: gradient-mesh glow → structural grid → film grain */}
      <div className="app-aurora" />
      <div className="app-grid" />
      <div className="app-grain" />

      {/* Left rail */}
      <nav className="relative z-10 flex w-60 shrink-0 flex-col gap-1 border-r border-border bg-surface/40 p-3 backdrop-blur-sm">
        <div className="mb-6 flex items-center gap-2.5 px-2 pt-2">
          <LogoMark />
          <div className="leading-tight">
            <div className="text-sm font-semibold tracking-tight">DeepWork OS</div>
            <div className="text-[11px] text-faint">Focus, enforced</div>
          </div>
        </div>
        {NAV.map((item) => {
          const Icon = item.icon;
          const active = route === item.route || (route === "editor" && item.route === "schedules");
          return (
            <button
              key={item.route}
              onClick={() => setRoute(item.route)}
              className={cx(
                "group relative flex items-center gap-3 rounded-[var(--radius-control)] px-3 py-2 text-sm transition-colors",
                active ? "text-text" : "text-muted hover:text-text",
              )}
            >
              {active && (
                <motion.span
                  layoutId="nav-active"
                  transition={navIndicator}
                  className="absolute inset-0 rounded-[var(--radius-control)] border border-[color:var(--color-accent)]/25 bg-accent-soft"
                />
              )}
              <span className="relative z-10 flex items-center gap-3">
                <Icon size={16} className={active ? "text-[color:var(--color-accent-bright)]" : ""} />
                {item.label}
              </span>
            </button>
          );
        })}
        <div className="mt-auto px-2 pb-1 text-[11px] text-faint/70">Local-first · v0.1</div>
      </nav>

      {/* Main */}
      <div className="relative z-10 flex min-w-0 flex-1 flex-col">
        <header className="flex h-14 shrink-0 items-center justify-between border-b border-border px-6">
          <h1 className="font-sans text-sm font-medium capitalize tracking-tight text-muted">{route}</h1>
          <StatusPill />
        </header>
        <main className="min-h-0 flex-1 overflow-y-auto p-6">
          <AnimatePresence mode="wait">
            <motion.div
              key={route}
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8 }}
              transition={{ duration: duration.standard, ease: easing.out }}
            >
              {route === "dashboard" && <Dashboard />}
              {route === "schedules" && <Schedules />}
              {route === "editor" && <ScheduleEditor />}
              {route === "analytics" && <Analytics />}
              {route === "settings" && <Settings />}
            </motion.div>
          </AnimatePresence>
        </main>
      </div>
    </div>
  );
}
