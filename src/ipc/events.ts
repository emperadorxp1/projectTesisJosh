import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import {
  APP_EVENT_NAMES,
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
