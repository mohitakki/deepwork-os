/** Transient UI state only (route, open editor target). No business logic. */
import { create } from "zustand";

export type Route = "dashboard" | "schedules" | "editor" | "analytics" | "settings";

interface UiState {
  route: Route;
  editingScheduleId: string | null;
  setRoute: (r: Route) => void;
  openEditor: (id: string | null) => void;
}

export const useUiStore = create<UiState>((set) => ({
  route: "dashboard",
  editingScheduleId: null,
  setRoute: (route) => set({ route }),
  openEditor: (editingScheduleId) => set({ route: "editor", editingScheduleId }),
}));
