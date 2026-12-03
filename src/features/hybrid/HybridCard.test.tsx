import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { HybridEnvelope, HybridState } from "@/ipc/types";
import { initialCaptureForm, useCaptureForm } from "@/stores/captureForm";
import { initialHybridState, useHybridStore } from "@/stores/hybrid";

const api = vi.hoisted(() => ({
  listScripts: vi.fn(),
  listAudioDevices: vi.fn(),
  listAudioApps: vi.fn(),
  getHybridPrefs: vi.fn(),
  saveHybridPrefs: vi.fn(),
  getHybridState: vi.fn(),
  startHybrid: vi.fn(),
  stopHybrid: vi.fn(),
}));
vi.mock("@/ipc/commands", () => ({ commands: api }));
const events = vi.hoisted(() => ({ hybrid: null as null | ((e: HybridEnvelope) => void) }));
vi.mock("@/ipc/events", () => ({
  subscribeToHybrid: (h: (e: HybridEnvelope) => void) => {
    events.hybrid = h;
    return Promise.resolve(() => undefined);
  },
  subscribeToAssistantEvents: () => Promise.resolve(() => undefined),
}));

import { buildHybridConfig, HybridCard } from "./HybridCard";

const idle: HybridState = {
  phase: "idle",
  current: null,
  queue: [],
  dropped: 0,
  auto_pause: false,
  paused_by_question: false,
};

beforeEach(() => {
  Object.values(api).forEach((f) => f.mockReset());
  api.listScripts.mockResolvedValue([{ id: "s1", title: "Tesis", revision: 1, updated_at: "", sections: 2, words: 300 }]);
  api.listAudioDevices.mockResolvedValue({ inputs: [], outputs: [] });
  api.listAudioApps.mockResolvedValue([{ pid: 42, name: "Zoom", active: true }]);
  api.getHybridPrefs.mockResolvedValue({ auto_pause: false });
  api.saveHybridPrefs.mockImplementation((p) => Promise.resolve(p));
  api.getHybridState.mockResolvedValue(idle);
  api.startHybrid.mockResolvedValue({ ...idle, phase: "presenting" });
  api.stopHybrid.mockResolvedValue({ ...idle, phase: "completed" });
  useHybridStore.setState(initialHybridState);
  useCaptureForm.setState(initialCaptureForm);
});

describe("buildHybridConfig", () => {
  it("needs consent, a script and a remote source", () => {
    expect(buildHybridConfig("s1", "default", "app:42", false)).toBeNull();
    expect(buildHybridConfig("", "default", "app:42", true)).toBeNull();
    expect(buildHybridConfig("s1", "default", "none", true)).toBeNull();
    expect(buildHybridConfig("s1", "mic:abc", "app:42", true)).toEqual({
      script_id: "s1",
      mic: { device_id: "abc" },
      remote: { kind: "process", pid: 42 },
      consent: true,
    });
  });
});

describe("HybridCard", () => {
  it("requires consent and starts the presentation with the chosen sources", async () => {
    render(<HybridCard />);
    await screen.findByRole("option", { name: "Tesis" });
    await screen.findByRole("option", { name: "Zoom (sonando)" });
    await userEvent.selectOptions(screen.getByLabelText("Audio de la reunión"), "app:42");
    const start = screen.getByRole("button", { name: "Empezar exposición" });
    expect(start).toBeDisabled();
    await userEvent.click(screen.getByLabelText(/Tengo permiso/));
    await userEvent.click(screen.getByLabelText(/Pausar el guion/));
    expect(api.saveHybridPrefs).toHaveBeenCalledWith({ auto_pause: true });
    await userEvent.click(start);
    expect(api.startHybrid).toHaveBeenCalledWith({
      script_id: "s1",
      mic: { device_id: null },
      remote: { kind: "process", pid: 42 },
      consent: true,
    });
  });

  it("shows the live state and stops", async () => {
    render(<HybridCard />);
    await screen.findByRole("option", { name: "Tesis" });
    act(() =>
      events.hybrid?.({
        schema_version: 1,
        session_id: "hybrid",
        sequence: 1,
        type: "hybrid_state_changed",
        payload: { ...idle, phase: "answering", queue: [{ question_id: 2, text: "¿?", status: "pending", message: null }] },
      }),
    );
    expect(screen.getByRole("status")).toHaveTextContent("Respondiendo a una pregunta · 1 en cola");
    await userEvent.click(screen.getByRole("button", { name: "Terminar exposición" }));
    expect(api.stopHybrid).toHaveBeenCalled();
  });
});
