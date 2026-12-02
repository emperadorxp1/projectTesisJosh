import { useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { commands } from "@/ipc/commands";
import type { AppError } from "@/ipc/types";
import { useSessionStore } from "@/stores/session";

import { TranscriptView } from "./TranscriptView";

const STATUS_LABEL = {
  idle: "Inactiva",
  starting: "Iniciando",
  running: "En curso",
  paused: "En pausa",
  reconnecting: "Reconectando",
  stopped: "Detenida",
} as const;

export function DemoPanel() {
  const { status: rawStatus, demo, segments: rawSegments, lastError, sessionId } = useSessionStore();
  // El store es compartido con la captura real: aquí solo se muestra la sesión de demo.
  const status = demo ? rawStatus : "idle";
  const segments = demo ? rawSegments : [];
  const [error, setError] = useState<AppError | null>(null);
  const running = status === "starting" || status === "running";

  async function start() {
    setError(null);
    try {
      await commands.startDemo();
    } catch (e) {
      setError(e as AppError);
    }
  }

  async function stop() {
    try {
      await commands.stopDemo();
    } catch (e) {
      setError(e as AppError);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          Sesión de demostración
          <Badge variant={running ? "default" : "outline"}>{STATUS_LABEL[status]}</Badge>
        </CardTitle>
        <CardDescription>
          Reproduce una reunión simulada para probar la interfaz y los eventos en tiempo real. No
          captura audio ni usa servicios externos.
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4">
        <div className="flex gap-2">
          <Button onClick={() => void start()} disabled={running}>
            Iniciar demo
          </Button>
          <Button variant="outline" onClick={() => void stop()} disabled={!running}>
            Detener
          </Button>
        </div>
        {(error || (demo && lastError)) && (
          <p role="alert" className="text-sm text-destructive">
            {error?.message ?? lastError}
          </p>
        )}
        <TranscriptView segments={segments} />
        {demo && sessionId && (
          <p className="font-mono text-xs text-muted-foreground">sesión {sessionId.slice(0, 8)}</p>
        )}
      </CardContent>
    </Card>
  );
}
