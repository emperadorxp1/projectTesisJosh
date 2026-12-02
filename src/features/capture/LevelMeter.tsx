import type { AudioLevel } from "@/ipc/types";
import { cn } from "@/lib/utils";

const FLOOR_DB = -60;

/** Posición 0–1 de un nivel en dBFS sobre una escala de -60 a 0 dB. */
export function levelToFraction(dbfs: number): number {
  return Math.min(1, Math.max(0, (dbfs - FLOOR_DB) / -FLOOR_DB));
}

export function LevelMeter({ label, level }: { label: string; level?: AudioLevel }) {
  const fraction = level ? levelToFraction(level.rms_dbfs) : 0;
  const peak = level ? levelToFraction(level.peak_dbfs) : 0;
  return (
    <div className="grid gap-1">
      <div className="flex items-baseline justify-between text-sm">
        <span>{label}</span>
        <span className="font-mono text-xs text-muted-foreground">
          {level ? `${level.rms_dbfs.toFixed(0)} dB${level.silent ? " · silencio" : ""}` : "—"}
        </span>
      </div>
      <div
        role="meter"
        aria-label={`Nivel de ${label}`}
        aria-valuemin={FLOOR_DB}
        aria-valuemax={0}
        aria-valuenow={level ? Math.round(level.rms_dbfs) : FLOOR_DB}
        className="relative h-2 overflow-hidden rounded-full bg-muted"
      >
        <div
          className={cn(
            "h-full rounded-full transition-[width] duration-100",
            fraction > 0.9 ? "bg-destructive" : "bg-primary",
          )}
          style={{ width: `${fraction * 100}%` }}
        />
        <div className="absolute top-0 h-full w-0.5 bg-foreground/40" style={{ left: `${peak * 100}%` }} />
      </div>
      {level && (level.dropped_samples > 0 || level.queue_fill > 0.5) && (
        <p className="text-xs text-destructive">
          Cola al {Math.round(level.queue_fill * 100)} % · {level.dropped_samples} muestras descartadas
        </p>
      )}
    </div>
  );
}
