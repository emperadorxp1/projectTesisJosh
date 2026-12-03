import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { AssistantEnvelope, AssistantEvent } from "@/ipc/types";
import { initialAssistantState, useAssistantStore } from "@/stores/assistant";
import { initialSessionState, useSessionStore } from "@/stores/session";

const api = vi.hoisted(() => ({
  getAssistantStatus: vi.fn(),
  askQuestion: vi.fn(),
  retryAnswer: vi.fn(),
  cancelAnswer: vi.fn(),
  clearAssistant: vi.fn(),
  stopSession: vi.fn(),
}));
vi.mock("@/ipc/commands", () => ({ commands: api }));
const events = vi.hoisted(() => ({ handler: null as null | ((e: AssistantEnvelope) => void) }));
vi.mock("@/ipc/events", () => ({
  subscribeToAppEvents: () => Promise.resolve(() => undefined),
  subscribeToAssistantEvents: (h: (e: AssistantEnvelope) => void) => {
    events.handler = h;
    return Promise.resolve(() => undefined);
  },
}));

import { AssistantWindow } from "./AssistantWindow";

let seq = 0;
function emit(event: AssistantEvent) {
  act(() => events.handler?.({ schema_version: 1, session_id: "assistant", sequence: ++seq, ...event } as AssistantEnvelope));
}

beforeEach(() => {
  Object.values(api).forEach((f) => f.mockReset());
  api.getAssistantStatus.mockResolvedValue({ available: true, reason: null });
  api.askQuestion.mockResolvedValue(1);
  api.retryAnswer.mockResolvedValue(undefined);
  api.cancelAnswer.mockResolvedValue(undefined);
  api.clearAssistant.mockResolvedValue(undefined);
  useAssistantStore.setState(initialAssistantState);
  useSessionStore.setState(initialSessionState);
});

describe("AssistantWindow", () => {
  it("shows a detected question with its streaming answer and basis", async () => {
    render(<AssistantWindow />);
    await screen.findByText(/aparecerán aquí/);
    emit({
      type: "question_detected",
      payload: { question_id: 7, text: "¿Cómo escalarías el servicio?", source: "remote_audio", origin: "auto", confidence: 0.9, category: "technical" },
    });
    expect(screen.getByText("¿Cómo escalarías el servicio?")).toBeInTheDocument();
    expect(screen.getByText("Pensando…")).toBeInTheDocument();
    emit({ type: "answer_delta", payload: { question_id: 7, delta: "Con réplicas " } });
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(api.cancelAnswer).toHaveBeenCalledWith(7);
    emit({
      type: "answer_completed",
      payload: { question_id: 7, status: "completed", text: "Con réplicas y caché.", basis: "general", message: null },
    });
    expect(screen.getByText("Con réplicas y caché.")).toBeInTheDocument();
    expect(screen.getByText("Conocimiento general")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Reintentar" }));
    expect(api.retryAnswer).toHaveBeenCalledWith(7);
  });

  it("asks a manual question and answers a selected intervention", async () => {
    useSessionStore.setState({
      ...initialSessionState,
      sessionId: "s",
      status: "running",
      segments: [{ id: "a", source: "remote_audio", text: "Explícanos tu arquitectura", startMs: 0, isFinal: true }],
    });
    render(<AssistantWindow />);
    await userEvent.type(screen.getByLabelText("Escribe una pregunta"), "¿Qué es Tauri?");
    await userEvent.click(screen.getByRole("button", { name: "Preguntar" }));
    expect(api.askQuestion).toHaveBeenCalledWith("¿Qué es Tauri?");
    expect(screen.getByLabelText("Escribe una pregunta")).toHaveValue("");
    await userEvent.click(screen.getByRole("button", { name: "Responder: Explícanos tu arquitectura" }));
    expect(api.askQuestion).toHaveBeenCalledWith("Explícanos tu arquitectura");
  });

  it("explains why the AI is unavailable and shows errors", async () => {
    api.getAssistantStatus.mockResolvedValue({ available: false, reason: "guarda la clave de OpenAI en Ajustes" });
    api.askQuestion.mockRejectedValue({ code: "validation", message: "la IA no está disponible" });
    render(<AssistantWindow />);
    expect(await screen.findByText(/guarda la clave de OpenAI/)).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText("Escribe una pregunta"), "hola");
    await userEvent.click(screen.getByRole("button", { name: "Preguntar" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("la IA no está disponible");
  });
});
