// Cálculos de presentación del teleprompter. La posición canónica la decide Rust; aquí solo se
// interpola entre eventos con un reloj monotónico (`performance.now()`), sin acumular deriva.

import type { TeleprompterState } from "@/ipc/types";

/** Posición en vivo: en modo temporizado y en marcha, avanza desde la última sincronización. */
export function livePosition(s: TeleprompterState, syncedAt: number, now: number): number {
  if (!s.playing || s.mode !== "timed") return s.position;
  const max = Math.max(0, s.total_words - 1);
  return Math.min(max, s.position + (Math.max(0, now - syncedAt) * s.wpm) / 60_000);
}

export function liveElapsed(s: TeleprompterState, syncedAt: number, now: number): number {
  return s.playing ? s.elapsed_ms + Math.max(0, now - syncedAt) : s.elapsed_ms;
}

export function remainingMs(s: TeleprompterState, position: number): number {
  return (Math.max(0, s.total_words - position) * 60_000) / s.wpm;
}

/** Progreso de 0 a 100. */
export function progressPct(s: TeleprompterState, position: number): number {
  if (s.total_words <= 1) return s.total_words === 1 ? 100 : 0;
  return Math.round((Math.min(position, s.total_words - 1) / (s.total_words - 1)) * 100);
}

/** `m:ss` o `h:mm:ss`. */
export function formatClock(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const sec = String(total % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
}

export function countWords(text: string): number {
  const t = text.trim();
  return t === "" ? 0 : t.split(/\s+/).length;
}

/** Duración estimada de lectura a `wpm` palabras por minuto. */
export function estimateMs(words: number, wpm: number): number {
  return (words * 60_000) / wpm;
}

/**
 * Coordenada vertical "continua" de cada palabra: dentro de una línea, las palabras se reparten
 * a lo largo de la altura de la línea, así el texto sube de forma suave y no a saltos de línea.
 */
export function wordOffsets(tops: number[], lineHeight: number): number[] {
  const out = new Array<number>(tops.length);
  let i = 0;
  while (i < tops.length) {
    let j = i;
    while (j + 1 < tops.length && Math.abs(tops[j + 1] - tops[i]) < 1) j++;
    const n = j - i + 1;
    for (let k = i; k <= j; k++) out[k] = tops[i] + (lineHeight * (k - i)) / n;
    i = j + 1;
  }
  return out;
}

/** Interpola la coordenada de una posición fraccionaria. */
export function offsetAt(offsets: number[], position: number): number {
  if (offsets.length === 0) return 0;
  const i = Math.min(Math.max(0, Math.floor(position)), offsets.length - 1);
  const next = offsets[Math.min(i + 1, offsets.length - 1)];
  return offsets[i] + (position - i) * (next - offsets[i]);
}
