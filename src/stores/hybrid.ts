// Estado de la exposición con preguntas (modo híbrido). `applyHybridEvent` es puro para testearlo.

import { create } from "zustand";

import { EVENT_SCHEMA_VERSION, HYBRID_ACTIVE, type HybridEnvelope, type HybridState } from "@/ipc/types";

export interface HybridStoreState {
  state: HybridState | null;
  lastSequence: number;
}

export const initialHybridState: HybridStoreState = { state: null, lastSequence: 0 };

export function applyHybridEvent(s: HybridStoreState, env: HybridEnvelope): HybridStoreState {
  if (env.schema_version !== EVENT_SCHEMA_VERSION || env.sequence <= s.lastSequence) return s;
  return { state: env.payload, lastSequence: env.sequence };
}

export function isHybridActive(state: HybridState | null): boolean {
  return state !== null && HYBRID_ACTIVE.includes(state.phase);
}

interface HybridStore extends HybridStoreState {
  apply: (env: HybridEnvelope) => void;
  /** Estado leído con un comando (sin secuencia): no sustituye a uno más reciente por evento. */
  set: (state: HybridState) => void;
}

export const useHybridStore = create<HybridStore>((set) => ({
  ...initialHybridState,
  apply: (env) => set((s) => applyHybridEvent(s, env)),
  set: (state) => set((s) => ({ ...s, state })),
}));
