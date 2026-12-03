import { describe, expect, it } from "vitest";

import type { HybridEnvelope, HybridState } from "@/ipc/types";

import { applyHybridEvent, initialHybridState, isHybridActive } from "./hybrid";

const state = (phase: HybridState["phase"]): HybridState => ({
  phase,
  current: null,
  queue: [],
  dropped: 0,
  auto_pause: false,
  paused_by_question: false,
});

const env = (sequence: number, s: HybridState, schema_version = 1): HybridEnvelope => ({
  schema_version,
  session_id: "hybrid",
  sequence,
  type: "hybrid_state_changed",
  payload: s,
});

describe("hybrid store", () => {
  it("applies newer events and ignores stale or foreign-schema ones", () => {
    let s = applyHybridEvent(initialHybridState, env(2, state("presenting")));
    expect(s.state?.phase).toBe("presenting");
    s = applyHybridEvent(s, env(1, state("completed")));
    expect(s.state?.phase).toBe("presenting");
    s = applyHybridEvent(s, env(3, state("completed"), 2));
    expect(s.state?.phase).toBe("presenting");
    s = applyHybridEvent(s, env(3, state("answering")));
    expect(s.state?.phase).toBe("answering");
  });

  it("knows which phases are active", () => {
    expect(isHybridActive(null)).toBe(false);
    expect(isHybridActive(state("idle"))).toBe(false);
    expect(isHybridActive(state("completed"))).toBe(false);
    for (const p of ["presenting", "paused", "question_pending", "answering"] as const) {
      expect(isHybridActive(state(p))).toBe(true);
    }
  });
});
