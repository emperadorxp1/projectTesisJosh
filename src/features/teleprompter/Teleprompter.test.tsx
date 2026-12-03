import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { HybridState, ScriptPositionEnvelope, TeleprompterState, TeleprompterView } from "@/ipc/types";

const hybridIdle: HybridState = {
  phase: "idle",
  current: null,
  queue: [],
  dropped: 0,
  auto_pause: false,
  paused_by_question: false,
};
import { initialAssistantState, useAssistantStore } from "@/stores/assistant";
import { initialHybridState, useHybridStore } from "@/stores/hybrid";
import { initialTeleprompter, useTeleprompterStore } from "@/stores/teleprompter";

const api = vi.hoisted(() => ({
  getTeleprompterView: vi.fn(),
  getTeleprompterDisplay: vi.fn(),
  saveTeleprompterDisplay: vi.fn(),
  teleprompterControl: vi.fn(),
  startVoiceMode: vi.fn(),
  stopSession: vi.fn(),
  getHybridState: vi.fn(),
  hybridControl: vi.fn(),
  saveHybridPrefs: vi.fn(),
}));
vi.mock("@/ipc/commands", () => ({ commands: api }));
const events = vi.hoisted(() => ({
  handler: null as null | ((e: unknown) => void),
  hybrid: null as null | ((e: unknown) => void),
  assistant: null as null | ((e: unknown) => void),
}));
vi.mock("@/ipc/events", () => ({
  subscribeToAppEvents: () => Promise.resolve(() => undefined),
  subscribeToHybrid: (h: (e: unknown) => void) => {
    events.hybrid = h;
    return Promise.resolve(() => undefined);
  },
  subscribeToAssistantEvents: (h: (e: unknown) => void) => {
    events.assistant = h;
    return Promise.resolve(() => undefined);
  },
  subscribeToScriptPosition: (h: (e: unknown) => void) => {
    events.handler = h;
    return Promise.resolve(() => undefined);
  },
}));

import { confidenceLabel, playLabel, TeleprompterControls } from "./TeleprompterControls";
import { keyToAction, TeleprompterWindow } from "./TeleprompterWindow";

const state: TeleprompterState = {
  script_id: "s1",
  revision: 1,
  mode: "manual",
  wpm: 140,
  playing: false,
  section: 0,
  word: 0,
  position: 0,
  total_words: 5,
  elapsed_ms: 0,
  remaining_ms: 0,
  target_ms: 60_000,
  confidence: null,
  listening: false,
  searching: false,
};

const view: TeleprompterView = {
  script_id: "s1",
  title: "Defensa",
  revision: 1,
  sections: [
    { title: "Intro", words: ["Buenos", "días"] },
    { title: "Cierre", words: ["Muchas", "gracias", "a todos"] },
  ],
  state,
};

function envelope(sequence: number, payload: Partial<TeleprompterState>): ScriptPositionEnvelope {
  return {
    schema_version: 1,
    session_id: "teleprompter",
    sequence,
    type: "script_position_changed",
    payload: { ...state, ...payload },
  };
}

beforeEach(() => {
  Object.values(api).forEach((f) => f.mockReset());
  useTeleprompterStore.setState(initialTeleprompter);
  api.getTeleprompterView.mockResolvedValue(view);
  api.getTeleprompterDisplay.mockRejectedValue({ code: "internal", message: "x" });
  api.teleprompterControl.mockResolvedValue(state);
  api.getHybridState.mockResolvedValue(hybridIdle);
  api.hybridControl.mockResolvedValue(hybridIdle);
  api.saveHybridPrefs.mockImplementation((p) => Promise.resolve(p));
  events.handler = null;
  useHybridStore.setState(initialHybridState);
  useAssistantStore.setState(initialAssistantState);
});

describe("TeleprompterControls", () => {
  it("labels the main button by state", () => {
    expect(playLabel(state)).toBe("Iniciar");
    expect(playLabel({ ...state, position: 3 })).toBe("Reanudar");
    expect(playLabel({ ...state, playing: true })).toBe("Pausar");
  });

  it("sends actions from accessible controls", async () => {
    const onAction = vi.fn();
    render(<TeleprompterControls state={state} position={2} elapsedMs={70_000} onAction={onAction} onVoice={vi.fn()} />);
    const user = userEvent.setup();
    const bar = screen.getByRole("toolbar", { name: "Controles del teleprompter" });

    await user.click(within(bar).getByRole("button", { name: "Iniciar" }));
    await user.click(within(bar).getByRole("button", { name: "Sección siguiente" }));
    await user.click(within(bar).getByRole("button", { name: "Sección anterior" }));
    await user.click(within(bar).getByRole("button", { name: "Reiniciar" }));
    await user.click(within(bar).getByRole("radio", { name: "Temporizado" }));
    expect(onAction.mock.calls.map((c) => c[0])).toEqual([
      { action: "start" },
      { action: "next_section" },
      { action: "prev_section" },
      { action: "restart" },
      { action: "set_mode", mode: "timed" },
    ]);

    expect(screen.getByRole("progressbar", { name: "Progreso del guion" })).toHaveAttribute("aria-valuenow", "50");
    expect(screen.getByLabelText("Tiempo transcurrido")).toHaveTextContent("1:10");
    // 3 palabras restantes a 140 ppm ≈ 1 s.
    expect(screen.getByLabelText("Tiempo restante estimado")).toHaveTextContent("−0:01");
    // Pasado el objetivo, se marca.
    expect(screen.getByLabelText("Duración objetivo").className).toContain("text-destructive");
    expect(screen.getByRole("slider")).toHaveAttribute("aria-valuetext", "140 palabras por minuto");
  });

  it("pause and resume use explicit actions", async () => {
    const onAction = vi.fn();
    const { rerender } = render(
      <TeleprompterControls state={{ ...state, playing: true }} position={1} elapsedMs={0} onAction={onAction} onVoice={vi.fn()} />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Pausar" }));
    rerender(<TeleprompterControls state={{ ...state, position: 1 }} position={1} elapsedMs={0} onAction={onAction} onVoice={vi.fn()} />);
    await userEvent.click(screen.getByRole("button", { name: "Reanudar" }));
    expect(onAction.mock.calls.map((c) => c[0])).toEqual([{ action: "pause" }, { action: "resume" }]);
  });
});

describe("voice controls", () => {
  it("asks for consent instead of switching directly, and shows resync and confidence", async () => {
    const onAction = vi.fn();
    const onVoice = vi.fn();
    const { rerender } = render(
      <TeleprompterControls state={state} position={0} elapsedMs={0} onAction={onAction} onVoice={onVoice} />,
    );
    await userEvent.click(screen.getByRole("radio", { name: "Voz" }));
    expect(onVoice).toHaveBeenCalledTimes(1);
    expect(onAction).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Resincronizar" })).not.toBeInTheDocument();

    const voice = (patch: Partial<TeleprompterState>) => (
      <TeleprompterControls
        state={{ ...state, mode: "voice", ...patch }}
        position={0}
        elapsedMs={0}
        onAction={onAction}
        onVoice={onVoice}
      />
    );
    rerender(voice({ confidence: 0.8, listening: true }));
    expect(screen.getByText("alta")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Resincronizar" }));
    expect(onAction).toHaveBeenCalledWith({ action: "resync" });

    // Buscando tras resincronizar: se indica y el botón queda desactivado.
    rerender(voice({ listening: true, searching: true }));
    expect(screen.getByText(/Buscando tu posición/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Resincronizar" })).toBeDisabled();

    // Con el micrófono detenido, se ofrece volver a escuchar (con consentimiento).
    rerender(voice({ listening: false }));
    expect(screen.getByText("Micrófono detenido")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Resincronizar" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Volver a escuchar" }));
    expect(onVoice).toHaveBeenCalledTimes(2);
  });

  it("labels confidence", () => {
    expect(confidenceLabel(null)).toBe("esperando voz");
    expect(confidenceLabel(0.9)).toBe("alta");
    expect(confidenceLabel(0.5)).toBe("media");
    expect(confidenceLabel(0.2)).toBe("baja");
  });
});

describe("keyboard", () => {
  it("maps keys to actions", () => {
    expect(keyToAction(" ")).toEqual({ action: "toggle" });
    expect(keyToAction("PageDown")).toEqual({ action: "next_section" });
    expect(keyToAction("ArrowLeft")).toEqual({ action: "step", delta: -1 });
    expect(keyToAction("Home")).toEqual({ action: "restart" });
    expect(keyToAction("a")).toBeNull();
  });
});

describe("store", () => {
  it("ignores stale events and flags script changes", () => {
    const s = useTeleprompterStore.getState();
    s.setView(view, 0);
    expect(s.apply(envelope(5, { position: 2 }), 10)).toBe(false);
    expect(useTeleprompterStore.getState().state?.position).toBe(2);
    expect(s.apply(envelope(4, { position: 1 }), 20)).toBe(false);
    expect(useTeleprompterStore.getState().state?.position).toBe(2);
    expect(s.apply(envelope(6, { revision: 2 }), 30)).toBe(true);
  });
});

describe("TeleprompterWindow", () => {
  it("renders the script and navigates with keyboard and clicks", async () => {
    render(<TeleprompterWindow />);
    expect(await screen.findByRole("heading", { name: "Defensa" })).toBeInTheDocument();
    const text = screen.getByRole("region", { name: "Texto del guion" });
    expect(within(text).getByText("Cierre")).toBeInTheDocument();
    // Palabras con espacios internos se muestran tal cual las tokenizó Rust.
    expect(within(text).getByText("a todos")).toBeInTheDocument();

    const user = userEvent.setup();
    await user.click(within(text).getByText("gracias"));
    text.focus();
    await user.keyboard("{PageDown}{ArrowRight}");
    expect(api.teleprompterControl.mock.calls.map((c) => c[0])).toEqual([
      { action: "seek", section: 1, word: 1 },
      { action: "next_section" },
      { action: "step", delta: 1 },
    ]);
  });

  it("keeps the cursor across events and reloads on a new revision", async () => {
    render(<TeleprompterWindow />);
    await screen.findByRole("heading", { name: "Defensa" });
    act(() => events.handler?.(envelope(1, { position: 3, elapsed_ms: 2_000 })));
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "75");
    expect(api.getTeleprompterView).toHaveBeenCalledTimes(1);
    act(() => events.handler?.(envelope(2, { revision: 2 })));
    expect(api.getTeleprompterView).toHaveBeenCalledTimes(2);
  });

  it("blocks the print dialog shortcut", async () => {
    render(<TeleprompterWindow />);
    await screen.findByRole("heading", { name: "Defensa" });
    const e = new KeyboardEvent("keydown", { key: "P", ctrlKey: true, shiftKey: true, cancelable: true });
    window.dispatchEvent(e);
    expect(e.defaultPrevented).toBe(true);
    expect(api.teleprompterControl).not.toHaveBeenCalled();
  });

  it("voice mode needs explicit consent and reports backend errors", async () => {
    api.startVoiceMode.mockRejectedValueOnce({
      code: "validation",
      message: "el modo voz transcribe con OpenAI: desactiva el modo demo en Ajustes",
    });
    render(<TeleprompterWindow />);
    await screen.findByRole("heading", { name: "Defensa" });
    const user = userEvent.setup();
    await user.click(screen.getByRole("radio", { name: "Voz" }));
    const dialog = screen.getByRole("dialog", { name: "Activar modo voz" });
    const activate = within(dialog).getByRole("button", { name: "Activar modo voz" });
    expect(activate).toBeDisabled();
    await user.click(within(dialog).getByRole("checkbox", { name: /Acepto/ }));
    await user.click(activate);
    expect(api.startVoiceMode).toHaveBeenCalledWith(true);
    expect(await screen.findByRole("alert")).toHaveTextContent("desactiva el modo demo");
    expect(screen.getByRole("dialog", { name: "Activar modo voz" })).toBeInTheDocument();

    api.startVoiceMode.mockResolvedValueOnce({ ...state, mode: "voice" });
    await user.click(activate);
    expect(screen.queryByRole("dialog", { name: "Activar modo voz" })).not.toBeInTheDocument();
    expect(api.teleprompterControl).not.toHaveBeenCalled();
  });

  it("shows how to open a script when none is open", async () => {
    api.getTeleprompterView.mockResolvedValue(null);
    render(<TeleprompterWindow />);
    expect(await screen.findByText(/No hay ningún guion abierto/)).toBeInTheDocument();
  });

  it("shows a remote question with its answer and returns to the script", async () => {
    render(<TeleprompterWindow />);
    await screen.findByText("Buenos");
    expect(screen.queryByRole("region", { name: "Pregunta de la reunión" })).not.toBeInTheDocument();
    act(() =>
      events.hybrid?.({
        schema_version: 1,
        session_id: "hybrid",
        sequence: 1,
        type: "hybrid_state_changed",
        payload: {
          ...hybridIdle,
          phase: "answering",
          paused_by_question: true,
          current: { question_id: 5, text: "¿Por qué Rust?", status: "answering", message: null },
        },
      }),
    );
    act(() =>
      events.assistant?.({
        schema_version: 1,
        session_id: "assistant",
        sequence: 1,
        type: "question_detected",
        payload: { question_id: 5, text: "¿Por qué Rust?", source: "remote_audio", origin: "auto", confidence: 0.9, category: "technical" },
      }),
    );
    act(() =>
      events.assistant?.({
        schema_version: 1,
        session_id: "assistant",
        sequence: 2,
        type: "answer_delta",
        payload: { question_id: 5, delta: "Por seguridad de memoria." },
      }),
    );
    const panel = screen.getByRole("region", { name: "Pregunta de la reunión" });
    expect(within(panel).getByText("¿Por qué Rust?")).toBeInTheDocument();
    expect(within(panel).getByText("Por seguridad de memoria.")).toBeInTheDocument();
    await userEvent.click(within(panel).getByRole("button", { name: /Retomar guion/ }));
    expect(api.hybridControl).toHaveBeenCalledWith({ action: "resume" });
  });
});
