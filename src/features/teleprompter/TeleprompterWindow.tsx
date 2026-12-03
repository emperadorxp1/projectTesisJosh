import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { CaptureIndicator } from "@/features/capture/CaptureIndicator";
import { RemoteAudioHint } from "@/features/capture/RemoteAudioHint";
import { QuestionPanel } from "@/features/hybrid/QuestionPanel";
import { useHybrid } from "@/hooks/useHybrid";
import { useAppEvents } from "@/hooks/useAppEvents";
import { commands } from "@/ipc/commands";
import { subscribeToScriptPosition } from "@/ipc/events";
import type {
  AppError,
  DisplayPrefs,
  HybridAction,
  TeleprompterAction,
  TeleprompterState,
  TeleprompterView,
} from "@/ipc/types";
import { liveElapsed, livePosition, offsetAt, wordOffsets } from "@/lib/teleprompter";
import { useAssistantStore } from "@/stores/assistant";
import { isHybridActive, useHybridStore } from "@/stores/hybrid";
import { useTeleprompterStore } from "@/stores/teleprompter";

import { DisplaySettings } from "./DisplaySettings";
import { TeleprompterControls } from "./TeleprompterControls";

const DEFAULT_PREFS: DisplayPrefs = {
  font_size: 40,
  width_pct: 80,
  line_height: 1.5,
  opacity: 1,
  theme: "dark",
  reading_line_pct: 35,
  mirror: false,
  always_on_top: false,
};

/** Teclas del teleprompter (con el foco en la ventana). Devuelve `null` si no hay acción. */
export function keyToAction(key: string): TeleprompterAction | null {
  switch (key) {
    case " ":
      return { action: "toggle" };
    case "ArrowDown":
      return { action: "step", delta: 5 };
    case "ArrowUp":
      return { action: "step", delta: -5 };
    case "ArrowRight":
      return { action: "step", delta: 1 };
    case "ArrowLeft":
      return { action: "step", delta: -1 };
    case "PageDown":
      return { action: "next_section" };
    case "PageUp":
      return { action: "prev_section" };
    case "Home":
      return { action: "restart" };
    default:
      return null;
  }
}

function isFormField(target: EventTarget | null, key: string): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.closest("input, select, textarea")) return true;
  // La barra espaciadora ya activa el botón enfocado.
  return key === " " && target.closest("button") !== null;
}

/** Ventana flotante del teleprompter. */
export function TeleprompterWindow() {
  const { view, state, syncedAt, setView, apply } = useTeleprompterStore();
  const [prefs, setPrefs] = useState<DisplayPrefs>(DEFAULT_PREFS);
  const [showSettings, setShowSettings] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [askVoice, setAskVoice] = useState(false);
  const [voiceConsent, setVoiceConsent] = useState(false);
  // Estado de la captura (indicador de micrófono activo con botón para detenerla).
  useAppEvents();
  // Exposición con preguntas: aviso, respuesta sugerida y retorno al guion.
  useHybrid(true);
  const hybrid = useHybridStore((s) => s.state);
  const answers = useAssistantStore((s) => s.items);
  // Reloj de la interfaz para el cronómetro y el progreso (el texto se anima aparte).
  const [now, setNow] = useState(() => performance.now());
  const saveTimer = useRef<number | undefined>(undefined);

  const reload = useCallback(async () => {
    try {
      setView(await commands.getTeleprompterView());
    } catch (e) {
      setError((e as AppError).message);
    }
  }, [setView]);

  // La ventana es transparente: el fondo lo pinta el contenido con la opacidad elegida.
  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    commands
      .getTeleprompterView()
      .then((v) => !cancelled && setView(v))
      .catch((e: AppError) => !cancelled && setError(e.message));
    commands
      .getTeleprompterDisplay()
      .then((p) => !cancelled && setPrefs(p))
      .catch(() => undefined);
    subscribeToScriptPosition((e) => {
      if (apply(e)) void reload();
    }).then((u) => {
      if (cancelled) u();
      else unlisten = u;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [apply, reload, setView]);

  // Refresco del cronómetro y del progreso mientras está en marcha.
  useEffect(() => {
    if (!state?.playing) return;
    const id = window.setInterval(() => setNow(performance.now()), 250);
    return () => window.clearInterval(id);
  }, [state?.playing]);

  const control = useCallback((action: TeleprompterAction) => {
    commands.teleprompterControl(action).catch((e: AppError) => setError(e.message));
  }, []);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      // El navegador interno abriría "Imprimir" (Ctrl+P / Ctrl+Shift+P): aquí no tiene sentido.
      if (e.ctrlKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        return;
      }
      if (e.ctrlKey || e.altKey || e.metaKey || isFormField(e.target, e.key)) return;
      const action = keyToAction(e.key);
      if (!action) return;
      e.preventDefault();
      control(action);
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [control]);

  const hybridAction = useCallback((action: HybridAction) => {
    commands.hybridControl(action).catch((e: AppError) => setError(e.message));
  }, []);

  const setAutoPause = useCallback((auto_pause: boolean) => {
    commands.saveHybridPrefs({ auto_pause }).catch((e: AppError) => setError(e.message));
  }, []);

  async function activateVoice() {
    setError(null);
    try {
      await commands.startVoiceMode(voiceConsent);
      setAskVoice(false);
    } catch (e) {
      setError((e as AppError).message);
    }
  }

  function changePrefs(next: DisplayPrefs) {
    setPrefs(next);
    window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      commands.saveTeleprompterDisplay(next).catch((e: AppError) => setError(e.message));
    }, 300);
  }

  const dark = prefs.theme === "dark";
  const bg = dark ? `rgba(0,0,0,${prefs.opacity})` : `rgba(255,255,255,${prefs.opacity})`;

  return (
    <div
      className={dark ? "dark flex h-screen flex-col text-white" : "flex h-screen flex-col text-black"}
      style={{ background: bg }}
    >
      <header className="grid gap-2 border-b border-current/20 p-2">
        <div className="flex items-center justify-between gap-2">
          <h1 className="truncate text-sm font-medium">{view ? view.title : "Teleprompter"}</h1>
          <CaptureIndicator />
          <Button size="sm" variant="ghost" aria-expanded={showSettings} onClick={() => setShowSettings((v) => !v)}>
            Pantalla
          </Button>
        </div>
        {state && (
          <TeleprompterControls
            state={state}
            position={livePosition(state, syncedAt, now)}
            elapsedMs={liveElapsed(state, syncedAt, now)}
            onAction={control}
            onVoice={() => {
              setVoiceConsent(false);
              setAskVoice(true);
            }}
          />
        )}
        {askVoice && (
          <div role="dialog" aria-label="Activar modo voz" className="grid gap-2 rounded-lg border border-current/30 p-3 text-sm">
            <p>
              El modo voz escucha tu micrófono y lo envía a OpenAI para transcribirlo; el texto avanza
              según lo que lees. No se guarda audio. Solo tu micrófono mueve el texto, nunca el audio
              de la reunión. Si ya hay una captura en curso, se usa esa.
            </p>
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={voiceConsent} onChange={(e) => setVoiceConsent(e.target.checked)} />
              Acepto que se capture y transcriba mi micrófono
            </label>
            <div className="flex gap-2">
              <Button size="sm" disabled={!voiceConsent} onClick={() => void activateVoice()}>
                Activar modo voz
              </Button>
              <Button size="sm" variant="ghost" onClick={() => setAskVoice(false)}>
                Cancelar
              </Button>
            </div>
          </div>
        )}
        {showSettings && <DisplaySettings prefs={prefs} onChange={changePrefs} />}
        <RemoteAudioHint className="rounded-md border border-amber-400/70 p-2 text-sm text-amber-400" />
        {error && (
          <p role="alert" className="text-sm text-red-500">
            {error}
          </p>
        )}
      </header>

      {view && state ? (
        <ScriptText view={view} state={state} syncedAt={syncedAt} prefs={prefs} onAction={control} />
      ) : (
        <p className="m-auto max-w-sm p-4 text-center opacity-80">
          No hay ningún guion abierto. Ábrelo desde la pestaña «Guion» de la ventana principal.
        </p>
      )}
      {hybrid && isHybridActive(hybrid) && (
        <QuestionPanel
          state={hybrid}
          answer={answers.find((q) => q.id === hybrid.current?.question_id)}
          onAction={hybridAction}
          onAutoPause={setAutoPause}
        />
      )}
    </div>
  );
}

interface TextProps {
  view: TeleprompterView;
  state: TeleprompterState;
  syncedAt: number;
  prefs: DisplayPrefs;
  onAction: (action: TeleprompterAction) => void;
}

/**
 * Texto con desplazamiento suave: un bucle `requestAnimationFrame` coloca la posición interpolada
 * sobre la línea de lectura. No hay re-render por fotograma: se actualiza el DOM directamente.
 */
function ScriptText({ view, state, syncedAt, prefs, onAction }: TextProps) {
  const viewport = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const offsets = useRef<number[]>([]);
  const current = useRef<HTMLElement | null>(null);
  const wheel = useRef(0);
  const lineHeight = prefs.font_size * prefs.line_height;

  const place = useCallback(() => {
    const vp = viewport.current;
    const el = content.current;
    if (!vp || !el) return;
    const pos = livePosition(state, syncedAt, performance.now());
    const y = offsetAt(offsets.current, pos);
    const readingY = (vp.clientHeight * prefs.reading_line_pct) / 100;
    el.style.transform = `translateY(${readingY - y - lineHeight / 2}px)`;
    const word = el.querySelector<HTMLElement>(`[data-index="${Math.floor(pos)}"]`);
    if (word !== current.current) {
      current.current?.removeAttribute("data-current");
      word?.setAttribute("data-current", "true");
      current.current = word;
    }
  }, [state, syncedAt, prefs.reading_line_pct, lineHeight]);

  // Medición de las líneas: al cambiar el guion, las preferencias o el tamaño de la ventana.
  useLayoutEffect(() => {
    const measure = () => {
      const spans = content.current?.querySelectorAll<HTMLElement>("[data-index]") ?? [];
      offsets.current = wordOffsets(Array.from(spans, (s) => s.offsetTop), lineHeight);
      place();
    };
    measure();
    const ro = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    if (viewport.current) ro?.observe(viewport.current);
    return () => ro?.disconnect();
  }, [view, prefs.font_size, prefs.width_pct, prefs.line_height, lineHeight, place]);

  useEffect(() => {
    let raf = 0;
    const animate = state.playing && state.mode === "timed";
    const frame = () => {
      place();
      if (animate) raf = requestAnimationFrame(frame);
    };
    frame();
    return () => cancelAnimationFrame(raf);
  }, [place, state.playing, state.mode]);

  // Palabra global en la que empieza cada sección.
  const starts = useMemo(() => {
    const out: number[] = [];
    let n = 0;
    for (const sec of view.sections) {
      out.push(n);
      n += sec.words.length;
    }
    return out;
  }, [view]);

  return (
    <div
      ref={viewport}
      role="region"
      aria-label="Texto del guion"
      tabIndex={0}
      className="relative flex-1 overflow-hidden outline-none focus-visible:ring-2"
      onWheel={(e) => {
        wheel.current += e.deltaY;
        if (Math.abs(wheel.current) >= 60) {
          onAction({ action: "step", delta: Math.sign(wheel.current) * 3 });
          wheel.current = 0;
        }
      }}
    >
      <div
        aria-hidden
        className="pointer-events-none absolute inset-x-0 z-10 border-t-2 border-amber-400/70"
        style={{ top: `${prefs.reading_line_pct}%` }}
      />
      <div style={{ transform: prefs.mirror ? "scaleX(-1)" : undefined }} className="h-full">
        <div
          ref={content}
          className={
            state.mode === "voice"
              ? "relative mx-auto transition-transform duration-500 ease-out will-change-transform [&_[data-current]]:text-amber-400"
              : "relative mx-auto will-change-transform [&_[data-current]]:text-amber-400"
          }
          style={{ width: `${prefs.width_pct}%`, fontSize: prefs.font_size, lineHeight: prefs.line_height }}
          onClick={(e) => {
            const t = (e.target as HTMLElement).closest<HTMLElement>("[data-index]");
            if (t) onAction({ action: "seek", section: Number(t.dataset.section), word: Number(t.dataset.word) });
          }}
        >
          {view.sections.map((sec, si) => (
            <section key={si} className="pb-[1em]">
              {sec.title && <h2 className="pb-[0.3em] text-[0.5em] font-semibold uppercase opacity-60">{sec.title}</h2>}
              <p>
                {sec.words.map((w, wi) => (
                  <span key={wi} data-index={starts[si] + wi} data-section={si} data-word={wi} className="cursor-pointer">
                    {w}{" "}
                  </span>
                ))}
              </p>
            </section>
          ))}
        </div>
      </div>
    </div>
  );
}
