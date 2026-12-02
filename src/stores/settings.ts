import { create } from "zustand";

import { commands } from "@/ipc/commands";
import type { AppError, Settings } from "@/ipc/types";

interface SettingsStore {
  settings: Settings | null;
  hasOpenAiKey: boolean;
  loading: boolean;
  error: AppError | null;
  load: () => Promise<void>;
  save: (patch: Partial<Settings>) => Promise<void>;
  setOpenAiKey: (secret: string) => Promise<boolean>;
  deleteOpenAiKey: () => Promise<void>;
}

export const useSettingsStore = create<SettingsStore>((set, get) => ({
  settings: null,
  hasOpenAiKey: false,
  loading: false,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const [settings, hasOpenAiKey] = await Promise.all([
        commands.getSettings(),
        commands.hasProviderSecret("openai"),
      ]);
      set({ settings, hasOpenAiKey });
    } catch (e) {
      set({ error: e as AppError });
    } finally {
      set({ loading: false });
    }
  },

  save: async (patch) => {
    const current = get().settings;
    if (!current) return;
    try {
      const settings = await commands.updateSettings({ ...current, ...patch });
      set({ settings, error: null });
    } catch (e) {
      set({ error: e as AppError });
    }
  },

  setOpenAiKey: async (secret) => {
    try {
      await commands.setProviderSecret("openai", secret);
      set({ hasOpenAiKey: true, error: null });
      return true;
    } catch (e) {
      set({ error: e as AppError });
      return false;
    }
  },

  deleteOpenAiKey: async () => {
    try {
      await commands.deleteProviderSecret("openai");
      set({ hasOpenAiKey: false, error: null });
    } catch (e) {
      set({ error: e as AppError });
    }
  },
}));
