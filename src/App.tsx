import { useEffect, useState } from "react";

import { Card, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { CaptureIndicator } from "@/features/capture/CaptureIndicator";
import { CapturePanel } from "@/features/capture/CapturePanel";
import { DemoPanel } from "@/features/meeting/DemoPanel";
import { ScriptEditor } from "@/features/script/ScriptEditor";
import { SettingsPanel } from "@/features/settings/SettingsPanel";
import { useAppEvents } from "@/hooks/useAppEvents";
import { commands } from "@/ipc/commands";

const MODES = [
  { title: "Reunión", description: "Transcripción, preguntas detectadas y respuestas sugeridas.", phase: 6 },
  { title: "Exposición", description: "Teleprompter manual o temporizado (pestaña Guion). Guiado por voz en la fase 5.", phase: 4 },
  { title: "Híbrido", description: "Exposición con asistencia de preguntas y retorno al guion.", phase: 7 },
];

export default function App() {
  useAppEvents();
  const [version, setVersion] = useState<string | null>(null);

  useEffect(() => {
    commands
      .getAppInfo()
      .then((i) => setVersion(i.version))
      .catch(() => setVersion(null));
  }, []);

  return (
    <div className="mx-auto flex min-h-screen max-w-4xl flex-col gap-6 p-6">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-semibold">Meeting Copilot</h1>
        <div className="flex items-center gap-3">
          <CaptureIndicator />
          {version && <span className="font-mono text-xs text-muted-foreground">v{version}</span>}
        </div>
      </header>

      <Tabs defaultValue="home">
        <TabsList>
          <TabsTrigger value="home">Inicio</TabsTrigger>
          <TabsTrigger value="capture">Captura</TabsTrigger>
          <TabsTrigger value="script">Guion</TabsTrigger>
          <TabsTrigger value="demo">Demo</TabsTrigger>
          <TabsTrigger value="settings">Ajustes</TabsTrigger>
        </TabsList>

        <TabsContent value="home" className="grid gap-4 pt-2 sm:grid-cols-3">
          {MODES.map((m) => (
            <Card key={m.title} aria-disabled className="opacity-70">
              <CardHeader>
                <CardTitle>{m.title}</CardTitle>
                <CardDescription>{m.description}</CardDescription>
                <CardDescription className="text-xs">Disponible en la fase {m.phase}.</CardDescription>
              </CardHeader>
            </Card>
          ))}
        </TabsContent>

        <TabsContent value="capture" className="pt-2">
          <CapturePanel />
        </TabsContent>

        <TabsContent value="script" className="pt-2">
          <ScriptEditor />
        </TabsContent>

        <TabsContent value="demo" className="pt-2">
          <DemoPanel />
        </TabsContent>

        <TabsContent value="settings" className="pt-2">
          <SettingsPanel />
        </TabsContent>
      </Tabs>
    </div>
  );
}
