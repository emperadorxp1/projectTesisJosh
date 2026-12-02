import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { EventEnvelope } from "@/ipc/types";
import { initialCaptureForm, useCaptureForm } from "@/stores/captureForm";
import { initialSessionState, useSessionStore } from "@/stores/session";

const api = vi.hoisted(() => ({
  listAudioDevices: vi.fn(),
  listAudioApps: vi.fn(),
  startSession: vi.fn(),
  stopSession: vi.fn(),
  setCapturePaused: vi.fn(),
}));
vi.mock("@/ipc/commands", () => ({ commands: api }));

import { CaptureIndicator } from "./CaptureIndicator";
import { buildConfig, CapturePanel } from "./CapturePanel";
import { levelToFraction } from "./LevelMeter";

function status(s: "running" | "paused", sequence: number): EventEnvelope {
  return { schema_version: 1, session_id: "s1", sequence, type: "session_status", payload: { status: s, demo: false } };
}

beforeEach(() => {
  Object.values(api).forEach((f) => f.mockReset());
  useSessionStore.setState(initialSessionState);
  useCaptureForm.setState(initialCaptureForm);
  api.listAudioDevices.mockResolvedValue({
    inputs: [{ id: "{mic-1}", name: "QuadCast", is_default: true }],
    outputs: [{ id: "{out-1}", name: "G733", is_default: true }],
  });
  api.listAudioApps.mockResolvedValue([{ pid: 7672, name: "Chrome", active: true }]);
  api.startSession.mockResolvedValue("s1");
  api.stopSession.mockResolvedValue(undefined);
  api.setCapturePaused.mockResolvedValue(undefined);
});

describe("buildConfig", () => {
  it("maps selections to the backend shape", () => {
    expect(buildConfig("default", "system:default", true)).toEqual({
      mic: { device_id: null },
      remote: { kind: "system", device_id: null },
      consent: true,
    });
    expect(buildConfig("mic:{a}", "app:7672", false)).toEqual({
      mic: { device_id: "{a}" },
      remote: { kind: "process", pid: 7672 },
      consent: false,
    });
    expect(buildConfig("none", "system:{out}", true).remote).toEqual({ kind: "system", device_id: "{out}" });
    expect(buildConfig("none", "none", true)).toEqual({ mic: null, remote: null, consent: true });
  });
});

describe("CapturePanel", () => {
  it("requires consent before starting and sends the chosen app", async () => {
    render(<CapturePanel />);
    const start = screen.getByRole("button", { name: "Iniciar captura" });
    expect(start).toBeDisabled();
    await userEvent.selectOptions(await screen.findByLabelText("Audio de la reunión"), "app:7672");
    await userEvent.click(screen.getByLabelText(/Tengo permiso/));
    expect(start).toBeEnabled();
    await userEvent.click(start);
    expect(api.startSession).toHaveBeenCalledWith({
      mic: { device_id: null },
      remote: { kind: "process", pid: 7672 },
      consent: true,
    });
  });

  it("warns that whole-output capture includes other sounds", async () => {
    render(<CapturePanel />);
    expect(await screen.findByText(/incluye notificaciones/)).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Audio de la reunión"), "app:7672");
    expect(screen.queryByText(/incluye notificaciones/)).not.toBeInTheDocument();
  });

  it("disables start when no source is selected", async () => {
    render(<CapturePanel />);
    await userEvent.click(screen.getByLabelText(/Tengo permiso/));
    await userEvent.selectOptions(await screen.findByLabelText("Tu micrófono"), "none");
    await userEvent.selectOptions(screen.getByLabelText("Audio de la reunión"), "none");
    expect(screen.getByRole("button", { name: "Iniciar captura" })).toBeDisabled();
  });

  it("shows pause/stop and meters while capturing", async () => {
    render(<CapturePanel />);
    await screen.findByLabelText("Tu micrófono");
    act(() => useSessionStore.getState().apply(status("running", 1)));
    expect(screen.getAllByRole("meter")).toHaveLength(2);
    expect(screen.getByLabelText("Tu micrófono")).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Pausar" }));
    expect(api.setCapturePaused).toHaveBeenCalledWith("s1", true);
    await userEvent.click(screen.getByRole("button", { name: "Detener" }));
    expect(api.stopSession).toHaveBeenCalledWith("s1");
  });
});

describe("CaptureIndicator", () => {
  it("is hidden when idle and visible with a stop button while capturing", async () => {
    const { rerender } = render(<CaptureIndicator />);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    act(() => useSessionStore.getState().apply(status("running", 1)));
    rerender(<CaptureIndicator />);
    expect(screen.getByRole("status")).toHaveTextContent("Capturando audio");
    act(() => useSessionStore.getState().apply(status("paused", 2)));
    expect(screen.getByRole("status")).toHaveTextContent("Captura en pausa");
    await userEvent.click(screen.getByRole("button", { name: "Detener" }));
    expect(api.stopSession).toHaveBeenCalledWith("s1");
  });

  it("is not shown for the demo session", () => {
    render(<CaptureIndicator />);
    act(() =>
      useSessionStore.getState().apply({
        schema_version: 1,
        session_id: "d1",
        sequence: 1,
        type: "session_status",
        payload: { status: "running", demo: true },
      }),
    );
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });
});

describe("levelToFraction", () => {
  it("maps -60..0 dB to 0..1 and clamps", () => {
    expect(levelToFraction(-60)).toBe(0);
    expect(levelToFraction(-30)).toBe(0.5);
    expect(levelToFraction(0)).toBe(1);
    expect(levelToFraction(-120)).toBe(0);
    expect(levelToFraction(6)).toBe(1);
  });
});

describe("selection persistence", () => {
  it("keeps the selection after the panel is unmounted (tab switch)", async () => {
    const { unmount } = render(<CapturePanel />);
    await userEvent.selectOptions(await screen.findByLabelText("Audio de la reunión"), "app:7672");
    await userEvent.click(screen.getByLabelText(/Tengo permiso/));
    unmount();
    render(<CapturePanel />);
    expect(await screen.findByLabelText("Audio de la reunión")).toHaveValue("app:7672");
    expect(screen.getByLabelText(/Tengo permiso/)).toBeChecked();
  });
});
