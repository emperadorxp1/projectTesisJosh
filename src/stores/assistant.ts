// Historial temporal del asistente (solo en memoria). `applyAssistantEvent` es puro para testearlo.

import { create } from "zustand";

import {
  EVENT_SCHEMA_VERSION,
  type AnswerBasis,
  type AnswerStatus,
  type AssistantEnvelope,
  type AudioSourceKind,
  type QuestionOrigin,
} from "@/ipc/types";

export interface QuestionItem {
  id: number;
  text: string;
  source: AudioSourceKind | null;
  origin: QuestionOrigin;
  answer: string;
  /** `streaming` mientras llegan fragmentos; `pending` antes del primero. */
  status: "pending" | "streaming" | AnswerStatus;
  basis: AnswerBasis | null;
  message: string | null;
}

export interface AssistantState {
  /** Más reciente primero. */
  items: QuestionItem[];
  currentId: number | null;
  lastSequence: number;
}

export const initialAssistantState: AssistantState = { items: [], currentId: null, lastSequence: 0 };

/** Preguntas que se conservan en el historial temporal. */
export const MAX_QUESTIONS = 20;

function update(state: AssistantState, id: number, f: (q: QuestionItem) => QuestionItem): QuestionItem[] {
  return state.items.map((q) => (q.id === id ? f(q) : q));
}

export function applyAssistantEvent(state: AssistantState, env: AssistantEnvelope): AssistantState {
  if (env.schema_version !== EVENT_SCHEMA_VERSION || env.sequence <= state.lastSequence) return state;
  const next = { ...state, lastSequence: env.sequence };
  switch (env.type) {
    case "question_detected": {
      const p = env.payload;
      const item: QuestionItem = {
        id: p.question_id,
        text: p.text,
        source: p.source,
        origin: p.origin,
        answer: "",
        status: "pending",
        basis: null,
        message: null,
      };
      const rest = next.items.filter((q) => q.id !== p.question_id);
      return { ...next, items: [item, ...rest].slice(0, MAX_QUESTIONS), currentId: p.question_id };
    }
    case "answer_delta": {
      const { question_id, delta } = env.payload;
      return {
        ...next,
        items: update(next, question_id, (q) => {
          // Un reintento empieza de cero: el primer fragmento sustituye la respuesta anterior.
          const restart = q.status !== "streaming";
          return {
            ...q,
            status: "streaming",
            answer: restart ? delta : q.answer + delta,
            basis: restart ? null : q.basis,
            message: null,
          };
        }),
      };
    }
    case "answer_completed": {
      const p = env.payload;
      return {
        ...next,
        items: update(next, p.question_id, (q) => ({
          ...q,
          status: p.status,
          // Si se cancela o falla, se conserva el texto que ya había llegado.
          answer: p.text || q.answer,
          basis: p.status === "completed" ? p.basis : q.basis,
          message: p.message,
        })),
      };
    }
  }
}

/** Marca una pregunta como pendiente al reintentar (antes de que llegue el primer fragmento). */
export function markRetry(state: AssistantState, id: number): AssistantState {
  return {
    ...state,
    currentId: id,
    items: update(state, id, (q) => ({ ...q, status: "pending", message: null })),
  };
}

interface AssistantStore extends AssistantState {
  apply: (env: AssistantEnvelope) => void;
  select: (id: number) => void;
  retrying: (id: number) => void;
  clear: () => void;
}

export const useAssistantStore = create<AssistantStore>((set) => ({
  ...initialAssistantState,
  apply: (env) => set((s) => applyAssistantEvent(s, env)),
  select: (id) => set({ currentId: id }),
  retrying: (id) => set((s) => markRetry(s, id)),
  clear: () => set((s) => ({ ...initialAssistantState, lastSequence: s.lastSequence })),
}));
