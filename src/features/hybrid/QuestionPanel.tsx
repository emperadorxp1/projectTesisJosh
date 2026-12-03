import { Button } from "@/components/ui/button";
import type { AnswerBasis, HybridAction, HybridState } from "@/ipc/types";
import type { QuestionItem } from "@/stores/assistant";

const BASIS: Record<AnswerBasis, string> = {
  conversation: "De la conversación",
  general: "Conocimiento general",
  mixed: "Mixta",
  unknown: "",
};

interface Props {
  state: HybridState;
  /** Respuesta en streaming de la pregunta actual (store del asistente). */
  answer: QuestionItem | undefined;
  onAction: (action: HybridAction) => void;
  onAutoPause: (on: boolean) => void;
}

/** Panel del teleprompter con la pregunta remota, la respuesta sugerida y el retorno al guion. */
export function QuestionPanel({ state, answer, onAction, onAutoPause }: Props) {
  const { current, queue } = state;
  if (!current && queue.length === 0) return null;
  const next = queue[0];

  return (
    <section
      aria-label="Pregunta de la reunión"
      aria-live="polite"
      className="grid max-h-[45vh] gap-2 overflow-y-auto border-t-2 border-sky-400/70 p-3 text-base"
    >
      {current ? (
        <>
          <div className="flex items-start justify-between gap-2">
            <p className="font-semibold">
              <span aria-hidden>❓ </span>
              {current.text}
            </p>
            {state.paused_by_question && <span className="shrink-0 text-xs opacity-70">Guion en pausa</span>}
          </div>
          <Answer status={current.status} message={current.message} answer={answer} />
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" onClick={() => onAction({ action: "resume" })}>
              Retomar guion (Ctrl+Shift+R)
            </Button>
            {current.status === "failed" && (
              <Button size="sm" variant="outline" onClick={() => onAction({ action: "retry" })}>
                Reintentar
              </Button>
            )}
            <Button size="sm" variant="ghost" onClick={() => onAction({ action: "dismiss", question_id: current.question_id })}>
              Descartar
            </Button>
            {next && (
              <Button size="sm" variant="outline" onClick={() => onAction({ action: "answer_next" })}>
                Siguiente pregunta (+{queue.length})
              </Button>
            )}
          </div>
        </>
      ) : (
        next && (
          <div className="flex flex-wrap items-center gap-2 text-sm">
            <span className="font-medium">
              {queue.length === 1 ? "1 pregunta en cola:" : `${queue.length} preguntas en cola. Siguiente:`}
            </span>
            <span className="min-w-0 flex-1 truncate">{next.text}</span>
            <Button size="sm" variant="outline" onClick={() => onAction({ action: "answer_next" })}>
              Responder
            </Button>
            <Button size="sm" variant="ghost" onClick={() => onAction({ action: "dismiss", question_id: next.question_id })}>
              Descartar
            </Button>
          </div>
        )
      )}
      {state.dropped > 0 && (
        <p className="text-xs opacity-70">{state.dropped} pregunta(s) antiguas descartadas por cola llena.</p>
      )}
      <label className="flex items-center gap-2 text-xs opacity-80">
        <input type="checkbox" checked={state.auto_pause} onChange={(e) => onAutoPause(e.target.checked)} />
        Pausar el guion al llegar una pregunta
      </label>
    </section>
  );
}

function Answer({
  status,
  message,
  answer,
}: {
  status: HybridState["queue"][number]["status"];
  message: string | null;
  answer: QuestionItem | undefined;
}) {
  const text = answer?.answer ?? "";
  if (status === "failed") {
    return (
      <p role="alert" className="text-sm text-red-500">
        No se pudo generar la respuesta{message ? `: ${message}` : "."}
      </p>
    );
  }
  if (!text) return <p className="text-sm opacity-70">Generando respuesta sugerida…</p>;
  const basis = answer?.basis ? BASIS[answer.basis] : "";
  return (
    <div className="grid gap-1">
      {basis && <span className="text-xs uppercase opacity-60">{basis}</span>}
      <p className="whitespace-pre-wrap">{text}</p>
    </div>
  );
}
