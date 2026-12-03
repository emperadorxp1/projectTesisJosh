import { create } from "zustand";

import { commands } from "@/ipc/commands";
import type { AppError, Script, ScriptDraft, ScriptSummary } from "@/ipc/types";

export function emptyDraft(): ScriptDraft {
  return {
    id: null,
    title: "",
    language: "es",
    target_minutes: null,
    sections: [{ title: "Introducción", content: "" }],
  };
}

function toDraft(s: Script): ScriptDraft {
  return {
    id: s.id,
    title: s.title,
    language: s.language,
    target_minutes: s.target_minutes,
    sections: s.sections.map(({ title, content }) => ({ title, content })),
  };
}

interface ScriptEditorStore {
  scripts: ScriptSummary[];
  /** Borrador en edición: vive en el store para no perderse al cambiar de pestaña. */
  draft: ScriptDraft;
  dirty: boolean;
  busy: boolean;
  error: AppError | null;
  refresh: () => Promise<void>;
  newScript: () => void;
  load: (id: string) => Promise<void>;
  edit: (patch: Partial<ScriptDraft>) => void;
  editSection: (index: number, patch: Partial<ScriptDraft["sections"][number]>) => void;
  addSection: () => void;
  removeSection: (index: number) => void;
  moveSection: (index: number, delta: -1 | 1) => void;
  save: () => Promise<Script | null>;
  remove: () => Promise<void>;
}

export const initialScriptEditor = {
  scripts: [] as ScriptSummary[],
  draft: emptyDraft(),
  dirty: false,
  busy: false,
  error: null as AppError | null,
};

export const useScriptEditor = create<ScriptEditorStore>((set, get) => ({
  ...initialScriptEditor,

  refresh: async () => {
    try {
      set({ scripts: await commands.listScripts() });
    } catch (e) {
      set({ error: e as AppError });
    }
  },

  newScript: () => set({ draft: emptyDraft(), dirty: false, error: null }),

  load: async (id) => {
    set({ busy: true, error: null });
    try {
      set({ draft: toDraft(await commands.getScript(id)), dirty: false });
    } catch (e) {
      set({ error: e as AppError });
    } finally {
      set({ busy: false });
    }
  },

  edit: (patch) => set((s) => ({ draft: { ...s.draft, ...patch }, dirty: true })),

  editSection: (index, patch) =>
    set((s) => ({
      draft: {
        ...s.draft,
        sections: s.draft.sections.map((sec, i) => (i === index ? { ...sec, ...patch } : sec)),
      },
      dirty: true,
    })),

  addSection: () =>
    set((s) => ({
      draft: {
        ...s.draft,
        sections: [...s.draft.sections, { title: `Sección ${s.draft.sections.length + 1}`, content: "" }],
      },
      dirty: true,
    })),

  removeSection: (index) =>
    set((s) =>
      s.draft.sections.length <= 1
        ? s
        : { draft: { ...s.draft, sections: s.draft.sections.filter((_, i) => i !== index) }, dirty: true },
    ),

  moveSection: (index, delta) =>
    set((s) => {
      const to = index + delta;
      if (to < 0 || to >= s.draft.sections.length) return s;
      const sections = [...s.draft.sections];
      [sections[index], sections[to]] = [sections[to], sections[index]];
      return { draft: { ...s.draft, sections }, dirty: true };
    }),

  save: async () => {
    set({ busy: true, error: null });
    try {
      const script = await commands.saveScript(get().draft);
      set({ draft: toDraft(script), dirty: false });
      await get().refresh();
      return script;
    } catch (e) {
      set({ error: e as AppError });
      return null;
    } finally {
      set({ busy: false });
    }
  },

  remove: async () => {
    const id = get().draft.id;
    if (!id) return;
    set({ busy: true, error: null });
    try {
      await commands.deleteScript(id);
      set({ draft: emptyDraft(), dirty: false });
      await get().refresh();
    } catch (e) {
      set({ error: e as AppError });
    } finally {
      set({ busy: false });
    }
  },
}));
