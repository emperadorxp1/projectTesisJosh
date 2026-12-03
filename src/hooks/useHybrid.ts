import { useEffect } from "react";

import { commands } from "@/ipc/commands";
import { subscribeToAssistantEvents, subscribeToHybrid } from "@/ipc/events";
import { useAssistantStore } from "@/stores/assistant";
import { useHybridStore } from "@/stores/hybrid";

/** Mantiene al día el estado híbrido y, si se pide, las respuestas del asistente de esta ventana. */
export function useHybrid(withAnswers = false) {
  const apply = useHybridStore((s) => s.apply);
  const set = useHybridStore((s) => s.set);
  const applyAssistant = useAssistantStore((s) => s.apply);

  useEffect(() => {
    let cancelled = false;
    const unlisten: (() => void)[] = [];
    const keep = (u: () => void) => (cancelled ? u() : unlisten.push(u));
    commands
      .getHybridState()
      .then((s) => !cancelled && set(s))
      .catch(() => undefined);
    void subscribeToHybrid(apply).then(keep);
    if (withAnswers) void subscribeToAssistantEvents(applyAssistant).then(keep);
    return () => {
      cancelled = true;
      unlisten.forEach((u) => u());
    };
  }, [apply, set, applyAssistant, withAnswers]);
}
