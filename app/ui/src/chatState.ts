// Estado y selectores del chat, sin React: lo prueba `chatState.test.ts`.

export type Msg = { role: "user" | "assistant"; text: string; label: string | null };
export type Failure = { message: string; no_key: boolean };
export type ModelOpt = { id: string; name: string; provider: string; efforts: string[] };

/** Lo que manda Rust (`chat::State`). */
export type ChatState = {
  title: string;
  /** Nombre visible del modelo vigente. */
  model: string;
  model_id: string;
  /** `null`: el que trae el modelo. */
  effort: string | null;
  models: ModelOpt[];
  messages: Msg[];
  /** Lo que lleva el stream en curso. */
  partial: string;
  streaming: boolean;
  error: Failure | null;
  /** La acción primaria sobre la última respuesta es copiar. */
  copy: boolean;
  /** La app donde pega la acción primaria; `null`: sin nombre. */
  target: string | null;
  /** Hay una entrada que copiar. */
  input: boolean;
};

export const EMPTY: ChatState = {
  title: "Nuevo chat",
  model: "",
  model_id: "",
  effort: null,
  models: [],
  messages: [],
  partial: "",
  streaming: false,
  error: null,
  copy: false,
  target: null,
  input: false,
};

/** «Pegar en Notas»: la app que tenía el foco al abrir la vista. */
export const pasteLabel = (c: ChatState) => (c.target ? `Pegar en ${c.target}` : "Pegar respuesta");

export const EFFORT_LABEL: Record<string, string> = { low: "Bajo", medium: "Medio", high: "Alto" };

/** «anthropic» → «Anthropic». */
export const providerName = (id: string) => id.charAt(0).toUpperCase() + id.slice(1);

export type PopupKind = "actions" | "model" | "effort";
export type Option = {
  id: string;
  label: string;
  /** Texto a la derecha (proveedor, «Actual»). */
  hint: string;
  current: boolean;
  icon?: string;
  /** Glifos de las teclas del atajo. */
  keys?: string[];
  /** Los grupos del menú de acciones se separan con una línea. */
  group?: number;
};

const supportsEffort = (c: ChatState) => !!c.models.find((m) => m.id === c.model_id)?.efforts.length;

/** Menú ⌘K. `model` y `effort` abren un selector; el resto es el argumento del comando `menu` de
 * Rust y solo aparece si hay algo sobre lo que actuar. `review`: sin acción primaria (↵). */
export function actionOptions(c: ChatState, review: boolean): Option[] {
  const answered = c.messages.at(-1)?.role === "assistant";
  const item = (id: string, label: string, icon: string, group: number, keys?: string[]): Option => ({ id, label, icon, group, keys, hint: "", current: false });
  const enter = answered && !review ? ["↵"] : undefined;
  return [
    ...(answered ? [item("paste", pasteLabel(c), "paste", 0, c.copy ? undefined : enter), item("copy_response", "Copiar respuesta", "copy", 0, c.copy ? enter : undefined)] : []),
    ...(c.messages.length ? [item("retry", "Reintentar", "retry", 0)] : []),
    ...(c.input ? [item("copy_input", "Copiar entrada", "input", 0)] : []),
    ...(c.messages.length ? [item("new_chat", "Nuevo chat", "sparkles", 1, ["⌘", "N"])] : []),
    item("model", "Cambiar modelo…", "cube", 1, ["⇧", "⌘", "M"]),
    ...(supportsEffort(c) ? [item("effort", "Cambiar esfuerzo de razonamiento…", "cube", 1, ["⇧", "⌘", "U"])] : []),
  ];
}

/** Lo que lista un menú, filtrado por `query`. El esfuerzo `""` es el del modelo. */
export function options(kind: PopupKind, c: ChatState, query: string, review = false): Option[] {
  const all: Option[] =
    kind === "actions"
      ? actionOptions(c, review)
      : kind === "model"
        ? c.models.map((m) => ({ id: m.id, label: m.name, hint: providerName(m.provider), current: m.id === c.model_id, icon: "cube" }))
        : [
            { id: "", label: "Predeterminado", hint: "", current: c.effort === null, icon: "cube" },
            ...(c.models.find((m) => m.id === c.model_id)?.efforts ?? []).map((e) => ({
              id: e,
              label: EFFORT_LABEL[e] ?? e,
              hint: "",
              current: c.effort === e,
              icon: "cube",
            })),
          ];
  const q = query.trim().toLowerCase();
  return all.filter((o) => o.label.toLowerCase().includes(q) || o.hint.toLowerCase().includes(q));
}

/** Los argumentos de `chat_configure` al elegir `id` en un selector. Un modelo nuevo conserva el
 * esfuerzo si lo admite. */
export function configure(kind: "model" | "effort", c: ChatState, id: string): { model: string; effort: string | null } {
  if (kind === "effort") return { model: c.model_id, effort: id || null };
  const efforts = c.models.find((m) => m.id === id)?.efforts ?? [];
  return { model: id, effort: c.effort && efforts.includes(c.effort) ? c.effort : null };
}

/** El esfuerzo que muestra la cabecera; `null` si el modelo no admite esfuerzos. */
export function effortLabel(c: ChatState): string | null {
  return supportsEffort(c) ? (c.effort ? (EFFORT_LABEL[c.effort] ?? c.effort) : "Predeterminado") : null;
}
