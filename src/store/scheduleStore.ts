/** Cached schedule list + active schedule. Mutations go through commands. */
import { create } from "zustand";

import * as api from "../ipc/commands";
import type { Schedule } from "../ipc/generated";

interface ScheduleState {
  schedules: Schedule[];
  active: Schedule | null;
  loading: boolean;
  /** True once the first refresh has completed — lets the UI distinguish
   *  "still loading" from a genuine "no schedules yet" (first run). */
  loaded: boolean;
  error: string | null;
  refresh: () => Promise<void>;
}

export const useScheduleStore = create<ScheduleState>((set) => ({
  schedules: [],
  active: null,
  loading: false,
  loaded: false,
  error: null,
  refresh: async () => {
    set({ loading: true, error: null });
    try {
      const [schedules, active] = await Promise.all([
        api.scheduleList(),
        api.scheduleActive(),
      ]);
      set({ schedules, active, loading: false, loaded: true });
    } catch (e) {
      set({ error: String(e), loading: false, loaded: true });
    }
  },
}));
