// Lógica del editor de comandos sin React: la prueba `draft.test.ts`.

/** Un comando tal como lo edita el editor (`config::Draft` en Rust). */
export type Draft = {
  title: string;
  prompt: string;
  /** `null`: el modelo predeterminado. */
  model: string | null;
  /** `null`: Predeterminado, no se envía. */
  effort: string | null;
  output: "paste" | "copy";
  hotkey: string | null;
};

/** Un modelo del registro con los esfuerzos que admite. */
export type ModelInfo = { id: string; name: string; efforts: string[] };

/** El menú `{` del prompt; Argumento pide antes un nombre. `use`: su tipo en `keys.USES` (el icono). */
export const MARKERS = [
  { label: "Selección", marker: "{selection}", use: "selection" },
  { label: "Portapapeles", marker: "{clipboard}", use: "clipboard" },
  { label: "Selección o portapapeles", marker: "{selection|clipboard}", use: "either" },
  { label: "Argumento", marker: null, use: "argument" },
] as const;

export const EFFORTS: Record<string, string> = { low: "Bajo", medium: "Medio", high: "Alto" };

/** `snippet` en lugar de `text[start, end)`, con el cursor detrás. */
export function insert(text: string, start: number, end: number, snippet: string) {
  return { text: text.slice(0, start) + snippet + text.slice(end), caret: start + snippet.length };
}

/** `{argument name="…"}`; `null` sin nombre. Las comillas cerrarían el valor: fuera. */
export function argumentMarker(name: string): string | null {
  const clean = name.replaceAll('"', "").trim();
  return clean ? `{argument name="${clean}"}` : null;
}

/** Los campos obligatorios vacíos. */
export function missing(d: Draft): ("title" | "prompt")[] {
  return (["title", "prompt"] as const).filter((f) => !d[f].trim());
}

/** Los esfuerzos que admite el modelo elegido (`null` = el predeterminado). */
export function effortsOf(model: string | null, models: ModelInfo[], defaultModel: string): string[] {
  return models.find((m) => m.id === (model ?? defaultModel))?.efforts ?? [];
}

/** Cambia el modelo; un esfuerzo que el nuevo no admite pasa a Predeterminado. */
export function withModel(d: Draft, model: string | null, models: ModelInfo[], defaultModel: string): Draft {
  const keep = d.effort !== null && effortsOf(model, models, defaultModel).includes(d.effort);
  return { ...d, model, effort: keep ? d.effort : null };
}
