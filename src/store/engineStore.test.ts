import { describe, expect, it } from "vitest";

import type { EngineSnapshot } from "../ipc/generated";
import { useEngineStore } from "./engineStore";

const snap: EngineSnapshot = {
  running: true,
  seconds_remaining: 120n,
  seconds_to_next_block: 0n,
  today_score: 88,
  minute_of_day: 600,
};

describe("engineStore", () => {
  it("mirrors engine snapshots from events", () => {
    useEngineStore.getState().setSnapshot(snap);
    expect(useEngineStore.getState().snapshot?.today_score).toBe(88);
    expect(useEngineStore.getState().snapshot?.running).toBe(true);
  });

  it("tracks connection state", () => {
    useEngineStore.getState().setConnected(true);
    expect(useEngineStore.getState().connected).toBe(true);
  });
});
