import { describe, expect, it } from "vitest";

import type { EventEnvelope, TranscriptSegment } from "@/ipc/types";

import { applyEvent, initialSessionState, MAX_SEGMENTS, type SessionState } from "./session";

const seg = (id: string, text: string): TranscriptSegment => ({
  segment_id: id,
  source: "remote_audio",
  start_ms: 0,
  end_ms: 100,
  text,
});

const env = (sequence: number, e: Omit<EventEnvelope, "schema_version" | "session_id" | "sequence">, session_id = "s1") =>
  ({ schema_version: 1, session_id, sequence, ...e }) as EventEnvelope;

const started = (): SessionState =>
  applyEvent(initialSessionState, env(1, { type: "session_status", payload: { status: "running", demo: true } }));

describe("applyEvent", () => {
  it("starts a session on session_status", () => {
    const s = started();
    expect(s).toMatchObject({ sessionId: "s1", status: "running", demo: true, lastSequence: 1 });
  });

  it("replaces partials and keeps the final", () => {
    let s = started();
    s = applyEvent(s, env(2, { type: "transcript_partial", payload: seg("a", "Hola") }));
    s = applyEvent(s, env(3, { type: "transcript_partial", payload: seg("a", "Hola qué") }));
    expect(s.segments).toHaveLength(1);
    expect(s.segments[0]).toMatchObject({ text: "Hola qué", isFinal: false });
    s = applyEvent(s, env(4, { type: "transcript_final", payload: seg("a", "Hola, ¿qué tal?") }));
    s = applyEvent(s, env(5, { type: "transcript_partial", payload: seg("a", "tardío") }));
    expect(s.segments[0]).toMatchObject({ text: "Hola, ¿qué tal?", isFinal: true });
  });

  it("ignores duplicate or out-of-order sequences", () => {
    let s = started();
    s = applyEvent(s, env(3, { type: "transcript_final", payload: seg("a", "uno") }));
    const before = s;
    s = applyEvent(s, env(2, { type: "transcript_final", payload: seg("b", "viejo") }));
    s = applyEvent(s, env(3, { type: "transcript_final", payload: seg("c", "duplicado") }));
    expect(s).toBe(before);
  });

  it("ignores unknown schema versions", () => {
    const s = started();
    const e = { ...env(2, { type: "transcript_final", payload: seg("a", "x") }), schema_version: 2 };
    expect(applyEvent(s, e)).toBe(s);
  });

  it("ignores stale events from other sessions and resets on a new one", () => {
    let s = started();
    s = applyEvent(s, env(2, { type: "transcript_final", payload: seg("a", "uno") }));
    expect(applyEvent(s, env(9, { type: "transcript_final", payload: seg("z", "otra") }, "s0"))).toBe(s);
    s = applyEvent(s, env(1, { type: "session_status", payload: { status: "starting", demo: true } }, "s2"));
    expect(s).toMatchObject({ sessionId: "s2", status: "starting", segments: [] });
  });

  it("records errors", () => {
    const s = applyEvent(started(), env(2, { type: "session_error", payload: { code: "x", message: "falló" } }));
    expect(s.lastError).toBe("falló");
  });

  it("caps the number of segments in memory", () => {
    let s = started();
    for (let i = 0; i < MAX_SEGMENTS + 10; i++) {
      s = applyEvent(s, env(i + 2, { type: "transcript_final", payload: seg(`id${i}`, `t${i}`) }));
    }
    expect(s.segments).toHaveLength(MAX_SEGMENTS);
    expect(s.segments[0].id).toBe("id10");
  });
});

describe("audio levels", () => {
  it("keeps the latest level per source", () => {
    const level = (source: "local_mic" | "remote_audio", rms: number) => ({
      source,
      rms_dbfs: rms,
      peak_dbfs: rms + 10,
      silent: false,
      queue_fill: 0.01,
      dropped_samples: 0,
    });
    let s = started();
    s = applyEvent(s, env(2, { type: "audio_level", payload: level("local_mic", -30) }));
    s = applyEvent(s, env(3, { type: "audio_level", payload: level("remote_audio", -20) }));
    s = applyEvent(s, env(4, { type: "audio_level", payload: level("local_mic", -40) }));
    expect(s.levels.local_mic?.rms_dbfs).toBe(-40);
    expect(s.levels.remote_audio?.rms_dbfs).toBe(-20);
  });
});

describe("errors after recovery", () => {
  it("clears the previous error when the session is running again", () => {
    let s = started();
    s = applyEvent(s, env(2, { type: "session_error", payload: { code: "device_lost", message: "Se perdió el micrófono" } }));
    s = applyEvent(s, env(3, { type: "session_status", payload: { status: "reconnecting", demo: false } }));
    expect(s.lastError).toBe("Se perdió el micrófono");
    s = applyEvent(s, env(4, { type: "session_status", payload: { status: "running", demo: false } }));
    expect(s.lastError).toBeNull();
  });
});

describe("transcription status", () => {
  it("keeps the latest state per source", () => {
    let s = started();
    s = applyEvent(s, env(2, { type: "transcription_status", payload: { source: "remote_audio", state: "connecting", message: null } }));
    s = applyEvent(s, env(3, { type: "transcription_status", payload: { source: "remote_audio", state: "unavailable", message: "Sin red" } }));
    s = applyEvent(s, env(4, { type: "transcription_status", payload: { source: "local_mic", state: "connected", message: null } }));
    expect(s.transcription.remote_audio?.state).toBe("unavailable");
    expect(s.transcription.remote_audio?.message).toBe("Sin red");
    expect(s.transcription.local_mic?.state).toBe("connected");
  });

  it("adopts a session in progress from transcripts when idle", () => {
    const s = applyEvent(initialSessionState, {
      schema_version: 1,
      session_id: "s9",
      sequence: 40,
      type: "transcript_final",
      payload: { segment_id: "x", source: "remote_audio", start_ms: 0, end_ms: 1, text: "hola" },
    });
    expect(s.sessionId).toBe("s9");
    expect(s.segments).toHaveLength(1);
    const levelOnly = applyEvent(initialSessionState, {
      schema_version: 1,
      session_id: "s9",
      sequence: 41,
      type: "session_error",
      payload: { code: "x", message: "y" },
    });
    expect(levelOnly.sessionId).toBeNull();
  });
});
