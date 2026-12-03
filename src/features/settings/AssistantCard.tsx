import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { commands } from "@/ipc/commands";
import type { AssistantPrefs } from "@/ipc/types";

const EFFORTS: { value: AssistantPrefs["reasoning_effort"]; label: string }[] = [
  { value: "none", label: "Sin razonamiento (más rápido)" },
  { value: "low", label: "Bajo" },
  { value: "medium", label: "Medio" },
  { value: "", label: "El del modelo" },
];

/** Preferencias del asistente de preguntas (fase 6). */
export function AssistantCard() {
  const [prefs, setPrefs] = useState<AssistantPrefs | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    commands
      .getAssistantPrefs()
      .then(setPrefs)
      .catch((e: { message: string }) => setError(e.message));
  }, []);

  async function save(next: AssistantPrefs) {
    setPrefs(next);
    setSaved(false);
    try {
      setPrefs(await commands.saveAssistantPrefs(next));
      setError(null);
      setSaved(true);
    } catch (e) {
      setError((e as { message: string }).message);
    }
  }

  if (!prefs) return error ? <p className="text-sm text-destructive">{error}</p> : null;
  const set = (patch: Partial<AssistantPrefs>) => void save({ ...prefs, ...patch });

  return (
    <Card>
      <CardHeader>
        <CardTitle>Asistente de preguntas</CardTitle>
        <CardDescription>
          Detecta preguntas en la reunión y sugiere respuestas en texto. Solo se envían a OpenAI las
          intervenciones que parecen preguntas y el contexto reciente; nada se guarda.
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4">
        <div className="flex items-center gap-2">
          <Switch id="as-auto" checked={prefs.auto_detect} onCheckedChange={(c) => set({ auto_detect: c })} />
          <Label htmlFor="as-auto">Detectar preguntas automáticamente durante la captura</Label>
        </div>
        <div className="flex items-center gap-2">
          <Switch id="as-mic" checked={prefs.include_mic} onCheckedChange={(c) => set({ include_mic: c })} />
          <Label htmlFor="as-mic">Analizar también mi micrófono</Label>
        </div>
        <div className="grid gap-2 sm:grid-cols-2">
          <div className="grid gap-1">
            <Label htmlFor="as-classify">Modelo para detectar</Label>
            <Input
              id="as-classify"
              defaultValue={prefs.classify_model}
              onBlur={(e) => e.target.value !== prefs.classify_model && set({ classify_model: e.target.value.trim() })}
            />
          </div>
          <div className="grid gap-1">
            <Label htmlFor="as-answer">Modelo para responder</Label>
            <Input
              id="as-answer"
              defaultValue={prefs.answer_model}
              onBlur={(e) => e.target.value !== prefs.answer_model && set({ answer_model: e.target.value.trim() })}
            />
          </div>
          <div className="grid gap-1">
            <Label htmlFor="as-effort">Razonamiento</Label>
            <select
              id="as-effort"
              className="h-9 rounded-md border bg-transparent px-2 text-sm"
              value={prefs.reasoning_effort}
              onChange={(e) => set({ reasoning_effort: e.target.value as AssistantPrefs["reasoning_effort"] })}
            >
              {EFFORTS.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </select>
          </div>
          <div className="grid gap-1">
            <Label htmlFor="as-lang">Idioma de las respuestas</Label>
            <select
              id="as-lang"
              className="h-9 rounded-md border bg-transparent px-2 text-sm"
              value={prefs.answer_language}
              onChange={(e) => set({ answer_language: e.target.value as AssistantPrefs["answer_language"] })}
            >
              <option value="auto">El de la pregunta</option>
              <option value="es">Español</option>
              <option value="en">Inglés</option>
            </select>
          </div>
        </div>
        <div className="grid gap-1">
          <Label htmlFor="as-conf">
            Confianza mínima para responder: {Math.round(prefs.min_confidence * 100)} %
          </Label>
          <input
            id="as-conf"
            type="range"
            min={0.3}
            max={0.95}
            step={0.05}
            value={prefs.min_confidence}
            onChange={(e) => set({ min_confidence: Number(e.target.value) })}
          />
        </div>
        <div className="flex items-center gap-3">
          <Button variant="outline" onClick={() => void commands.openAssistant()}>
            Abrir asistente
          </Button>
          {saved && <span className="text-sm text-muted-foreground">Guardado.</span>}
          {error && <span role="alert" className="text-sm text-destructive">{error}</span>}
        </div>
      </CardContent>
    </Card>
  );
}
