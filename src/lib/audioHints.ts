// Avisos sobre la llegada de audio. Puros para poder testearlos.

import type { SessionState } from "@/stores/session";

/** El backend publica unos 10 niveles por segundo y fuente (`level_interval` de 100 ms). */
export const LEVELS_PER_SECOND = 10;
/** Sin sonido remoto durante este tiempo desde el inicio: probablemente la fuente es otra. */
export const NEVER_HEARD_S = 15;

const LIVE = ["running", "reconnecting"];

/**
 * Aviso si no llega sonido de la reunión. Solo antes de haber oído algo: durante una exposición
 * es normal que la reunión esté en silencio mucho rato, así que después no se insiste.
 */
export function remoteAudioHint(s: Pick<SessionState, "status" | "demo" | "levels" | "silentRun" | "heard">): string | null {
  if (s.demo || !LIVE.includes(s.status) || !s.levels.remote_audio) return null;
  if (s.heard.remote_audio) return null;
  const silentS = (s.silentRun.remote_audio ?? 0) / LEVELS_PER_SECOND;
  if (silentS < NEVER_HEARD_S) return null;
  return "Todavía no llega sonido de la reunión. Si alguien está hablando y el medidor no se mueve, revisa la fuente elegida (la aplicación o la salida por la que lo escuchas).";
}
