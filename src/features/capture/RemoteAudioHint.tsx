import { remoteAudioHint } from "@/lib/audioHints";
import { useSessionStore } from "@/stores/session";

/** Aviso cuando no llega sonido de la reunión (fuente equivocada). */
export function RemoteAudioHint({ className }: { className?: string }) {
  const hint = useSessionStore(remoteAudioHint);
  if (!hint) return null;
  return (
    <p role="alert" className={className ?? "rounded-md border border-amber-500/60 p-2 text-sm text-amber-600 dark:text-amber-400"}>
      {hint}
    </p>
  );
}
