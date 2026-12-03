import { useCallback, useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { commands } from "@/ipc/commands";
import type { AppError, AudioApp, AudioDevices, CaptureConfig } from "@/ipc/types";
import { useCaptureForm } from "@/stores/captureForm";
import { useSessionStore } from "@/stores/session";

import { TranscriptView } from "@/features/meeting/TranscriptView";

import { LevelMeter } from "./LevelMeter";
import { RemoteAudioHint } from "./RemoteAudioHint";
import { TranscriptionStatusList } from "./TranscriptionStatus";

const LIVE = ["starting", "running", "paused", "reconnecting"];
const selectClass = "h-9 w-full rounded-md border bg-transparent px-2 text-sm disabled:opacity-60";

/** Traduce las opciones elegidas a la configuración de `start_session`. */
export function buildConfig(
  mic: string,
  remote: string,
  consent: boolean,
  transcribe: CaptureConfig["transcribe"] = { mic: true, remote: true },
): CaptureConfig {
  const micTarget =
    mic === "none" ? null : { device_id: mic === "default" ? null : mic.replace(/^mic:/, "") };
  let remoteTarget: CaptureConfig["remote"] = null;
  if (remote === "system:default") remoteTarget = { kind: "system", device_id: null };
  else if (remote.startsWith("system:")) remoteTarget = { kind: "system", device_id: remote.slice(7) };
  else if (remote.startsWith("app:")) remoteTarget = { kind: "process", pid: Number(remote.slice(4)) };
  return { mic: micTarget, remote: remoteTarget, consent, transcribe };
}

export function CapturePanel() {
  const { status, demo, levels, lastError, sessionId, segments, transcription } = useSessionStore();
  const [devices, setDevices] = useState<AudioDevices | null>(null);
  const [apps, setApps] = useState<AudioApp[]>([]);
  const { mic, remote, consent, transcribeMic, transcribeRemote, setMic, setRemote, setConsent, setTranscribe } =
    useCaptureForm();
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState(false);

  const live = !demo && sessionId !== null && LIVE.includes(status);

  const refresh = useCallback(async () => {
    try {
      const [d, a] = await Promise.all([commands.listAudioDevices(), commands.listAudioApps()]);
      setDevices(d);
      setApps(a);
    } catch (e) {
      setError(e as AppError);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    Promise.all([commands.listAudioDevices(), commands.listAudioApps()])
      .then(([d, a]) => {
        if (cancelled) return;
        setDevices(d);
        setApps(a);
      })
      .catch((e: unknown) => {
        if (!cancelled) setError(e as AppError);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  async function run(action: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(e as AppError);
    } finally {
      setBusy(false);
    }
  }

  const config = buildConfig(mic, remote, consent, { mic: transcribeMic, remote: transcribeRemote });
  const hasSource = config.mic !== null || config.remote !== null;

  return (
    <Card>
      <CardHeader>
        <CardTitle>Captura de audio</CardTitle>
        <CardDescription>
          Captura tu micrófono y el audio de la reunión por separado. El audio no se guarda en disco.
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-5">
        <div className="grid gap-4 sm:grid-cols-2">
          <div className="grid gap-2">
            <Label htmlFor="mic-select">Tu micrófono</Label>
            <select id="mic-select" className={selectClass} value={mic} disabled={live} onChange={(e) => setMic(e.target.value)}>
              <option value="none">No capturar</option>
              <option value="default">Predeterminado del sistema</option>
              {devices?.inputs.map((d) => (
                <option key={d.id} value={`mic:${d.id}`}>
                  {d.name}
                </option>
              ))}
            </select>
          </div>
          <div className="grid gap-2">
            <Label htmlFor="remote-select">Audio de la reunión</Label>
            <select id="remote-select" className={selectClass} value={remote} disabled={live} onChange={(e) => setRemote(e.target.value)}>
              <option value="none">No capturar</option>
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

        {remote.startsWith("system:") && (
          <p className="rounded-md border p-3 text-sm text-muted-foreground">
            Capturar una salida completa incluye notificaciones y cualquier otro sonido del equipo. Si
            puedes, elige solo la aplicación de la reunión y usa auriculares para evitar eco.
          </p>
        )}

        <fieldset className="grid gap-2" disabled={live}>
          <legend className="text-sm font-medium">Transcribir en tiempo real</legend>
          <div className="flex flex-wrap gap-x-6 gap-y-2 text-sm">
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={transcribeMic}
                onChange={(e) => setTranscribe({ transcribeMic: e.target.checked })}
              />
              Tu voz
            </label>
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={transcribeRemote}
                onChange={(e) => setTranscribe({ transcribeRemote: e.target.checked })}
              />
              La reunión
            </label>
          </div>
          <p className="text-xs text-muted-foreground">
            Usa OpenAI (≈ 0,017 $ por minuto de voz y fuente). Solo se envían los tramos con voz; el modo demo
            de Ajustes lo desactiva.
          </p>
        </fieldset>

        <div className="flex items-start gap-2">
          <input
            id="consent"
            type="checkbox"
            className="mt-1"
            checked={consent}
            disabled={live}
            onChange={(e) => setConsent(e.target.checked)}
          />
          <Label htmlFor="consent" className="leading-snug font-normal">
            Tengo permiso de las personas participantes para capturar y procesar este audio.
          </Label>
        </div>

        <div className="flex flex-wrap gap-2">
          {!live ? (
            <>
              <Button disabled={!consent || !hasSource || busy} onClick={() => void run(() => commands.startSession(config))}>
                Iniciar captura
              </Button>
              <Button variant="outline" disabled={busy} onClick={() => void refresh()}>
                Actualizar lista
              </Button>
            </>
          ) : (
            <>
              <Button
                variant="outline"
                disabled={busy || status === "starting"}
                onClick={() => void run(() => commands.setCapturePaused(sessionId!, status !== "paused"))}
              >
                {status === "paused" ? "Reanudar" : "Pausar"}
              </Button>
              <Button variant="destructive" disabled={busy} onClick={() => void run(() => commands.stopSession(sessionId!))}>
                Detener
              </Button>
            </>
          )}
        </div>

        {(error || (!demo && lastError)) && (
          <p role="alert" className="text-sm text-destructive">
            {error?.message ?? lastError}
          </p>
        )}

        {live && status !== "paused" && (
          <div className="grid gap-4">
            {config.mic && <LevelMeter label="Tu micrófono" level={levels.local_mic} />}
            {config.remote && <LevelMeter label="Audio de la reunión" level={levels.remote_audio} />}
            <RemoteAudioHint />
          </div>
        )}

        {!demo && (live || segments.length > 0) && (
          <section className="grid gap-3 border-t pt-4" aria-label="Transcripción">
            <h3 className="text-sm font-medium">Transcripción</h3>
            <TranscriptionStatusList statuses={transcription} />
            <TranscriptView segments={segments} />
          </section>
        )}
      </CardContent>
    </Card>
  );
}
