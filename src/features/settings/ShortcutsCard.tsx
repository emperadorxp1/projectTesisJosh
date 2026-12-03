import { useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { commands } from "@/ipc/commands";
import type { AppError, ShortcutAction, ShortcutConfig, ShortcutStatus } from "@/ipc/types";

export const SHORTCUT_LABELS: Record<ShortcutAction, string> = {
  show: "Mostrar u ocultar el teleprompter",
  toggle: "Pausar o reanudar",
  next_section: "Sección siguiente",
  prev_section: "Sección anterior",
  resume: "Retomar la lectura",
  show_assistant: "Mostrar u ocultar el asistente",
};

const STATE_LABELS: Record<ShortcutStatus["state"], string> = {
  active: "Activo",
  disabled: "Desactivado",
  waiting: "Con el teleprompter abierto",
  error: "No disponible",
};

/** Atajos globales (SPEC §8). Formato: `ctrl+shift+KeyT`, `ctrl+shift+ArrowRight`… */
export function ShortcutsCard() {
  const [config, setConfig] = useState<ShortcutConfig | null>(null);
  const [status, setStatus] = useState<ShortcutStatus[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    let cancelled = false;
    commands
      .getShortcuts()
      .then((v) => {
        if (cancelled) return;
        setConfig(v.config);
        setStatus(v.status);
      })
      .catch((e: AppError) => !cancelled && setError(e.message));
    return () => {
      cancelled = true;
    };
  }, []);

  if (!config) return null;

  async function save(next: ShortcutConfig) {
    setSaved(false);
    try {
      const v = await commands.saveShortcuts(next);
      setConfig(v.config);
      setStatus(v.status);
      setError(null);
      setSaved(true);
    } catch (e) {
      setError((e as AppError).message);
    }
  }

  function setAccelerator(action: ShortcutAction, accelerator: string) {
    setSaved(false);
    setConfig((c) =>
      c && { ...c, bindings: c.bindings.map((b) => (b.action === action ? { ...b, accelerator } : b)) },
    );
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Atajos globales</CardTitle>
        <CardDescription>
          Funcionan aunque la app no tenga el foco. Los de control solo se activan con el teleprompter
          abierto. Formato: <code>ctrl+shift+KeyT</code>, <code>ctrl+shift+ArrowRight</code>; vacío = sin atajo.
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-3">
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
        <div className="flex items-center gap-2">
          <Switch
            id="shortcuts-enabled"
            checked={config.enabled}
            onCheckedChange={(enabled) => void save({ ...config, enabled })}
          />
          <Label htmlFor="shortcuts-enabled">Atajos activados</Label>
        </div>
        {config.bindings.map((b) => {
          const st = status.find((s) => s.action === b.action);
          return (
            <div key={b.action} className="grid items-center gap-2 sm:grid-cols-[1fr_14rem_auto]">
              <Label htmlFor={`shortcut-${b.action}`}>{SHORTCUT_LABELS[b.action]}</Label>
              <Input
                id={`shortcut-${b.action}`}
                className="font-mono"
                spellCheck={false}
                value={b.accelerator}
                onChange={(e) => setAccelerator(b.action, e.target.value)}
              />
              {st && (
                <Badge variant={st.state === "error" ? "destructive" : "secondary"} title={st.message ?? undefined}>
                  {STATE_LABELS[st.state]}
                </Badge>
              )}
              {st && st.conflicts.length > 0 && (
                <p className="text-xs text-amber-600 sm:col-span-3 dark:text-amber-400">
                  También lo usa {st.conflicts.join("; ")}. Mientras esté activo aquí, esa app no lo recibe.
                </p>
              )}
            </div>
          );
        })}
        {status.some((s) => s.state === "error") && (
          <p className="text-sm text-muted-foreground">
            Un atajo no disponible suele estar ocupado por otra aplicación: elige otra combinación. La app
            sigue funcionando con los botones.
          </p>
        )}
        <div className="flex items-center gap-2">
          <Button onClick={() => void save(config)}>Guardar atajos</Button>
          {saved && <span className="text-sm text-muted-foreground">Guardado.</span>}
        </div>
      </CardContent>
    </Card>
  );
}
