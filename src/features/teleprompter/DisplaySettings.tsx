import type { DisplayPrefs } from "@/ipc/types";

interface Props {
  prefs: DisplayPrefs;
  onChange: (prefs: DisplayPrefs) => void;
}

const RANGES: { key: "font_size" | "width_pct" | "line_height" | "opacity" | "reading_line_pct"; label: string; min: number; max: number; step: number; unit: string }[] = [
  { key: "font_size", label: "Tamaño de letra", min: 16, max: 120, step: 2, unit: "px" },
  { key: "width_pct", label: "Ancho del texto", min: 30, max: 100, step: 5, unit: "%" },
  { key: "line_height", label: "Interlineado", min: 1, max: 2.5, step: 0.1, unit: "" },
  { key: "opacity", label: "Opacidad del fondo", min: 0.3, max: 1, step: 0.05, unit: "" },
  { key: "reading_line_pct", label: "Línea de lectura", min: 10, max: 70, step: 5, unit: "%" },
];

/** Preferencias de pantalla del teleprompter. */
export function DisplaySettings({ prefs, onChange }: Props) {
  return (
    <div className="grid gap-2 text-sm sm:grid-cols-2" aria-label="Preferencias de pantalla" role="group">
      {RANGES.map((r) => (
        <label key={r.key} className="flex items-center gap-2">
          <span className="w-36">{r.label}</span>
          <input
            type="range"
            min={r.min}
            max={r.max}
            step={r.step}
            value={prefs[r.key]}
            onChange={(e) => onChange({ ...prefs, [r.key]: Number(e.target.value) })}
          />
          <span className="w-12 font-mono text-xs">
            {Number.isInteger(prefs[r.key]) ? prefs[r.key] : prefs[r.key].toFixed(2)}
            {r.unit}
          </span>
        </label>
      ))}
      <label className="flex items-center gap-2">
        <span className="w-36">Tema</span>
        <select
          className="h-7 rounded-md border bg-transparent px-1"
          value={prefs.theme}
          onChange={(e) => onChange({ ...prefs, theme: e.target.value as DisplayPrefs["theme"] })}
        >
          <option value="dark">Oscuro</option>
          <option value="light">Claro</option>
        </select>
      </label>
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          checked={prefs.mirror}
          onChange={(e) => onChange({ ...prefs, mirror: e.target.checked })}
        />
        Espejo (texto invertido)
      </label>
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          checked={prefs.always_on_top}
          onChange={(e) => onChange({ ...prefs, always_on_top: e.target.checked })}
        />
        Siempre visible
      </label>
    </div>
  );
}
