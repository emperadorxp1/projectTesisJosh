import { useEffect, useState, type FormEvent } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { CaptureIndicator } from "@/features/capture/CaptureIndicator";
import { useAppEvents } from "@/hooks/useAppEvents";
import { commands } from "@/ipc/commands";
import { subscribeToAssistantEvents } from "@/ipc/events";
import type { AnswerBasis, AssistantStatus } from "@/ipc/types";
import { useAssistantStore, type QuestionItem } from "@/stores/assistant";
import { useSessionStore } from "@/stores/session";

export const BASIS_LABELS: Record<AnswerBasis, string> = {
  conversation: "Basada en la conversación",
  general: "Conocimiento general",
  mixed: "Conversación y conocimiento general",
  unknown: "Base no indicada",
};

const SOURCE_LABEL = { remote_audio: "Reunión", local_mic: "Tú" } as const;

function statusLabel(q: QuestionItem): string | null {
  switch (q.status) {
    case "pending":
      return "Pensando…";
    case "streaming":
      return "Escribiendo…";
    case "cancelled":
      return "Cancelada";
    case "failed":
      return "No se pudo responder";
    default:
      return null;
  }
}

/** Ventana del asistente (SPEC §8): pregunta actual, respuesta en streaming, historial temporal y
 * transcripción para elegir una intervención. Las respuestas son sugerencias de texto (D-005). */
export function AssistantWindow() {
  useAppEvents();
  const { items, currentId, apply, select, retrying, clear } = useAssistantStore();
  const segments = useSessionStore((s) => s.segments);
  const [status, setStatus] = useState<AssistantStatus | null>(null);
  const [question, setQuestion] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void subscribeToAssistantEvents(apply).then((u) => {
      if (cancelled) u();
      else unlisten = u;
    });
    commands
      .getAssistantStatus()
      .then((s) => !cancelled && setStatus(s))
      .catch((e: { message: string }) => !cancelled && setError(e.message));
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [apply]);

  const current = items.find((q) => q.id === currentId) ?? null;
  const history = items.filter((q) => q.id !== currentId);
  const finals = segments
    .filter((s) => s.isFinal && s.text.trim() !== "")
    .sort((a, b) => b.startMs - a.startMs)
    .slice(0, 30);

  async function ask(text: string) {
    setError(null);
    try {
      await commands.askQuestion(text);
      setQuestion("");
    } catch (e) {
      setError((e as { message: string }).message);
    }
  }

  function onSubmit(e: FormEvent) {
    e.preventDefault();
    if (question.trim()) void ask(question);
  }

  async function retry(id: number) {
    setError(null);
    retrying(id);
    try {
      await commands.retryAnswer(id);
    } catch (e) {
      setError((e as { message: string }).message);
    }
  }

  async function copy(q: QuestionItem) {
    try {
      await navigator.clipboard.writeText(q.answer);
      setCopied(q.id);
      setTimeout(() => setCopied((c) => (c === q.id ? null : c)), 1500);
    } catch {
      setError("No se pudo copiar al portapapeles");
    }
  }

  async function onClear() {
    await commands.clearAssistant().catch(() => undefined);
    clear();
  }

  const busy = current?.status === "pending" || current?.status === "streaming";

  return (
    <div className="flex h-screen flex-col gap-4 overflow-y-auto bg-background p-4 text-foreground">
      <header className="flex flex-wrap items-center justify-between gap-2">
        <h1 className="text-lg font-semibold">Asistente</h1>
        <CaptureIndicator />
      </header>

      {status && !status.available && (
        <p role="status" className="rounded-md border p-2 text-sm text-muted-foreground">
          IA no disponible: {status.reason}
        </p>
      )}
      {error && (
        <p role="alert" className="rounded-md border border-destructive/50 p-2 text-sm text-destructive">
          {error}
        </p>
      )}

      <section aria-label="Pregunta actual" className="grid gap-2 rounded-lg border p-3">
        {current ? (
          <>
            <div className="flex flex-wrap items-center gap-2">
              <Badge variant={current.origin === "auto" ? "default" : "secondary"}>
                {current.origin === "auto" ? "Detectada" : "Manual"}
              </Badge>
              {statusLabel(current) && (
                <span className="text-xs text-muted-foreground">{statusLabel(current)}</span>
              )}
            </div>
            <p className="font-medium">{current.text}</p>
            <div aria-live="polite" className="whitespace-pre-wrap text-base leading-relaxed">
              {current.answer}
            </div>
            {current.basis && (
              <p className="text-xs text-muted-foreground">{BASIS_LABELS[current.basis]}</p>
            )}
            {current.message && <p className="text-sm text-destructive">{current.message}</p>}
            <div className="flex flex-wrap gap-2">
              {busy ? (
                <Button size="sm" variant="outline" onClick={() => void commands.cancelAnswer(current.id)}>
                  Cancelar
                </Button>
              ) : (
                <Button size="sm" variant="outline" onClick={() => void retry(current.id)}>
                  Reintentar
                </Button>
              )}
              <Button size="sm" variant="outline" disabled={!current.answer} onClick={() => void copy(current)}>
                {copied === current.id ? "Copiada" : "Copiar"}
              </Button>
            </div>
          </>
        ) : (
          <p className="text-sm text-muted-foreground">
            Las preguntas que se detecten en la reunión aparecerán aquí con una respuesta sugerida.
          </p>
        )}
      </section>

      <form onSubmit={onSubmit} className="flex gap-2">
        <Label htmlFor="manual-question" className="sr-only">
          Escribe una pregunta
        </Label>
        <Input
          id="manual-question"
          placeholder="Escribe una pregunta…"
          value={question}
          maxLength={1000}
          onChange={(e) => setQuestion(e.target.value)}
        />
        <Button type="submit" disabled={!question.trim()}>
          Preguntar
        </Button>
      </form>

      {history.length > 0 && (
        <section aria-label="Historial" className="grid gap-2">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-medium">Historial de esta sesión</h2>
            <Button size="sm" variant="ghost" onClick={() => void onClear()}>
              Borrar
            </Button>
          </div>
          <ul className="grid gap-1">
            {history.map((q) => (
              <li key={q.id}>
                <button
                  type="button"
                  className="w-full truncate rounded px-2 py-1 text-left text-sm hover:bg-muted"
                  onClick={() => select(q.id)}
                >
                  {q.text}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

      <section aria-label="Transcripción" className="grid gap-2">
        <h2 className="text-sm font-medium">Transcripción reciente</h2>
        {finals.length === 0 ? (
          <p className="text-sm text-muted-foreground">Inicia la captura para ver la transcripción.</p>
        ) : (
          <ol className="grid gap-1">
            {finals.map((s) => (
              <li key={s.id} className="group flex items-start gap-2">
                <Badge variant={s.source === "remote_audio" ? "default" : "secondary"} className="shrink-0">
                  {SOURCE_LABEL[s.source]}
                </Badge>
                <span className="flex-1 text-sm">{s.text}</span>
                <Button
                  size="sm"
                  variant="ghost"
                  className="shrink-0"
                  aria-label={`Responder: ${s.text}`}
                  onClick={() => void ask(s.text)}
                >
                  Responder
                </Button>
              </li>
            ))}
          </ol>
        )}
      </section>
    </div>
  );
}
