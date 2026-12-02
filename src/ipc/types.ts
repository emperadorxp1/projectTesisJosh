// Tipos del contrato IPC. Deben coincidir con `src-tauri/src/domain` (eventos versionados, SPEC §6).

export const EVENT_SCHEMA_VERSION = 1;

export type AudioSourceKind = "local_mic" | "remote_audio";
export type SessionStatus = "starting" | "running" | "stopped";
export type Language = "es" | "en";

export interface TranscriptSegment {
  segment_id: string;
  source: AudioSourceKind;
  start_ms: number;
  end_ms: number;
  text: string;
}

export type AppEvent =
  | { type: "session_status"; payload: { status: SessionStatus; demo: boolean } }
  | { type: "transcript_partial"; payload: TranscriptSegment }
  | { type: "transcript_final"; payload: TranscriptSegment }
  | { type: "session_error"; payload: { code: string; message: string } };

export type AppEventName = AppEvent["type"];

export const APP_EVENT_NAMES: readonly AppEventName[] = [
  "session_status",
  "transcript_partial",
  "transcript_final",
  "session_error",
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
