import { describe, expect, it } from "vitest";

import type { AssistantEnvelope, AssistantEvent } from "@/ipc/types";

import { applyAssistantEvent, initialAssistantState, markRetry, MAX_QUESTIONS, type AssistantState } from "./assistant";

let seq = 0;
function env(event: AssistantEvent, sequence = ++seq): AssistantEnvelope {
  return { schema_version: 1, session_id: "assistant", sequence, ...event } as AssistantEnvelope;
}
function run(events: AssistantEvent[], state: AssistantState = initialAssistantState): AssistantState {
  return events.reduce((s, e) => applyAssistantEvent(s, env(e)), state);
}
const detected = (id: number, text = `pregunta ${id}`): AssistantEvent => ({
  type: "question_detected",
  payload: { question_id: id, text, source: "remote_audio", origin: "auto", confidence: 0.9, category: "technical" },
});
const delta = (id: number, d: string): AssistantEvent => ({ type: "answer_delta", payload: { question_id: id, delta: d } });

describe("assistant store", () => {
  it("streams an answer and completes it with its basis", () => {
    const s = run([
      detected(1),
      delta(1, "Hola "),
      delta(1, "mundo."),
      { type: "answer_completed", payload: { question_id: 1, status: "completed", text: "Hola mundo.", basis: "general", message: null } },
    ]);
    expect(s.currentId).toBe(1);
    expect(s.items[0]).toMatchObject({ answer: "Hola mundo.", status: "completed", basis: "general" });
  });

  it("new questions become current and the history is capped", () => {
    const s = run(Array.from({ length: MAX_QUESTIONS + 5 }, (_, i) => detected(i + 1)));
    expect(s.items).toHaveLength(MAX_QUESTIONS);
    expect(s.currentId).toBe(MAX_QUESTIONS + 5);
    expect(s.items[0].id).toBe(MAX_QUESTIONS + 5);
  });

  it("keeps partial text on cancel and shows errors", () => {
    let s = run([detected(1), delta(1, "Parcial")]);
    s = run([{ type: "answer_completed", payload: { question_id: 1, status: "cancelled", text: "", basis: "unknown", message: null } }], s);
    expect(s.items[0]).toMatchObject({ status: "cancelled", answer: "Parcial" });
    s = run([{ type: "answer_completed", payload: { question_id: 1, status: "failed", text: "", basis: "unknown", message: "límite" } }], s);
    expect(s.items[0].message).toBe("límite");
  });

  it("a retry replaces the previous answer", () => {
    let s = run([
      detected(1),
      delta(1, "Vieja"),
      { type: "answer_completed", payload: { question_id: 1, status: "completed", text: "Vieja", basis: "general", message: null } },
    ]);
    s = markRetry(s, 1);
    expect(s.items[0].status).toBe("pending");
    s = run([delta(1, "Nueva")], s);
    expect(s.items[0]).toMatchObject({ answer: "Nueva", basis: null, status: "streaming" });
  });

  it("ignores old sequences and other schema versions", () => {
    const s = run([detected(1)]);
    expect(applyAssistantEvent(s, env(delta(1, "x"), s.lastSequence))).toBe(s);
    expect(applyAssistantEvent(s, { ...env(delta(1, "x")), schema_version: 99 })).toBe(s);
  });
});
