import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { buildConfig } from "@/features/capture/CapturePanel";
import { LevelMeter } from "@/features/capture/LevelMeter";
import { RemoteAudioHint } from "@/features/capture/RemoteAudioHint";
import { useHybrid } from "@/hooks/useHybrid";
import { commands } from "@/ipc/commands";
import type { AppError, AudioApp, AudioDevices, HybridConfig, HybridPhase, ScriptSummary } from "@/ipc/types";
import { useCaptureForm } from "@/stores/captureForm";
import { isHybridActive, useHybridStore } from "@/stores/hybrid";
import { useSessionStore } from "@/stores/session";

const selectClass = "h-9 w-full rounded-md border bg-transparent px-2 text-sm disabled:opacity-60";

const PHASE: Record<HybridPhase, string> = {
  idle: "Sin iniciar",
  presenting: "Exponiendo",
  paused: "Guion en pausa",
  question_pending: "Pregunta recibida: generando respuesta",
  answering: "Respondiendo a una pregunta",
  completed: "Terminada",
};

/** Configuración de `start_hybrid`: exige guion, fuente remota y consentimiento (si no, `null`). */
export function buildHybridConfig(scriptId: string, mic: string, remote: string, consent: boolean): HybridConfig | null {
  const c = buildConfig(mic === "none" ? "default" : mic, remote, consent);
  if (!consent || !scriptId || !c.mic || !c.remote) return null;
  return { script_id: scriptId, mic: c.mic, remote: c.remote, consent };
}

/** Modo híbrido: exposición con teleprompter por voz y preguntas remotas (SPEC §5.6). */
export function HybridCard() {
  useHybrid();
  const hybrid = useHybridStore((s) => s.state);
  const { mic, remote, setMic, setRemote } = useCaptureForm();
  const [scripts, setScripts] = useState<ScriptSummary[]>([]);
  const [scriptId, setScriptId] = useState("");
  const [devices, setDevices] = useState<AudioDevices | null>(null);
  const [apps, setApps] = useState<AudioApp[]>([]);
  const [consent, setConsent] = useState(false);
  const [autoPause, setAutoPause] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const active = isHybridActive(hybrid);
  const levels = useSessionStore((s) => s.levels);

  useEffect(() => {
    let cancelled = false;
    commands
      .listScripts()
      .then((s) => {
        if (cancelled) return;
        setScripts(s);
        setScriptId((id) => id || s[0]?.id || "");
      })
      .catch((e: AppError) => !cancelled && setError(e.message));
    Promise.all([commands.listAudioDevices(), commands.listAudioApps()])
      .then(([d, a]) => {
        if (cancelled) return;
        setDevices(d);
        setApps(a);
      })
      .catch(() => undefined);
    commands
      .getHybridPrefs()
      .then((p) => !cancelled && setAutoPause(p.auto_pause))
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  const config = buildHybridConfig(scriptId, mic, remote, consent);

  async function run(action: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (e) {
      setError((e as AppError).message);
    } finally {
      setBusy(false);
    }
  }

  function changeAutoPause(on: boolean) {
    setAutoPause(on);
    void commands.saveHybridPrefs({ auto_pause: on }).catch((e: AppError) => setError(e.message));
  }

  return (
    <Card className="sm:col-span-3">
      <CardHeader>
        <CardTitle>Exposición con preguntas</CardTitle>
        <CardDescription>
          Lees tu guion en el teleprompter (sigue tu voz) y, si alguien de la reunión pregunta, aparece el aviso con
          una respuesta sugerida. Retoma el guion donde lo dejaste con Ctrl+Shift+R.
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4">
        {active && hybrid ? (
          <div className="grid gap-3">
            <p className="text-sm" role="status">
              <span className="font-medium">Estado:</span> {PHASE[hybrid.phase]}
              {hybrid.queue.length > 0 && ` · ${hybrid.queue.length} en cola`}
            </p>
            <div className="grid gap-3 sm:grid-cols-2">
              <LevelMeter label="Tu micrófono" level={levels.local_mic} />
              <LevelMeter label="Audio de la reunión" level={levels.remote_audio} />
            </div>
            <RemoteAudioHint />
            <div className="flex flex-wrap gap-2">
              <Button variant="destructive" disabled={busy} onClick={() => void run(() => commands.stopHybrid())}>
                Terminar exposición
              </Button>
            </div>
          </div>
        ) : (
          <>
            <div className="grid gap-4 sm:grid-cols-3">
              <div className="grid gap-2">
                <Label htmlFor="hybrid-script">Guion</Label>
                <select
                  id="hybrid-script"
                  className={selectClass}
                  value={scriptId}
                  onChange={(e) => setScriptId(e.target.value)}
                >
                  {scripts.length === 0 && <option value="">Crea un guion en la pestaña Guion</option>}
                  {scripts.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.title}
                    </option>
                  ))}
                </select>
              </div>
              <div className="grid gap-2">
                <Label htmlFor="hybrid-mic">Tu micrófono</Label>
                <select id="hybrid-mic" className={selectClass} value={mic === "none" ? "default" : mic} onChange={(e) => setMic(e.target.value)}>
                  <option value="default">Predeterminado del sistema</option>
                  {devices?.inputs.map((d) => (
                    <option key={d.id} value={`mic:${d.id}`}>
                      {d.name}
                    </option>
                  ))}
                </select>
              </div>
              <div className="grid gap-2">
                <Label htmlFor="hybrid-remote">Audio de la reunión</Label>
                <select id="hybrid-remote" className={selectClass} value={remote} onChange={(e) => setRemote(e.target.value)}>
                  <option value="none" disabled>
                    Elige una fuente
                  </option>
                  <optgroup label="Solo una aplicación (recomendado)">
                    {apps.map((a) => (
                      <option key={a.pid} value={`app:${a.pid}`}>
                        {a.name}
                        {a.active ? " (sonando)" : ""}
                      </option>
                    ))}
                  </optgroup>
                  <optgroup label="Todo lo que suena en una salida">
                    <option value="system:default">Salida predeterminada</option>
                    {devices?.outputs.map((d) => (
                      <option key={d.id} value={`system:${d.id}`}>
                        {d.name}
                      </option>
                    ))}
                  </optgroup>
                </select>
              </div>
            </div>
            <label className="flex items-center gap-2 text-sm">
              <input type="checkbox" checked={autoPause} onChange={(e) => changeAutoPause(e.target.checked)} />
              Pausar el guion al llegar una pregunta (desactivado por defecto)
            </label>
            <div className="flex items-start gap-2">
              <input
                id="hybrid-consent"
                type="checkbox"
                className="mt-1"
                checked={consent}
                onChange={(e) => setConsent(e.target.checked)}
              />
              <Label htmlFor="hybrid-consent" className="leading-snug font-normal">
                Tengo permiso de las personas participantes para capturar mi micrófono y el audio de la reunión y
                enviarlos a OpenAI para transcribirlos y sugerir respuestas. No se guarda audio.
              </Label>
            </div>
            <div>
              <Button disabled={!config || busy} onClick={() => config && void run(() => commands.startHybrid(config))}>
                Empezar exposición
              </Button>
            </div>
          </>
        )}
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
      </CardContent>
    </Card>
  );
}
