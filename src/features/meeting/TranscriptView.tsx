import { Badge } from "@/components/ui/badge";
import type { Segment } from "@/stores/session";
import { cn } from "@/lib/utils";

const SOURCE_LABEL = { remote_audio: "Remoto", local_mic: "Tú" } as const;

function formatTime(ms: number) {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

export function TranscriptView({ segments }: { segments: Segment[] }) {
  // Orden por inicio del turno: los finales pueden llegar desordenados. Sin textos vacíos.
  const visible = segments.filter((s) => s.text.trim() !== "").sort((a, b) => a.startMs - b.startMs);
  if (visible.length === 0) {
    return <p className="text-sm text-muted-foreground">Todavía no hay transcripción.</p>;
  }
  return (
    <ol className="grid gap-2" aria-live="polite">
      {visible.map((s) => (
        <li key={s.id} className="flex items-start gap-3">
          <span className="w-10 shrink-0 pt-0.5 font-mono text-xs text-muted-foreground">
            {formatTime(s.startMs)}
          </span>
          <Badge variant={s.source === "remote_audio" ? "default" : "secondary"} className="shrink-0">
            {SOURCE_LABEL[s.source]}
          </Badge>
          <span className={cn("text-sm", !s.isFinal && "text-muted-foreground italic")}>
            {s.text}
          </span>
        </li>
      ))}
    </ol>
  );
}
