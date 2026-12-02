import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

vi.mock("@/ipc/commands", () => ({ commands: { stopSession: vi.fn() } }));

import { useSessionStore } from "@/stores/session";

import { ErrorBoundary } from "./ErrorBoundary";

function Boom(): never {
  throw new Error("fallo de prueba");
}

describe("ErrorBoundary", () => {
  it("shows a stop button instead of a blank window while capturing", () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    useSessionStore.setState({ status: "running", demo: false, sessionId: "s1" });
    render(
      <ErrorBoundary>
        <Boom />
      </ErrorBoundary>,
    );
    expect(screen.getByRole("alert")).toHaveTextContent("La captura de audio sigue activa");
    expect(screen.getByRole("button", { name: "Detener captura" })).toBeInTheDocument();
  });
});
