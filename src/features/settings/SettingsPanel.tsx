import { useEffect, useState, type FormEvent } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import type { Language } from "@/ipc/types";
import { useSettingsStore } from "@/stores/settings";

import { AssistantCard } from "./AssistantCard";
import { PrivacyCard } from "./PrivacyCard";
import { ShortcutsCard } from "./ShortcutsCard";

const LANGUAGES: { value: Language; label: string }[] = [
  { value: "es", label: "Español" },
  { value: "en", label: "Inglés" },
];

export function SettingsPanel() {
  const { settings, hasOpenAiKey, loading, error, load, save, setOpenAiKey, deleteOpenAiKey } =
    useSettingsStore();
  const [keyInput, setKeyInput] = useState("");
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    void load();
  }, [load]);

  async function onSubmitKey(e: FormEvent) {
    e.preventDefault();
    const ok = await setOpenAiKey(keyInput);
    // La clave se borra del estado de React siempre: no se conserva en memoria del frontend.
    setKeyInput("");
    setSaved(ok);
  }

  function toggleTranscriptionLanguage(lang: Language, checked: boolean) {
    if (!settings) return;
    const current = settings.transcription_languages;
    const next = checked ? [...new Set([...current, lang])] : current.filter((l) => l !== lang);
    void save({ transcription_languages: next });
  }

  if (loading && !settings) return <p className="text-muted-foreground">Cargando ajustes…</p>;

  return (
    <div className="grid gap-4">
      {error && (
        <p role="alert" className="rounded-md border border-destructive/50 p-3 text-sm text-destructive">
          {error.message}
        </p>
      )}

      <Card>
        <CardHeader>
          <CardTitle>OpenAI</CardTitle>
          <CardDescription>
            La API key se guarda en el Administrador de credenciales de Windows. La aplicación nunca
            la muestra ni la devuelve a la interfaz.
          </CardDescription>
        </CardHeader>
        <CardContent className="grid gap-3">
          <div className="flex items-center gap-2">
            <span className="text-sm">Estado:</span>
            {hasOpenAiKey ? (
              <Badge>Clave guardada</Badge>
            ) : (
              <Badge variant="secondary">Sin clave</Badge>
            )}
          </div>
          <form onSubmit={onSubmitKey} className="flex gap-2">
            <Label htmlFor="openai-key" className="sr-only">
              API key de OpenAI
            </Label>
            <Input
              id="openai-key"
              type="password"
              autoComplete="off"
              spellCheck={false}
              placeholder="sk-…"
              value={keyInput}
              onChange={(e) => {
                setKeyInput(e.target.value);
                setSaved(false);
              }}
            />
            <Button type="submit" disabled={!keyInput.trim()}>
              {hasOpenAiKey ? "Reemplazar" : "Guardar"}
            </Button>
            {hasOpenAiKey && (
              <Button type="button" variant="outline" onClick={() => void deleteOpenAiKey()}>
                Borrar
              </Button>
            )}
          </form>
          {saved && <p className="text-sm text-muted-foreground">Clave guardada.</p>}
        </CardContent>
      </Card>

      {settings && (
        <Card>
          <CardHeader>
            <CardTitle>Preferencias</CardTitle>
          </CardHeader>
          <CardContent className="grid gap-5">
            <div className="grid gap-2">
              <Label htmlFor="ui-language">Idioma de la interfaz</Label>
              <select
                id="ui-language"
                className="h-9 w-48 rounded-md border bg-transparent px-2 text-sm"
                value={settings.ui_language}
                onChange={(e) => void save({ ui_language: e.target.value as Language })}
              >
                {LANGUAGES.map((l) => (
                  <option key={l.value} value={l.value}>
                    {l.label}
                  </option>
                ))}
              </select>
            </div>

            <fieldset className="grid gap-2">
              <legend className="text-sm font-medium">Idiomas de transcripción</legend>
              {LANGUAGES.map((l) => {
                const checked = settings.transcription_languages.includes(l.value);
                const isLast = checked && settings.transcription_languages.length === 1;
                return (
                  <div key={l.value} className="flex items-center gap-2">
                    <Switch
                      id={`tl-${l.value}`}
                      checked={checked}
                      disabled={isLast}
                      onCheckedChange={(c) => toggleTranscriptionLanguage(l.value, c)}
                    />
                    <Label htmlFor={`tl-${l.value}`}>{l.label}</Label>
                  </div>
                );
              })}
            </fieldset>

            <div className="flex items-center gap-2">
              <Switch
                id="demo-mode"
                checked={settings.demo_mode}
                onCheckedChange={(c) => void save({ demo_mode: c })}
              />
              <Label htmlFor="demo-mode">Modo demo (datos simulados, sin audio ni servicios de pago)</Label>
            </div>
          </CardContent>
        </Card>
      )}

      <AssistantCard />

      <ShortcutsCard />
      <PrivacyCard onDeleted={() => void load()} />
    </div>
  );
}
