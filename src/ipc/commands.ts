// Envoltorios tipados de los comandos Tauri. React nunca accede a credenciales ni proveedores:
// solo puede guardar, consultar si existe o borrar una clave, nunca leerla.

import { invoke } from "@tauri-apps/api/core";

import type { AppError, AppInfo, AudioApp, AudioDevices, CaptureConfig, Settings } from "./types";

export type ProviderId = "openai";

/** Normaliza cualquier rechazo de `invoke` a `AppError`. */
export function toAppError(e: unknown): AppError {
  if (typeof e === "object" && e !== null && "code" in e && "message" in e) {
    const { code, message } = e as { code: unknown; message: unknown };
    return { code: String(code), message: String(message) };
  }
  if (typeof e === "string") return { code: "internal", message: e };
  if (e instanceof Error) return { code: "internal", message: e.message };
  return { code: "internal", message: "error desconocido" };
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toAppError(e);
  }
}

export const commands = {
  getAppInfo: () => call<AppInfo>("get_app_info"),
  getSettings: () => call<Settings>("get_settings"),
  updateSettings: (settings: Settings) => call<Settings>("update_settings", { settings }),
  setProviderSecret: (providerId: ProviderId, secret: string) =>
    call<void>("set_provider_secret", { providerId, secret }),
  hasProviderSecret: (providerId: ProviderId) => call<boolean>("has_provider_secret", { providerId }),
  deleteProviderSecret: (providerId: ProviderId) =>
    call<boolean>("delete_provider_secret", { providerId }),
  startDemo: () => call<string>("start_demo"),
  stopDemo: () => call<void>("stop_demo"),
  listAudioDevices: () => call<AudioDevices>("list_audio_devices"),
  listAudioApps: () => call<AudioApp[]>("list_audio_apps"),
  startSession: (config: CaptureConfig) => call<string>("start_session", { config }),
  stopSession: (sessionId: string) => call<void>("stop_session", { sessionId }),
  setCapturePaused: (sessionId: string, paused: boolean) =>
    call<void>("set_capture_paused", { sessionId, paused }),
};
