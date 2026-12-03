import { describe, expect, it } from "vitest";

import type { TeleprompterState } from "@/ipc/types";

import {
  countWords,
  formatClock,
  liveElapsed,
  livePosition,
  offsetAt,
  progressPct,
  remainingMs,
  wordOffsets,
} from "./teleprompter";

const base: TeleprompterState = {
  script_id: "s",
  revision: 1,
  mode: "timed",
  wpm: 120,
  playing: true,
  section: 0,
  word: 10,
  position: 10,
  total_words: 101,
  elapsed_ms: 5_000,
  remaining_ms: 0,
  target_ms: null,
  confidence: null,
  listening: false,
  searching: false,
};

describe("livePosition", () => {
  it("advances from the last sync only while playing in timed mode", () => {
    expect(livePosition(base, 1_000, 31_000)).toBe(70); // 30 s a 120 ppm
    expect(livePosition({ ...base, playing: false }, 1_000, 31_000)).toBe(10);
    expect(livePosition({ ...base, mode: "manual" }, 1_000, 31_000)).toBe(10);
    expect(livePosition(base, 1_000, 999_999)).toBe(100); // se limita a la última palabra
    expect(livePosition(base, 1_000, 500)).toBe(10); // reloj hacia atrás: sin retroceso
  });

  it("elapsed and remaining", () => {
    expect(liveElapsed(base, 1_000, 3_000)).toBe(7_000);
    expect(liveElapsed({ ...base, playing: false }, 1_000, 3_000)).toBe(5_000);
    expect(remainingMs(base, 41)).toBe(30_000);
    expect(progressPct(base, 50)).toBe(50);
    expect(progressPct({ ...base, total_words: 0 }, 0)).toBe(0);
  });
});

describe("formatting", () => {
  it("formats clocks", () => {
    expect(formatClock(0)).toBe("0:00");
    expect(formatClock(65_400)).toBe("1:05");
    expect(formatClock(3_725_000)).toBe("1:02:05");
  });

  it("counts words like the backend", () => {
    expect(countWords("  Hola,\n\tmundo  ¿qué tal? ")).toBe(4);
    expect(countWords("   ")).toBe(0);
  });
});

describe("smooth offsets", () => {
  it("spreads words of a line across its height", () => {
    // Dos líneas: 4 palabras en y=0 y 2 palabras en y=60 (alto de línea 60).
    const o = wordOffsets([0, 0, 0, 0, 60, 60], 60);
    expect(o).toEqual([0, 15, 30, 45, 60, 90]);
    expect(offsetAt(o, 1.5)).toBe(22.5);
    expect(offsetAt(o, 3.5)).toBe(52.5);
    expect(offsetAt(o, 99)).toBe(90);
    expect(offsetAt([], 3)).toBe(0);
  });
});
