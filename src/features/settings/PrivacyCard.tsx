import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { commands } from "@/ipc/commands";
import { type AppError, DELETE_CONFIRMATION, type PrivacyInfo } from "@/ipc/types";

/** Qué datos salen al proveedor, cuáles se guardan en el equipo y cómo borrarlos (SPEC §7). */
export function PrivacyCard({ onDeleted }: { onDeleted?: () => void }) {
  const [info, setInfo] = useState<PrivacyInfo | null>(null);
  const [asking, setAsking] = useState(false);
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    commands
      .getPrivacyInfo()
      .then((i) => !cancelled && setInfo(i))
      .catch((e: AppError) => !cancelled && setError(e.message));
    return () => {
      cancelled = true;
    };
  }, []);

  async function deleteAll() {
    setBusy(true);
    setError(null);
    try {
      await commands.deleteAllData(typed);
      setAsking(false);
      setTyped("");
      setMessage("Se borraron tus guiones, ajustes, la clave de OpenAI y la memoria del asistente.");
      setInfo(await commands.getPrivacyInfo());
      onDeleted?.();
    } catch (e) {
      setError((e as AppError).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Privacidad y datos</CardTitle>
        <CardDescription>
          Qué se envía al proveedor externo, qué se guarda en este equipo y cómo borrarlo.
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4 text-sm">
        <section className="grid gap-1" aria-label="Datos enviados al proveedor">
          <h3 className="font-medium">Se envía a {info?.provider ?? "OpenAI"}</h3>
          {info?.demo_mode && (
            <p className="text-muted-foreground">El modo demo está activado: ahora mismo no se envía nada.</p>
          )}
          <ul className="list-disc space-y-1 pl-5">
            <li>
              Los tramos de audio con voz de las fuentes que transcribes, para convertirlos en texto (
              <code>{info?.transcription_model ?? "…"}</code>). Los silencios no se envían.
            </li>
            <li>
              El texto de la conversación reciente, para detectar preguntas, resumir el contexto (
              <code>{info?.classify_model ?? "…"}</code>) y sugerir respuestas (<code>{info?.answer_model ?? "…"}</code>).
              Se pide que OpenAI no lo almacene (<code>store: false</code>).
            </li>
          </ul>
          <p className="text-muted-foreground">
            Antes de tratar información sensible, revisa la política de retención de datos de OpenAI.
          </p>
        </section>

        <section className="grid gap-1" aria-label="Datos guardados en este equipo">
          <h3 className="font-medium">Se guarda en este equipo</h3>
          <ul className="list-disc space-y-1 pl-5">
            <li>
              Guiones, ajustes y la posición de lectura: <code className="break-all">{info?.paths.database ?? "…"}</code>
            </li>
            <li>La clave de OpenAI: en el Administrador de credenciales de Windows (nunca en archivos).</li>
            <li>
              Registro técnico con métricas, sin contenido de la reunión:{" "}
              <code className="break-all">{info?.paths.log_file ?? "solo en consola"}</code>
            </li>
          </ul>
          <h3 className="pt-2 font-medium">No se guarda nunca</h3>
          <p>El audio, las transcripciones, las preguntas ni las respuestas: viven en memoria y se pierden al cerrar.</p>
        </section>

        <section className="grid gap-2 border-t pt-4" aria-label="Borrar datos">
          {!asking ? (
            <div>
              <Button variant="destructive" onClick={() => setAsking(true)}>
                Borrar todos mis datos
              </Button>
            </div>
          ) : (
            <div className="grid gap-2 rounded-md border border-destructive/60 p-3">
              <p>
                Se detendrá cualquier captura y se borrarán todos tus guiones, los ajustes, la clave de OpenAI y la memoria
                del asistente. No se puede deshacer.
              </p>
              <Label htmlFor="delete-confirm">Escribe {DELETE_CONFIRMATION} para confirmar</Label>
              <Input id="delete-confirm" value={typed} autoComplete="off" onChange={(e) => setTyped(e.target.value)} />
              <div className="flex gap-2">
                <Button
                  variant="destructive"
                  disabled={busy || typed.trim() !== DELETE_CONFIRMATION}
                  onClick={() => void deleteAll()}
                >
                  Borrar definitivamente
                </Button>
                <Button
                  variant="ghost"
                  onClick={() => {
                    setAsking(false);
                    setTyped("");
                  }}
                >
                  Cancelar
                </Button>
              </div>
            </div>
          )}
          {message && <p role="status">{message}</p>}
          {error && (
            <p role="alert" className="text-destructive">
              {error}
            </p>
          )}
        </section>
      </CardContent>
    </Card>
  );
}
