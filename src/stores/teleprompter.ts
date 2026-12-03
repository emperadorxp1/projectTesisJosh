import { create } from "zustand";

import type { ScriptPositionEnvelope, TeleprompterState, TeleprompterView } from "@/ipc/types";

interface TeleprompterStore {
  view: TeleprompterView | null;
  state: TeleprompterState | null;
  /** `performance.now()` de la última sincronización con Rust (base de la interpolación). */
  syncedAt: number;
  lastSequence: number;
  setView: (view: TeleprompterView | null, now?: number) => void;
  /** Aplica un evento; devuelve `true` si el guion o su revisión cambiaron (hay que recargar). */
  apply: (e: ScriptPositionEnvelope, now?: number) => boolean;
}

export const initialTeleprompter = {
  view: null as TeleprompterView | null,
  state: null as TeleprompterState | null,
  syncedAt: 0,
  lastSequence: -1,
};

export const useTeleprompterStore = create<TeleprompterStore>((set, get) => ({
  ...initialTeleprompter,

  setView: (view, now = performance.now()) => set({ view, state: view?.state ?? null, syncedAt: now }),

  apply: (e, now = performance.now()) => {
    const { lastSequence, view } = get();
    // Los eventos pueden llegar desordenados desde hilos distintos: se ignoran los antiguos.
    if (e.sequence <= lastSequence) return false;
    set({ state: e.payload, syncedAt: now, lastSequence: e.sequence });
    return !view || view.script_id !== e.payload.script_id || view.revision !== e.payload.revision;
  },
}));
