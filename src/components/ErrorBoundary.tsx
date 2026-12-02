import { Component, type ErrorInfo, type ReactNode } from "react";

import { commands } from "@/ipc/commands";
import { useSessionStore } from "@/stores/session";

interface State {
  failed: boolean;
}

/**
 * Si la interfaz falla, nunca deja la ventana en blanco: muestra el error y, si hay una
 * captura real en curso, una forma directa de detenerla (el indicador no debe desaparecer).
 */
export class ErrorBoundary extends Component<{ children: ReactNode }, State> {
  state: State = { failed: false };

  static getDerivedStateFromError(): State {
    return { failed: true };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    // Solo el mensaje técnico: la interfaz no maneja audio ni credenciales.
    console.error("Error en la interfaz:", error.message, info.componentStack);
  }

  render() {
    if (!this.state.failed) return this.props.children;
    const { sessionId, demo, status } = useSessionStore.getState();
    const capturing = !demo && sessionId !== null && status !== "stopped" && status !== "idle";
    return (
      <div role="alert" className="mx-auto grid max-w-xl gap-4 p-8">
        <h1 className="text-xl font-semibold">La interfaz ha tenido un error</h1>
        {capturing && (
          <p className="rounded-md border border-destructive/60 bg-destructive/10 p-3 text-sm">
            La captura de audio sigue activa.
          </p>
        )}
        <div className="flex gap-2">
          {capturing && (
            <button
              className="rounded-md bg-destructive px-3 py-2 text-sm text-white"
              onClick={() => void commands.stopSession(sessionId!)}
            >
              Detener captura
            </button>
          )}
          <button className="rounded-md border px-3 py-2 text-sm" onClick={() => window.location.reload()}>
            Recargar la interfaz
          </button>
        </div>
      </div>
    );
  }
}
