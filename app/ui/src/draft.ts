// Sin React: lo prueba `draft.test.ts`.

/** Espejo de `config::Draft` en Rust: cambian juntos. */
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

export type ModelInfo = { id: string; name: string; efforts: string[] };

/** `marker: null`: Argumento pide antes un nombre. `use`: su clave en `keys.USES`. */
export const MARKERS = [
  { label: "Selección", marker: "{selection}", use: "selection" },
  { label: "Portapapeles", marker: "{clipboard}", use: "clipboard" },
  { label: "Selección o portapapeles", marker: "{selection|clipboard}", use: "either" },
  { label: "Argumento", marker: null, use: "argument" },
] as const;

export const EFFORTS: Record<string, string> = { low: "Bajo", medium: "Medio", high: "Alto" };

export function insert(text: string, start: number, end: number, snippet: string) {
  return { text: text.slice(0, start) + snippet + text.slice(end), caret: start + snippet.length };
}

/** Las comillas cerrarían el valor de `name`: fuera. */
export function argumentMarker(name: string): string | null {
  const clean = name.replaceAll('"', "").trim();
  return clean ? `{argument name="${clean}"}` : null;
}

export function missing(d: Draft): ("title" | "prompt")[] {
  return (["title", "prompt"] as const).filter((f) => !d[f].trim());
}

export function effortsOf(model: string | null, models: ModelInfo[], defaultModel: string): string[] {
  return models.find((m) => m.id === (model ?? defaultModel))?.efforts ?? [];
}

export function withModel(d: Draft, model: string | null, models: ModelInfo[], defaultModel: string): Draft {
  const keep = d.effort !== null && effortsOf(model, models, defaultModel).includes(d.effort);
  return { ...d, model, effort: keep ? d.effort : null };
}
