import { useEffect } from "react";

import { subscribeToAppEvents } from "@/ipc/events";
import { useSessionStore } from "@/stores/session";

/** Conecta los eventos de sesión del backend con el store. Montar una sola vez. */
export function useAppEvents() {
  const apply = useSessionStore((s) => s.apply);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    subscribeToAppEvents(apply).then((u) => {
      if (cancelled) u();
      else unlisten = u;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [apply]);
}
