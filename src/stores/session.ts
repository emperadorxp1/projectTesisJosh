// Estado de la sesión y transcripción. `applyEvent` es puro para poder testearlo.

import { create } from "zustand";

import {
  EVENT_SCHEMA_VERSION,
  type AudioLevel,
  type AudioSourceKind,
  type EventEnvelope,
  type SessionStatus,
  type TranscriptionStatus,
} from "@/ipc/types";

export interface Segment {
  id: string;
  source: AudioSourceKind;
  text: string;
  startMs: number;
  isFinal: boolean;
}

export interface SessionState {
  sessionId: string | null;
  status: SessionStatus | "idle";
  demo: boolean;
  lastSequence: number;
  /** Segmentos en orden de llegada. */
  segments: Segment[];
  lastError: string | null;
  /** Último nivel recibido por fuente. */
  levels: Partial<Record<AudioSourceKind, AudioLevel>>;
  /** Último estado de la transcripción por fuente. */
  transcription: Partial<Record<AudioSourceKind, TranscriptionStatus>>;
  /** Niveles seguidos en silencio por fuente (se reinicia al oír algo). */
  silentRun: Partial<Record<AudioSourceKind, number>>;
  /** La fuente ha tenido sonido alguna vez en esta sesión. */
  heard: Partial<Record<AudioSourceKind, boolean>>;
}

export const initialSessionState: SessionState = {
  sessionId: null,
  status: "idle",
  demo: false,
  lastSequence: 0,
  segments: [],
  lastError: null,
  levels: {},
  transcription: {},
  silentRun: {},
  heard: {},
};

/** Máximo de segmentos en memoria: la transcripción no se guarda por defecto (D-003). */
export const MAX_SEGMENTS = 500;

export function applyEvent(state: SessionState, env: EventEnvelope): SessionState {
  if (env.schema_version !== EVENT_SCHEMA_VERSION) return state;

  // Una nueva sesión empieza con `session_status`; descarta eventos tardíos de sesiones anteriores.
  let base = state;
  if (env.session_id !== state.sessionId) {
    // Una ventana abierta a mitad de sesión (p. ej. el asistente) adopta la sesión en curso.
    const adopt = state.sessionId === null && env.type.startsWith("transcript_");
    if (env.type !== "session_status" && !adopt) return state;
    base = {
      ...initialSessionState,
      sessionId: env.session_id,
      status: adopt ? "running" : initialSessionState.status,
    };
  } else if (env.sequence <= state.lastSequence) {
    return state; // duplicado o desordenado
  }
  const next = { ...base, lastSequence: env.sequence };

  switch (env.type) {
    case "session_status":
      return {
        ...next,
        status: env.payload.status,
        demo: env.payload.demo,
        // Al volver a "running" (p. ej. tras reconectar) el aviso anterior ya no aplica.
        lastError: env.payload.status === "running" ? null : next.lastError,
      };
    case "audio_level": {
      const { source, silent } = env.payload;
      return {
        ...next,
        levels: { ...next.levels, [source]: env.payload },
        silentRun: { ...next.silentRun, [source]: silent ? (next.silentRun[source] ?? 0) + 1 : 0 },
        heard: { ...next.heard, [source]: next.heard[source] || !silent },
      };
    }
    case "transcription_status":
      return {
        ...next,
        transcription: { ...next.transcription, [env.payload.source]: env.payload },
      };
    case "session_error":
      return { ...next, lastError: env.payload.message };
    case "transcript_partial":
    case "transcript_final": {
      const p = env.payload;
      const isFinal = env.type === "transcript_final";
      const idx = next.segments.findIndex((s) => s.id === p.segment_id);
      if (idx >= 0 && next.segments[idx].isFinal) return next; // un final no se reemplaza
      const segment: Segment = {
        id: p.segment_id,
        source: p.source,
        text: p.text,
        startMs: p.start_ms,
        isFinal,
      };
      const segments =
        idx >= 0
          ? next.segments.map((s, i) => (i === idx ? segment : s))
          : [...next.segments, segment].slice(-MAX_SEGMENTS);
      return { ...next, segments };
    }
  }
}

interface SessionStore extends SessionState {
  apply: (env: EventEnvelope) => void;
  reset: () => void;
}

export const useSessionStore = create<SessionStore>((set) => ({
  ...initialSessionState,
  apply: (env) => set((s) => applyEvent(s, env)),
  reset: () => set(initialSessionState),
}));
