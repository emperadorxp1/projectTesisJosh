// Tipos del contrato IPC. Deben coincidir con `src-tauri/src/domain` (eventos versionados, SPEC §6).

export const EVENT_SCHEMA_VERSION = 1;

export type AudioSourceKind = "local_mic" | "remote_audio";
export type SessionStatus = "starting" | "running" | "paused" | "reconnecting" | "stopped";
export type Language = "es" | "en";

export interface TranscriptSegment {
  segment_id: string;
  source: AudioSourceKind;
  start_ms: number;
  end_ms: number;
  text: string;
}

/** Estado de la transcripción de una fuente. La captura sigue aunque la IA no esté disponible. */
export type TranscriptionState = "disabled" | "connecting" | "connected" | "reconnecting" | "unavailable";

export interface TranscriptionStatus {
  source: AudioSourceKind;
  state: TranscriptionState;
  message: string | null;
}

export type AppEvent =
  | { type: "session_status"; payload: { status: SessionStatus; demo: boolean } }
  | { type: "transcript_partial"; payload: TranscriptSegment }
  | { type: "transcript_final"; payload: TranscriptSegment }
  | { type: "session_error"; payload: { code: string; message: string } }
  | { type: "audio_level"; payload: AudioLevel }
  | { type: "transcription_status"; payload: TranscriptionStatus };

export type AppEventName = AppEvent["type"];

export const APP_EVENT_NAMES: readonly AppEventName[] = [
  "session_status",
  "transcript_partial",
  "transcript_final",
  "session_error",
  "audio_level",
  "transcription_status",
];

export type EventEnvelope = {
  schema_version: number;
  session_id: string;
  sequence: number;
} & AppEvent;

export interface Settings {
  ui_language: Language;
  transcription_languages: Language[];
  demo_mode: boolean;
}

export interface AppInfo {
  version: string;
  event_schema_version: number;
}

export interface AppError {
  code: string;
  message: string;
}

/** Nivel de una fuente (~10 por segundo). Nunca contiene audio. */
export interface AudioLevel {
  source: AudioSourceKind;
  rms_dbfs: number;
  peak_dbfs: number;
  silent: boolean;
  /** Ocupación máxima de la cola en la ventana (0–1). */
  queue_fill: number;
  dropped_samples: number;
}

export interface DeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
}

export interface AudioDevices {
  inputs: DeviceInfo[];
  outputs: DeviceInfo[];
}

export interface AudioApp {
  pid: number;
  name: string;
  active: boolean;
}

export type RemoteTarget =
  | { kind: "system"; device_id: string | null }
  | { kind: "process"; pid: number };

export interface CaptureConfig {
  mic: { device_id: string | null } | null;
  remote: RemoteTarget | null;
  consent: boolean;
  /** Qué fuentes se transcriben. */
  transcribe: { mic: boolean; remote: boolean };
}
