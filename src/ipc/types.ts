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

// ---- Teleprompter y guiones (fase 4) ----

export type TeleprompterMode = "manual" | "timed" | "voice";

/** Estado canónico del teleprompter (Rust). Con `playing` en modo temporizado, la interfaz
 * interpola la posición con su reloj monotónico a partir de `position`. */
export interface TeleprompterState {
  script_id: string;
  revision: number;
  mode: TeleprompterMode;
  wpm: number;
  playing: boolean;
  section: number;
  word: number;
  position: number;
  total_words: number;
  elapsed_ms: number;
  remaining_ms: number;
  target_ms: number | null;
  confidence: number | null;
  /** Modo voz: hay una captura en marcha que puede mover el cursor. */
  listening: boolean;
  /** Modo voz: buscando la posición en todo el guion. */
  searching: boolean;
}

export type TeleprompterAction =
  | { action: "start" }
  | { action: "pause" }
  | { action: "resume" }
  | { action: "toggle" }
  | { action: "restart" }
  | { action: "next_section" }
  | { action: "prev_section" }
  | { action: "step"; delta: number }
  | { action: "seek"; section: number; word: number }
  | { action: "set_mode"; mode: TeleprompterMode }
  | { action: "set_wpm"; wpm: number }
  | { action: "resync" };

export const MIN_WPM = 80;
export const MAX_WPM = 220;
export const DEFAULT_WPM = 140;

export interface SectionDraft {
  title: string;
  content: string;
}

export interface ScriptDraft {
  id: string | null;
  title: string;
  language: Language;
  target_minutes: number | null;
  sections: SectionDraft[];
}

export interface Script {
  id: string;
  title: string;
  language: Language;
  target_minutes: number | null;
  revision: number;
  sections: { id: string; title: string; content: string }[];
}

export interface ScriptSummary {
  id: string;
  title: string;
  revision: number;
  updated_at: string;
  sections: number;
  words: number;
}

/** Guion abierto en el teleprompter: palabras por sección, tokenizadas en Rust. */
export interface TeleprompterView {
  script_id: string;
  title: string;
  revision: number;
  sections: { title: string; words: string[] }[];
  state: TeleprompterState;
}

export interface DisplayPrefs {
  font_size: number;
  width_pct: number;
  line_height: number;
  opacity: number;
  theme: "dark" | "light";
  reading_line_pct: number;
  mirror: boolean;
  always_on_top: boolean;
}

export type ShortcutAction =
  | "show"
  | "toggle"
  | "next_section"
  | "prev_section"
  | "resume"
  | "show_assistant";

export interface ShortcutBinding {
  action: ShortcutAction;
  accelerator: string;
}

export interface ShortcutConfig {
  enabled: boolean;
  bindings: ShortcutBinding[];
}

export interface ShortcutStatus {
  action: ShortcutAction;
  accelerator: string;
  state: "active" | "disabled" | "waiting" | "error";
  message: string | null;
  /** Usos conocidos de la combinación en Zoom o Teams. */
  conflicts: string[];
}

export interface ShortcutsView {
  config: ShortcutConfig;
  status: ShortcutStatus[];
}

export const SCRIPT_POSITION_EVENT = "script_position_changed";

export interface ScriptPositionEnvelope {
  schema_version: number;
  session_id: string;
  sequence: number;
  type: typeof SCRIPT_POSITION_EVENT;
  payload: TeleprompterState;
}

// ---- Asistente de preguntas (fase 6) ----

export type QuestionOrigin = "auto" | "manual";
export type AnswerBasis = "conversation" | "general" | "mixed" | "unknown";
export type AnswerStatus = "completed" | "cancelled" | "failed";

export interface DetectedQuestion {
  question_id: number;
  text: string;
  source: AudioSourceKind | null;
  origin: QuestionOrigin;
  confidence: number | null;
  category: string | null;
}

export interface AnswerDelta {
  question_id: number;
  delta: string;
}

export interface AnswerCompleted {
  question_id: number;
  status: AnswerStatus;
  text: string;
  basis: AnswerBasis;
  message: string | null;
}

export type AssistantEvent =
  | { type: "question_detected"; payload: DetectedQuestion }
  | { type: "answer_delta"; payload: AnswerDelta }
  | { type: "answer_completed"; payload: AnswerCompleted };

export const ASSISTANT_EVENT_NAMES: readonly AssistantEvent["type"][] = [
  "question_detected",
  "answer_delta",
  "answer_completed",
];

export type AssistantEnvelope = {
  schema_version: number;
  session_id: string;
  sequence: number;
} & AssistantEvent;

export interface AssistantPrefs {
  auto_detect: boolean;
  include_mic: boolean;
  classify_model: string;
  answer_model: string;
  reasoning_effort: "" | "none" | "minimal" | "low" | "medium" | "high";
  answer_language: "auto" | Language;
  min_confidence: number;
}

export interface AssistantStatus {
  available: boolean;
  reason: string | null;
}

// ---- Modo híbrido (fase 7) ----

export type HybridPhase = "idle" | "presenting" | "paused" | "question_pending" | "answering" | "completed";

export interface HybridQuestion {
  question_id: number;
  text: string;
  status: "pending" | "answering" | "answered" | "failed";
  message: string | null;
}

export interface HybridState {
  phase: HybridPhase;
  /** Pregunta mostrada en el teleprompter. */
  current: HybridQuestion | null;
  /** Preguntas posteriores (cola acotada). */
  queue: HybridQuestion[];
  /** Descartadas por cola llena. */
  dropped: number;
  auto_pause: boolean;
  paused_by_question: boolean;
}

export interface HybridPrefs {
  auto_pause: boolean;
}

export interface HybridConfig {
  script_id: string;
  mic: { device_id: string | null };
  remote: RemoteTarget;
  consent: boolean;
}

export type HybridAction =
  | { action: "resume" }
  | { action: "dismiss"; question_id: number }
  | { action: "answer_next" }
  | { action: "retry" };

export const HYBRID_EVENT = "hybrid_state_changed";

export interface HybridEnvelope {
  schema_version: number;
  session_id: string;
  sequence: number;
  type: typeof HYBRID_EVENT;
  payload: HybridState;
}

export const HYBRID_ACTIVE: readonly HybridPhase[] = ["presenting", "paused", "question_pending", "answering"];

// ---- Privacidad (fase 8) ----

export interface PrivacyInfo {
  provider: string;
  transcription_model: string;
  classify_model: string;
  answer_model: string;
  demo_mode: boolean;
  has_key: boolean;
  paths: { database: string; log_file: string | null };
}

/** Texto que hay que escribir para confirmar «Borrar todos mis datos». */
export const DELETE_CONFIRMATION = "BORRAR";
