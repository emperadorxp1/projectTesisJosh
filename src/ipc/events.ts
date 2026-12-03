import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import {
  APP_EVENT_NAMES,
  ASSISTANT_EVENT_NAMES,
  type AssistantEnvelope,
  HYBRID_EVENT,
  type HybridEnvelope,
  SCRIPT_POSITION_EVENT,
  type EventEnvelope,
  type ScriptPositionEnvelope,
} from "./types";

/** Se suscribe a todos los eventos de sesión. Devuelve una función para cancelar la suscripción. */
export async function subscribeToAppEvents(
  handler: (envelope: EventEnvelope) => void,
): Promise<UnlistenFn> {
  const unlisteners = await Promise.all(
    APP_EVENT_NAMES.map((name) => listen<EventEnvelope>(name, (e) => handler(e.payload))),
  );
  return () => unlisteners.forEach((u) => u());
}

/** Cambios de posición del teleprompter (los recibe cualquier ventana). */
export function subscribeToScriptPosition(
  handler: (envelope: ScriptPositionEnvelope) => void,
): Promise<UnlistenFn> {
  return listen<ScriptPositionEnvelope>(SCRIPT_POSITION_EVENT, (e) => handler(e.payload));
}

/** Preguntas detectadas y respuestas en streaming del asistente. */
export async function subscribeToAssistantEvents(
  handler: (envelope: AssistantEnvelope) => void,
): Promise<UnlistenFn> {
  const unlisteners = await Promise.all(
    ASSISTANT_EVENT_NAMES.map((name) => listen<AssistantEnvelope>(name, (e) => handler(e.payload))),
  );
  return () => unlisteners.forEach((u) => u());
}

/** Estado de la exposición con preguntas (modo híbrido). */
export function subscribeToHybrid(handler: (envelope: HybridEnvelope) => void): Promise<UnlistenFn> {
  return listen<HybridEnvelope>(HYBRID_EVENT, (e) => handler(e.payload));
}
