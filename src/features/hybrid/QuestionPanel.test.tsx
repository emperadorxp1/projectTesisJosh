import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { HybridState } from "@/ipc/types";
import type { QuestionItem } from "@/stores/assistant";

import { QuestionPanel } from "./QuestionPanel";

const q = (id: number, status: HybridState["queue"][number]["status"] = "pending") => ({
  question_id: id,
  text: `¿Pregunta ${id}?`,
  status,
  message: status === "failed" ? "sin red" : null,
});

const base: HybridState = {
  phase: "answering",
  current: q(1, "answered"),
  queue: [q(2)],
  dropped: 0,
  auto_pause: false,
  paused_by_question: true,
};

const answer: QuestionItem = {
  id: 1,
  text: "¿Pregunta 1?",
  source: "remote_audio",
  origin: "auto",
  answer: "Rust da seguridad de memoria.",
  status: "completed",
  basis: "general",
  message: null,
};

describe("QuestionPanel", () => {
  it("shows the question, the suggested answer and the return to the script", async () => {
    const onAction = vi.fn();
    const onAutoPause = vi.fn();
    render(<QuestionPanel state={base} answer={answer} onAction={onAction} onAutoPause={onAutoPause} />);
    expect(screen.getByText("¿Pregunta 1?")).toBeInTheDocument();
    expect(screen.getByText("Rust da seguridad de memoria.")).toBeInTheDocument();
    expect(screen.getByText("Conocimiento general")).toBeInTheDocument();
    expect(screen.getByText("Guion en pausa")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /Retomar guion/ }));
    expect(onAction).toHaveBeenLastCalledWith({ action: "resume" });
    await userEvent.click(screen.getByRole("button", { name: "Descartar" }));
    expect(onAction).toHaveBeenLastCalledWith({ action: "dismiss", question_id: 1 });
    await userEvent.click(screen.getByRole("button", { name: "Siguiente pregunta (+1)" }));
    expect(onAction).toHaveBeenLastCalledWith({ action: "answer_next" });
    await userEvent.click(screen.getByLabelText(/Pausar el guion/));
    expect(onAutoPause).toHaveBeenCalledWith(true);
  });

  it("shows progress, failures with retry, and the queue alone", async () => {
    const onAction = vi.fn();
    const { rerender } = render(
      <QuestionPanel state={{ ...base, current: q(1), queue: [] }} answer={undefined} onAction={onAction} onAutoPause={vi.fn()} />,
    );
    expect(screen.getByText(/Generando respuesta/)).toBeInTheDocument();

    rerender(<QuestionPanel state={{ ...base, current: q(1, "failed"), queue: [] }} answer={undefined} onAction={onAction} onAutoPause={vi.fn()} />);
    expect(screen.getByRole("alert")).toHaveTextContent("sin red");
    await userEvent.click(screen.getByRole("button", { name: "Reintentar" }));
    expect(onAction).toHaveBeenLastCalledWith({ action: "retry" });

    rerender(<QuestionPanel state={{ ...base, current: null, queue: [q(2), q(3)] }} answer={undefined} onAction={onAction} onAutoPause={vi.fn()} />);
    expect(screen.getByText(/2 preguntas en cola/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Responder" }));
    expect(onAction).toHaveBeenLastCalledWith({ action: "answer_next" });
    await userEvent.click(screen.getByRole("button", { name: "Descartar" }));
    expect(onAction).toHaveBeenLastCalledWith({ action: "dismiss", question_id: 2 });

    rerender(<QuestionPanel state={{ ...base, current: null, queue: [] }} answer={undefined} onAction={onAction} onAutoPause={vi.fn()} />);
    expect(screen.queryByRole("region", { name: /Pregunta de la reunión/ })).not.toBeInTheDocument();
  });
});
