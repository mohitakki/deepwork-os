/** Thin mirror of engine-owned state, updated by `engine://*` events. */
import { create } from "zustand";

import type { EngineSnapshot } from "../ipc/generated";

interface EngineState {
  snapshot: EngineSnapshot | null;
  connected: boolean;
  setSnapshot: (s: EngineSnapshot) => void;
  setConnected: (c: boolean) => void;
}

export const useEngineStore = create<EngineState>((set) => ({
  snapshot: null,
  connected: false,
  setSnapshot: (snapshot) => set({ snapshot }),
  setConnected: (connected) => set({ connected }),
}));
