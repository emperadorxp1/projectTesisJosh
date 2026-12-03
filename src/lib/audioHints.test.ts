import { describe, expect, it } from "vitest";

import type { AudioLevel, EventEnvelope } from "@/ipc/types";
import { applyEvent, initialSessionState, type SessionState } from "@/stores/session";

import { LEVELS_PER_SECOND, NEVER_HEARD_S, remoteAudioHint } from "./audioHints";

let seq = 0;
function level(state: SessionState, silent: boolean): SessionState {
  const payload: AudioLevel = {
    source: "remote_audio",
    rms_dbfs: silent ? -90 : -20,
    peak_dbfs: silent ? -90 : -10,
    silent,
    queue_fill: 0,
    dropped_samples: 0,
  };
  return applyEvent(state, { schema_version: 1, session_id: "s", sequence: ++seq, type: "audio_level", payload } as EventEnvelope);
}

function running(): SessionState {
  seq = 0;
  return applyEvent(initialSessionState, {
    schema_version: 1,
    session_id: "s",
    sequence: ++seq,
    type: "session_status",
    payload: { status: "running", demo: false },
  } as EventEnvelope);
}

const silentFor = (s: SessionState, seconds: number) => {
  for (let i = 0; i < seconds * LEVELS_PER_SECOND; i++) s = level(s, true);
  return s;
};

describe("remoteAudioHint", () => {
  it("warns when the meeting has been silent since the start", () => {
    let s = running();
    expect(remoteAudioHint(s)).toBeNull();
    s = silentFor(s, NEVER_HEARD_S - 1);
    expect(remoteAudioHint(s)).toBeNull();
    s = silentFor(s, 1);
    expect(remoteAudioHint(s)).toMatch(/no llega sonido de la reunión/);
    // En cuanto suena algo, el aviso desaparece y no vuelve por silencios posteriores.
    s = level(s, false);
    expect(remoteAudioHint(s)).toBeNull();
    s = silentFor(s, 120);
    expect(remoteAudioHint(s)).toBeNull();
  });

  it("stays quiet in demo, when stopped or without remote source", () => {
    const s = silentFor(running(), NEVER_HEARD_S + 1);
    expect(remoteAudioHint({ ...s, demo: true })).toBeNull();
    expect(remoteAudioHint({ ...s, status: "stopped" })).toBeNull();
    expect(remoteAudioHint({ ...s, levels: {} })).toBeNull();
  });
});
