import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ShortcutConfig, ShortcutsView } from "@/ipc/types";

const api = vi.hoisted(() => ({ getShortcuts: vi.fn(), saveShortcuts: vi.fn() }));
vi.mock("@/ipc/commands", () => ({ commands: api }));

import { ShortcutsCard } from "./ShortcutsCard";

const config: ShortcutConfig = {
  enabled: true,
  bindings: [
    { action: "show", accelerator: "ctrl+shift+KeyT" },
    { action: "toggle", accelerator: "ctrl+shift+KeyP" },
  ],
};
const view: ShortcutsView = {
  config,
  status: [
    {
      action: "show",
      accelerator: "ctrl+shift+KeyT",
      state: "error",
      message: "ocupado",
      conflicts: ["Teams: fijar una ventana encima"],
    },
    { action: "toggle", accelerator: "ctrl+shift+KeyP", state: "waiting", message: null, conflicts: [] },
  ],
};

beforeEach(() => {
  api.getShortcuts.mockReset().mockResolvedValue(view);
  api.saveShortcuts.mockReset().mockImplementation(async (c: ShortcutConfig) => ({ config: c, status: [] }));
});

describe("ShortcutsCard", () => {
  it("shows status, explains conflicts and saves edits", async () => {
    render(<ShortcutsCard />);
    const user = userEvent.setup();
    const input = await screen.findByLabelText("Mostrar u ocultar el teleprompter");
    expect(screen.getByText("No disponible")).toBeInTheDocument();
    expect(screen.getByText("Con el teleprompter abierto")).toBeInTheDocument();
    expect(screen.getByText(/ocupado por otra aplicación/)).toBeInTheDocument();
    expect(screen.getByText(/También lo usa Teams: fijar una ventana encima/)).toBeInTheDocument();
    expect(screen.getAllByText(/También lo usa/)).toHaveLength(1);

    await user.clear(input);
    await user.type(input, "ctrl+alt+KeyT");
    await user.click(screen.getByRole("button", { name: "Guardar atajos" }));
    expect(api.saveShortcuts).toHaveBeenCalledWith({
      enabled: true,
      bindings: [
        { action: "show", accelerator: "ctrl+alt+KeyT" },
        { action: "toggle", accelerator: "ctrl+shift+KeyP" },
      ],
    });
    expect(await screen.findByText("Guardado.")).toBeInTheDocument();
  });

  it("the switch disables all shortcuts", async () => {
    render(<ShortcutsCard />);
    await userEvent.click(await screen.findByRole("switch", { name: "Atajos activados" }));
    expect(api.saveShortcuts).toHaveBeenCalledWith({ ...config, enabled: false });
  });
});
