import { Button } from "@/components/ui/button";
import { MAX_WPM, MIN_WPM, type TeleprompterAction, type TeleprompterState } from "@/ipc/types";
import { formatClock, progressPct, remainingMs } from "@/lib/teleprompter";

interface Props {
  state: TeleprompterState;
  /** Posición y cronómetro en vivo (interpolados). */
  position: number;
  elapsedMs: number;
  onAction: (action: TeleprompterAction) => void;
  /** Pide activar el modo voz (necesita consentimiento). */
  onVoice: () => void;
}

const MODES = [
  { mode: "manual", label: "Manual" },
  { mode: "timed", label: "Temporizado" },
  { mode: "voice", label: "Voz" },
] as const;

/** Confianza del seguimiento por voz en palabras. */
export function confidenceLabel(c: number | null): string {
  if (c === null) return "esperando voz";
  if (c >= 0.75) return "alta";
  if (c >= 0.45) return "media";
  return "baja";
}

export function playLabel(s: TeleprompterState): "Pausar" | "Reanudar" | "Iniciar" {
  if (s.playing) return "Pausar";
  return s.position > 0 || s.elapsed_ms > 0 ? "Reanudar" : "Iniciar";
}

/** Controles del teleprompter. Todos accesibles por teclado y con nombre accesible. */
export function TeleprompterControls({ state, position, elapsedMs, onAction, onVoice }: Props) {
  const label = playLabel(state);
  const pct = progressPct(state, position);
  const overTarget = state.target_ms !== null && elapsedMs > state.target_ms;

  return (
    <div className="flex flex-wrap items-center gap-2 text-sm" role="toolbar" aria-label="Controles del teleprompter">
      <Button size="sm" variant="outline" onClick={() => onAction({ action: "restart" })}>
        Reiniciar
      </Button>
      <Button size="sm" variant="outline" onClick={() => onAction({ action: "prev_section" })}>
        Sección anterior
      </Button>
      <Button
        size="sm"
        onClick={() =>
          onAction({ action: label === "Pausar" ? "pause" : label === "Reanudar" ? "resume" : "start" })
        }
      >
        {label}
      </Button>
      <Button size="sm" variant="outline" onClick={() => onAction({ action: "next_section" })}>
        Sección siguiente
      </Button>

      <fieldset className="flex items-center gap-1 rounded-lg border px-2 py-1">
        <legend className="sr-only">Modo</legend>
        {MODES.map(({ mode, label }) => (
          <label key={mode} className="flex items-center gap-1">
            <input
              type="radio"
              name="teleprompter-mode"
              checked={state.mode === mode}
              onChange={() => (mode === "voice" ? onVoice() : onAction({ action: "set_mode", mode }))}
            />
            {label}
          </label>
        ))}
      </fieldset>

      {state.mode === "voice" &&
        (state.listening ? (
          <>
            <span className="text-xs" role="status">
              {state.searching ? (
                "Buscando tu posición: lee una frase del guion…"
              ) : (
                <>
                  Seguimiento: <strong>{confidenceLabel(state.confidence)}</strong>
                </>
              )}
            </span>
            <Button size="sm" variant="outline" disabled={state.searching} onClick={() => onAction({ action: "resync" })}>
              Resincronizar
            </Button>
          </>
        ) : (
          <>
            <span className="text-xs" role="status">
              Micrófono detenido
            </span>
            <Button size="sm" variant="outline" onClick={onVoice}>
              Volver a escuchar
            </Button>
          </>
        ))}

      <label className="flex items-center gap-2">
        <span>Velocidad</span>
        <input
          type="range"
          min={MIN_WPM}
          max={MAX_WPM}
          step={5}
          value={state.wpm}
          aria-valuetext={`${state.wpm} palabras por minuto`}
          onChange={(e) => onAction({ action: "set_wpm", wpm: Number(e.target.value) })}
        />
        <span className="w-16 font-mono">{state.wpm} ppm</span>
      </label>

      <div className="flex min-w-48 flex-1 items-center gap-2">
        <div
          role="progressbar"
          aria-label="Progreso del guion"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={pct}
          className="h-2 flex-1 overflow-hidden rounded-full bg-muted"
        >
          <div className="h-full bg-primary" style={{ width: `${pct}%` }} />
        </div>
        <span className="font-mono text-xs" aria-label="Tiempo transcurrido">
          {formatClock(elapsedMs)}
        </span>
        <span className="font-mono text-xs text-muted-foreground" aria-label="Tiempo restante estimado">
          −{formatClock(remainingMs(state, position))}
        </span>
        {state.target_ms !== null && (
          <span
            className={overTarget ? "font-mono text-xs text-destructive" : "font-mono text-xs text-muted-foreground"}
            aria-label="Duración objetivo"
          >
            / {formatClock(state.target_ms)}
          </span>
        )}
      </div>
    </div>
  );
}
