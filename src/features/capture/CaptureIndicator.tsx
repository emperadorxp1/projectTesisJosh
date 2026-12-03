import { Button } from "@/components/ui/button";
import { commands } from "@/ipc/commands";
import { useSessionStore } from "@/stores/session";

import { aiDegraded } from "./TranscriptionStatus";

const LABEL = {
  starting: "Iniciando captura…",
  running: "Capturando audio",
  paused: "Captura en pausa",
  reconnecting: "Reconectando dispositivo…",
} as const;

/** Indicador global y siempre visible de captura real, con una forma directa de detenerla. */
export function CaptureIndicator() {
  const { status, demo, sessionId, transcription } = useSessionStore();
  if (demo || !sessionId || status === "idle" || status === "stopped") return null;
  const capturing = status !== "paused";
  return (
    <div
      role="status"
      aria-live="assertive"
      className="flex items-center gap-3 rounded-md border border-destructive/60 bg-destructive/10 px-3 py-1.5"
    >
      <span
        aria-hidden
        className={capturing ? "size-2.5 animate-pulse rounded-full bg-destructive" : "size-2.5 rounded-full bg-muted-foreground"}
      />
      <span className="text-sm font-medium">{LABEL[status]}</span>
      {aiDegraded(transcription) && <span className="text-xs text-destructive">IA no disponible</span>}
      <Button size="sm" variant="destructive" onClick={() => void commands.stopSession(sessionId)}>
        Detener
      </Button>
    </div>
  );
}
