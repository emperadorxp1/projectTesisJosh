import { Badge } from "@/components/ui/badge";
import type { AudioSourceKind, TranscriptionState, TranscriptionStatus } from "@/ipc/types";

const STATE_LABEL: Record<TranscriptionState, string> = {
  disabled: "Sin transcripción",
  connecting: "Conectando…",
  connected: "Transcribiendo",
  reconnecting: "Reconectando…",
  unavailable: "IA no disponible",
};

const SOURCE_LABEL: Record<AudioSourceKind, string> = {
  local_mic: "Tu micrófono",
  remote_audio: "Audio de la reunión",
};

type Statuses = Partial<Record<AudioSourceKind, TranscriptionStatus>>;

/** La IA está caída o reconectando en alguna fuente (la captura sigue funcionando). */
export function aiDegraded(statuses: Statuses): boolean {
  return Object.values(statuses).some((s) => s?.state === "unavailable" || s?.state === "reconnecting");
}

export function TranscriptionStatusList({ statuses }: { statuses: Statuses }) {
  const items = (["local_mic", "remote_audio"] as const).flatMap((k) => (statuses[k] ? [statuses[k]] : []));
  if (items.length === 0) return null;
  return (
    <ul className="grid gap-1" aria-label="Estado de la transcripción">
      {items.map((s) => (
        <li key={s.source} className="flex flex-wrap items-center gap-2 text-sm">
          <span className="w-40 shrink-0">{SOURCE_LABEL[s.source]}</span>
          <Badge
            variant={
              s.state === "unavailable" ? "destructive" : s.state === "connected" ? "default" : "secondary"
            }
          >
            {STATE_LABEL[s.state]}
          </Badge>
          {s.message && <span className="text-xs text-muted-foreground">{s.message}</span>}
        </li>
      ))}
    </ul>
  );
}
