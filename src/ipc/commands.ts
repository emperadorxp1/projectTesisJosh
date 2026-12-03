// Envoltorios tipados de los comandos Tauri. React nunca accede a credenciales ni proveedores:
// solo puede guardar, consultar si existe o borrar una clave, nunca leerla.

import { invoke } from "@tauri-apps/api/core";

import type {
  AppError,
  AppInfo,
  AssistantPrefs,
  AssistantStatus,
  HybridAction,
  HybridConfig,
  HybridPrefs,
  HybridState,
  PrivacyInfo,
  AudioApp,
  AudioDevices,
  CaptureConfig,
  DisplayPrefs,
  Script,
  ScriptDraft,
  ScriptSummary,
  Settings,
  ShortcutConfig,
  ShortcutsView,
  TeleprompterAction,
  TeleprompterState,
  TeleprompterView,
} from "./types";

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
  listScripts: () => call<ScriptSummary[]>("list_scripts"),
  getScript: (id: string) => call<Script>("get_script", { id }),
  saveScript: (draft: ScriptDraft) => call<Script>("save_script", { draft }),
  deleteScript: (id: string) => call<void>("delete_script", { id }),
  openTeleprompter: (scriptId: string) => call<TeleprompterView>("open_teleprompter", { scriptId }),
  getTeleprompterView: () => call<TeleprompterView | null>("get_teleprompter_view"),
  teleprompterControl: (action: TeleprompterAction) =>
    call<TeleprompterState>("teleprompter_control", { action }),
  getTeleprompterDisplay: () => call<DisplayPrefs>("get_teleprompter_display"),
  saveTeleprompterDisplay: (prefs: DisplayPrefs) =>
    call<DisplayPrefs>("save_teleprompter_display", { prefs }),
  getShortcuts: () => call<ShortcutsView>("get_shortcuts"),
  saveShortcuts: (config: ShortcutConfig) => call<ShortcutsView>("save_shortcuts", { config }),
  /** Modo voz: requiere consentimiento explícito; captura el micrófono si no hay captura en curso. */
  startVoiceMode: (consent: boolean) => call<TeleprompterState>("start_voice_mode", { consent }),
  getAssistantStatus: () => call<AssistantStatus>("get_assistant_status"),
  getAssistantPrefs: () => call<AssistantPrefs>("get_assistant_prefs"),
  saveAssistantPrefs: (prefs: AssistantPrefs) =>
    call<AssistantPrefs>("save_assistant_prefs", { prefs }),
  openAssistant: () => call<void>("open_assistant"),
  /** Pregunta manual o intervención seleccionada. Devuelve el id de la pregunta. */
  askQuestion: (text: string) => call<number>("ask_question", { text }),
  retryAnswer: (questionId: number) => call<void>("retry_answer", { questionId }),
  cancelAnswer: (questionId: number) => call<void>("cancel_answer", { questionId }),
  clearAssistant: () => call<void>("clear_assistant"),
  /** Modo híbrido: exige consentimiento; captura micrófono y audio remoto y abre el guion. */
  startHybrid: (config: HybridConfig) => call<HybridState>("start_hybrid", { config }),
  stopHybrid: () => call<HybridState>("stop_hybrid"),
  hybridControl: (action: HybridAction) => call<HybridState>("hybrid_control", { action }),
  getHybridState: () => call<HybridState>("get_hybrid_state"),
  getHybridPrefs: () => call<HybridPrefs>("get_hybrid_prefs"),
  saveHybridPrefs: (prefs: HybridPrefs) => call<HybridPrefs>("save_hybrid_prefs", { prefs }),
  getPrivacyInfo: () => call<PrivacyInfo>("get_privacy_info"),
  /** Borra guiones, ajustes, la clave y la memoria del asistente. Exige escribir «BORRAR». */
  deleteAllData: (confirmation: string) => call<void>("delete_all_data", { confirmation }),
};
