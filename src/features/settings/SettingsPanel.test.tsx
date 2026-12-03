import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Settings } from "@/ipc/types";

const api = vi.hoisted(() => ({
  getSettings: vi.fn(),
  updateSettings: vi.fn(),
  hasProviderSecret: vi.fn(),
  setProviderSecret: vi.fn(),
  deleteProviderSecret: vi.fn(),
}));
vi.mock("@/ipc/commands", () => ({ commands: api }));
// Los atajos tienen su propio test (ShortcutsCard.test.tsx).
vi.mock("./ShortcutsCard", () => ({ ShortcutsCard: () => null }));
vi.mock("./AssistantCard", () => ({ AssistantCard: () => null }));
vi.mock("./PrivacyCard", () => ({ PrivacyCard: () => null }));

import { useSettingsStore } from "@/stores/settings";

import { SettingsPanel } from "./SettingsPanel";

const defaults: Settings = { ui_language: "es", transcription_languages: ["es"], demo_mode: true };

beforeEach(() => {
  Object.values(api).forEach((f) => f.mockReset());
  useSettingsStore.setState({ settings: null, hasOpenAiKey: false, loading: false, error: null });
  api.getSettings.mockResolvedValue(defaults);
  api.hasProviderSecret.mockResolvedValue(false);
  api.updateSettings.mockImplementation(async (s: Settings) => s);
});

describe("SettingsPanel", () => {
  it("saves the key and clears the input", async () => {
    api.setProviderSecret.mockResolvedValue(undefined);
    render(<SettingsPanel />);
    const input = await screen.findByLabelText("API key de OpenAI");
    await userEvent.type(input, "sk-proj-abcdefghijklmnopqrst");
    await userEvent.click(screen.getByRole("button", { name: "Guardar" }));
    expect(api.setProviderSecret).toHaveBeenCalledWith("openai", "sk-proj-abcdefghijklmnopqrst");
    expect(input).toHaveValue("");
    expect(await screen.findByText("Clave guardada")).toBeInTheDocument();
  });

  it("shows backend validation errors and still clears the input", async () => {
    api.setProviderSecret.mockRejectedValue({ code: "validation", message: "no parece una API key" });
    render(<SettingsPanel />);
    const input = await screen.findByLabelText("API key de OpenAI");
    await userEvent.type(input, "mala");
    await userEvent.click(screen.getByRole("button", { name: "Guardar" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("no parece una API key");
    expect(input).toHaveValue("");
  });

  it("toggles demo mode", async () => {
    render(<SettingsPanel />);
    await userEvent.click(await screen.findByRole("switch", { name: /Modo demo/ }));
    await waitFor(() =>
      expect(api.updateSettings).toHaveBeenCalledWith({ ...defaults, demo_mode: false }),
    );
  });

  it("does not allow removing the last transcription language", async () => {
    render(<SettingsPanel />);
    expect(await screen.findByRole("switch", { name: "Español" })).toBeDisabled();
    expect(screen.getByRole("switch", { name: "Inglés" })).toBeEnabled();
  });
});
