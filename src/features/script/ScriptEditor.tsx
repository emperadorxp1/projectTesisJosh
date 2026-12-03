import { useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { commands } from "@/ipc/commands";
import { DEFAULT_WPM, type AppError, type Language } from "@/ipc/types";
import { countWords, estimateMs, formatClock } from "@/lib/teleprompter";
import { useScriptEditor } from "@/stores/scriptEditor";

/** Pestaña "Guion": lista de guiones, edición por secciones y apertura del teleprompter. */
export function ScriptEditor() {
  const s = useScriptEditor();
  const { refresh } = s;
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [openError, setOpenError] = useState<AppError | null>(null);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const words = s.draft.sections.reduce((n, sec) => n + countWords(sec.content), 0);
  const canSave = s.draft.title.trim() !== "" && !s.busy;

  async function openTeleprompter() {
    setOpenError(null);
    let id = s.draft.id;
    if (s.dirty || !id) {
      const saved = await s.save();
      if (!saved) return;
      id = saved.id;
    }
    try {
      await commands.openTeleprompter(id);
    } catch (e) {
      setOpenError(e as AppError);
    }
  }

  const error = s.error ?? openError;

  return (
    <div className="grid gap-4 md:grid-cols-[14rem_1fr]">
      <nav aria-label="Guiones guardados" className="grid content-start gap-2">
        <Button variant="outline" onClick={() => { s.newScript(); setConfirmDelete(false); }}>
          Nuevo guion
        </Button>
        {s.scripts.length === 0 && <p className="text-sm text-muted-foreground">Aún no hay guiones.</p>}
        <ul className="grid gap-1">
          {s.scripts.map((sc) => (
            <li key={sc.id}>
              <Button
                variant={sc.id === s.draft.id ? "secondary" : "ghost"}
                className="h-auto w-full flex-col items-start py-2 text-left whitespace-normal"
                aria-current={sc.id === s.draft.id ? "true" : undefined}
                onClick={() => { void s.load(sc.id); setConfirmDelete(false); }}
              >
                <span>{sc.title}</span>
                <span className="text-xs text-muted-foreground">
                  {sc.sections} secciones · {sc.words} palabras
                </span>
              </Button>
            </li>
          ))}
        </ul>
      </nav>

      <Card>
        <CardHeader>
          <CardTitle>{s.draft.id ? "Editar guion" : "Nuevo guion"}</CardTitle>
          <CardDescription>
            Se guarda en este equipo y funciona sin conexión. {words} palabras · unos{" "}
            {formatClock(estimateMs(words, DEFAULT_WPM))} a {DEFAULT_WPM} ppm.
            {s.dirty && <Badge variant="secondary" className="ml-2">Sin guardar</Badge>}
          </CardDescription>
        </CardHeader>
        <CardContent className="grid gap-4">
          {error && (
            <p role="alert" className="rounded-md border border-destructive/50 p-3 text-sm text-destructive">
              {error.message}
            </p>
          )}

          <div className="grid gap-3 sm:grid-cols-[1fr_8rem_9rem]">
            <div className="grid gap-1">
              <Label htmlFor="script-title">Título</Label>
              <Input
                id="script-title"
                value={s.draft.title}
                maxLength={200}
                onChange={(e) => s.edit({ title: e.target.value })}
              />
            </div>
            <div className="grid gap-1">
              <Label htmlFor="script-language">Idioma</Label>
              <select
                id="script-language"
                className="h-8 rounded-lg border border-input bg-transparent px-2 text-sm"
                value={s.draft.language}
                onChange={(e) => s.edit({ language: e.target.value as Language })}
              >
                <option value="es">Español</option>
                <option value="en">Inglés</option>
              </select>
            </div>
            <div className="grid gap-1">
              <Label htmlFor="script-target">Duración objetivo (min)</Label>
              <Input
                id="script-target"
                type="number"
                min={1}
                max={600}
                value={s.draft.target_minutes ?? ""}
                onChange={(e) =>
                  s.edit({ target_minutes: e.target.value === "" ? null : Number(e.target.value) })
                }
              />
            </div>
          </div>

          <ol className="grid gap-3" aria-label="Secciones">
            {s.draft.sections.map((sec, i) => (
              <li key={i} className="grid gap-2 rounded-lg border p-3">
                <div className="flex flex-wrap items-end gap-2">
                  <div className="grid flex-1 gap-1">
                    <Label htmlFor={`section-title-${i}`}>Sección {i + 1}</Label>
                    <Input
                      id={`section-title-${i}`}
                      value={sec.title}
                      maxLength={200}
                      onChange={(e) => s.editSection(i, { title: e.target.value })}
                    />
                  </div>
                  <Button
                    variant="outline"
                    size="sm"
                    aria-label={`Subir sección ${i + 1}`}
                    disabled={i === 0}
                    onClick={() => s.moveSection(i, -1)}
                  >
                    ↑
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    aria-label={`Bajar sección ${i + 1}`}
                    disabled={i === s.draft.sections.length - 1}
                    onClick={() => s.moveSection(i, 1)}
                  >
                    ↓
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    aria-label={`Quitar sección ${i + 1}`}
                    disabled={s.draft.sections.length <= 1}
                    onClick={() => s.removeSection(i)}
                  >
                    Quitar
                  </Button>
                </div>
                <Label htmlFor={`section-content-${i}`} className="sr-only">
                  Texto de la sección {i + 1}
                </Label>
                <textarea
                  id={`section-content-${i}`}
                  className="min-h-32 rounded-lg border border-input bg-transparent p-2 text-sm"
                  value={sec.content}
                  onChange={(e) => s.editSection(i, { content: e.target.value })}
                />
                <span className="text-xs text-muted-foreground">{countWords(sec.content)} palabras</span>
              </li>
            ))}
          </ol>

          <div className="flex flex-wrap gap-2">
            <Button variant="outline" onClick={s.addSection}>
              Añadir sección
            </Button>
            <Button disabled={!canSave} onClick={() => void s.save()}>
              Guardar
            </Button>
            <Button variant="secondary" disabled={!canSave} onClick={() => void openTeleprompter()}>
              Abrir teleprompter
            </Button>
            {s.draft.id &&
              (confirmDelete ? (
                <Button
                  variant="destructive"
                  onClick={() => { setConfirmDelete(false); void s.remove(); }}
                >
                  Confirmar eliminación
                </Button>
              ) : (
                <Button variant="ghost" onClick={() => setConfirmDelete(true)}>
                  Eliminar guion
                </Button>
              ))}
          </div>
        </CardContent>
      </Card>
    </div>
  );
}
