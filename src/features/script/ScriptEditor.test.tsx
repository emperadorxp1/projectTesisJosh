import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Script, ScriptDraft } from "@/ipc/types";
import { initialScriptEditor, useScriptEditor } from "@/stores/scriptEditor";

const api = vi.hoisted(() => ({
  listScripts: vi.fn(),
  getScript: vi.fn(),
  saveScript: vi.fn(),
  deleteScript: vi.fn(),
  openTeleprompter: vi.fn(),
}));
vi.mock("@/ipc/commands", () => ({ commands: api }));

import { ScriptEditor } from "./ScriptEditor";

function saved(d: ScriptDraft, revision = 1): Script {
  return {
    id: d.id ?? "new-id",
    title: d.title.trim(),
    language: d.language,
    target_minutes: d.target_minutes,
    revision,
    sections: d.sections.map((s, i) => ({ id: `sec${i}`, ...s })),
  };
}

beforeEach(() => {
  Object.values(api).forEach((f) => f.mockReset());
  useScriptEditor.setState({ ...initialScriptEditor, draft: { ...initialScriptEditor.draft } });
  api.listScripts.mockResolvedValue([]);
  api.saveScript.mockImplementation(async (d: ScriptDraft) => saved(d));
  api.openTeleprompter.mockResolvedValue({});
  api.deleteScript.mockResolvedValue(undefined);
});

describe("ScriptEditor", () => {
  it("edits sections, reorders them and saves the draft", async () => {
    render(<ScriptEditor />);
    const user = userEvent.setup();
    const save = screen.getByRole("button", { name: "Guardar" });
    expect(save).toBeDisabled(); // sin título

    await user.type(screen.getByLabelText("Título"), "Defensa");
    await user.type(screen.getByLabelText("Duración objetivo (min)"), "20");
    await user.type(screen.getByLabelText("Texto de la sección 1"), "Buenos días a todos");
    await user.click(screen.getByRole("button", { name: "Añadir sección" }));
    await user.type(screen.getByLabelText("Texto de la sección 2"), "Gracias");
    expect(screen.getByText(/5 palabras/)).toBeInTheDocument();
    expect(screen.getByText("Sin guardar")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Subir sección 2" }));
    expect(screen.getByLabelText("Sección 1")).toHaveValue("Sección 2");
    expect(screen.getByRole("button", { name: "Subir sección 1" })).toBeDisabled();

    await user.click(save);
    expect(api.saveScript).toHaveBeenCalledWith({
      id: null,
      title: "Defensa",
      language: "es",
      target_minutes: 20,
      sections: [
        { title: "Sección 2", content: "Gracias" },
        { title: "Introducción", content: "Buenos días a todos" },
      ],
    });
    await waitFor(() => expect(screen.queryByText("Sin guardar")).not.toBeInTheDocument());
    expect(api.listScripts).toHaveBeenCalledTimes(2);
  });

  it("saves pending changes before opening the teleprompter", async () => {
    render(<ScriptEditor />);
    const user = userEvent.setup();
    await user.type(screen.getByLabelText("Título"), "Charla");
    await user.click(screen.getByRole("button", { name: "Abrir teleprompter" }));
    await waitFor(() => expect(api.openTeleprompter).toHaveBeenCalledWith("new-id"));
    expect(api.saveScript).toHaveBeenCalledTimes(1);
  });

  it("shows backend validation errors and does not open", async () => {
    api.saveScript.mockRejectedValue({ code: "validation", message: "el guion es demasiado largo" });
    render(<ScriptEditor />);
    const user = userEvent.setup();
    await user.type(screen.getByLabelText("Título"), "X");
    await user.click(screen.getByRole("button", { name: "Abrir teleprompter" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("el guion es demasiado largo");
    expect(api.openTeleprompter).not.toHaveBeenCalled();
  });

  it("loads a saved script and deletes it with confirmation", async () => {
    api.listScripts.mockResolvedValue([
      { id: "s1", title: "Guardado", revision: 3, updated_at: "", sections: 1, words: 2 },
    ]);
    api.getScript.mockResolvedValue(
      saved({ id: "s1", title: "Guardado", language: "en", target_minutes: null, sections: [{ title: "A", content: "Hi there" }] }, 3),
    );
    render(<ScriptEditor />);
    const user = userEvent.setup();
    const nav = screen.getByRole("navigation", { name: "Guiones guardados" });
    await user.click(await within(nav).findByRole("button", { name: /Guardado/ }));
    await waitFor(() => expect(screen.getByLabelText("Título")).toHaveValue("Guardado"));
    expect(screen.getByLabelText("Idioma")).toHaveValue("en");

    await user.click(screen.getByRole("button", { name: "Eliminar guion" }));
    expect(api.deleteScript).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Confirmar eliminación" }));
    await waitFor(() => expect(api.deleteScript).toHaveBeenCalledWith("s1"));
    await waitFor(() => expect(screen.getByLabelText("Título")).toHaveValue(""));
  });
});
