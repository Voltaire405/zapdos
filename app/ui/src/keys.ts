// Estado de teclado del launcher, sin React: lo prueba `keys.test.ts`.

/** Una fila tal como la envía Rust (`launcher::Row`). */
export type Row = {
  id: string;
  title: string;
  /** Con los símbolos de macOS («⌃⌥U»). */
  hotkey: string | null;
  provider: string;
  model: string;
  /** Qué leerá al ejecutarse («Usa: selección»); vacío si nada. */
  uses: string;
  /** Las fuentes entre las que elige el usuario (`{selection|clipboard}`), la primera por defecto. */
  sources: string[];
  /** Los campos que aparecen junto a la búsqueda al resaltarlo. */
  arguments: Argument[];
};

/** `{argument name="…" default="…"}` del prompt. */
export type Argument = { name: string; default: string | null };

export type State = {
  query: string;
  selected: number;
  /** Índice del campo de argumento con el foco; `null` = la búsqueda (o los radios, con `radio`). */
  field: number | null;
  /** El grupo de radios de fuente tiene el foco (`field` es `null`). */
  radio: boolean;
  /** Índice en `Row.sources` de la fuente elegida. */
  source: number;
  /** Lo escrito en cada campo del comando resaltado. */
  values: string[];
  /** Los campos vacíos sin default que bloquearon Enter. */
  marked: number[];
  /** Índice en `COMMAND_ACTIONS` del menú ⌘K abierto sobre la fila; `null` = cerrado. */
  menu: number | null;
  /** El comando que Eliminar pide confirmar; `null` = sin preguntar. */
  confirm: string | null;
};

/** Menú ⌘K sobre un comando: `id` es también el tipo del efecto que produce Enter. */
export const COMMAND_ACTIONS = [
  { id: "edit", label: "Editar" },
  { id: "duplicate", label: "Duplicar" },
  { id: "export", label: "Exportar" },
  { id: "delete", label: "Eliminar" },
] as const;

export type Key = { key: string; meta: boolean; ctrl: boolean; shift: boolean };

export type Effect =
  | { type: "launch"; id: string; arguments: Record<string, string>; source: string | null; review: boolean }
  | { type: "close" }
  | { type: "settings" }
  /** Abre el editor de comandos; `id: null` = comando nuevo. */
  | { type: "edit"; id: string | null }
  /** Abre el editor con una copia del comando, sin guardarla aún. */
  | { type: "duplicate"; id: string }
  /** Ya confirmado. */
  | { type: "delete"; id: string }
  | { type: "import" }
  /** Guarda en un JSON ese comando; `id: null` = todos. */
  | { type: "export"; id: string | null }
  | null;

/** Id de la fila fija «Ajustes» (`launcher::SETTINGS_ROW` en Rust). */
export const SETTINGS_ROW = "zapdos:ajustes";
/** Id de la fila fija «Crear comando» (`launcher::CREATE_ROW` en Rust). */
export const CREATE_ROW = "zapdos:crear";
/** Id de la fila fija «Importar comandos» (`launcher::IMPORT_ROW` en Rust). */
export const IMPORT_ROW = "zapdos:importar";
/** Id de la fila fija «Exportar comandos» (`launcher::EXPORT_ROW` en Rust). */
export const EXPORT_ROW = "zapdos:exportar";

/** Cómo nombra el launcher cada fuente de `Row.sources`. */
export const SOURCE_LABEL: Record<string, string> = { selection: "Selección", clipboard: "Portapapeles" };

export const initial: State = {
  query: "",
  selected: 0,
  field: null,
  radio: false,
  source: 0,
  values: [],
  marked: [],
  menu: null,
  confirm: null,
};

/** Al abrir: el atajo de un comando con argumentos lo resalta con el foco en su primer campo. */
export function opened(rows: Row[], highlight: string | null): State {
  const i = rows.findIndex((r) => r.id === highlight);
  return i < 0 ? initial : { ...initial, selected: i, field: 0 };
}

/** El texto del campo con el foco: la búsqueda o un argumento. */
export function typed(s: State, text: string): State {
  const f = s.field;
  if (f === null) return { ...initial, query: text };
  const values = [...s.values];
  values[f] = text;
  return { ...s, values, marked: s.marked.filter((m) => m !== f) };
}

/** Un botón del pie: `keys` son los glifos de cada tecla; `key`/`meta`, lo que envía al pulsarlo. */
export type Hint = { label: string; keys: string[]; key: string; meta?: boolean };

const ENTER_LABEL: Record<string, string> = {
  [CREATE_ROW]: "Crear comando",
  [SETTINGS_ROW]: "Abrir Ajustes",
  [IMPORT_ROW]: "Importar",
  [EXPORT_ROW]: "Exportar",
};

/** Las acciones que `onKey` atendería ahora: el pie no anuncia teclas que no hacen nada. */
export function hints(s: State, rows: Row[]): Hint[] {
  if (s.confirm !== null) return [];
  if (s.menu !== null) {
    return [
      { label: "Elegir", keys: ["↵"], key: "Enter" },
      { label: "Cerrar menú", keys: ["esc"], key: "Escape" },
    ];
  }
  const row = rows[s.selected];
  const command = !!row?.model;
  const out: Hint[] = [];
  if (row) out.push({ label: ENTER_LABEL[row.id] ?? "Ejecutar", keys: ["↵"], key: "Enter" });
  if (command) out.push({ label: "Sin acción", keys: ["⌘", "↵"], key: "Enter", meta: true });
  if (row?.arguments.length) out.push({ label: "Argumentos", keys: ["⇥"], key: "Tab" });
  else if (row?.sources.length) out.push({ label: "Fuente", keys: ["⇥"], key: "Tab" });
  if (command && s.field === null && !s.radio) out.push({ label: "Acciones", keys: ["⌘", "K"], key: "k", meta: true });
  if (row?.id !== SETTINGS_ROW) out.push({ label: "Ajustes", keys: ["⌘", ","], key: ",", meta: true });
  const esc = s.field !== null || s.radio ? "Volver" : s.query ? "Limpiar" : "Cerrar";
  out.push({ label: esc, keys: ["esc"], key: "Escape" });
  return out;
}

/** `handled`: la tecla es del launcher (preventDefault). */
export function onKey(s: State, rows: Row[], k: Key): { state: State; effect: Effect; handled: boolean } {
  const done = (state: State, effect: Effect = null) => ({ state, effect, handled: true });
  const row = rows[s.selected];
  const args = row?.arguments ?? [];
  const sources = row?.sources ?? [];
  // Otra fila resaltada: sus campos empiezan vacíos.
  const select = (i: number) => done({ ...initial, query: s.query, selected: i });
  const cmdK = k.meta && k.key === "k";
  if (s.confirm !== null) {
    const closed = { ...s, confirm: null };
    if (k.key === "Enter") return done(closed, { type: "delete", id: s.confirm });
    if (k.key === "Escape") return done(closed);
    return done(s);
  }
  if (s.menu !== null) {
    const n = COMMAND_ACTIONS.length;
    const closed = { ...s, menu: null };
    if (k.key === "ArrowDown") return done({ ...s, menu: Math.min(s.menu + 1, n - 1) });
    if (k.key === "ArrowUp") return done({ ...s, menu: Math.max(s.menu - 1, 0) });
    if (k.key === "Escape" || cmdK) return done(closed);
    if (k.key === "Enter") {
      const action = COMMAND_ACTIONS[s.menu].id;
      if (action === "delete") return done({ ...closed, confirm: row.id });
      return done(closed, { type: action, id: row.id });
    }
    return done(s);
  }
  // Solo sobre un comando (las filas fijas no tienen modelo) y desde la búsqueda.
  if (cmdK) return done(row?.model && s.field === null && !s.radio ? { ...s, menu: 0 } : s);
  // Con el foco en los radios, ←/→ y espacio cambian la fuente.
  if (s.radio && sources.length && [" ", "ArrowLeft", "ArrowRight"].includes(k.key)) {
    const n = sources.length;
    return done({ ...s, source: (s.source + (k.key === "ArrowLeft" ? n - 1 : 1)) % n });
  }
  if (k.key === "ArrowDown" || (k.ctrl && k.key === "n")) {
    return select(Math.min(s.selected + 1, rows.length - 1));
  }
  if (k.key === "ArrowUp" || (k.ctrl && k.key === "p")) return select(Math.max(s.selected - 1, 0));
  if (k.meta && k.key === ",") return done(s, { type: "settings" });
  if (k.key === "Escape") {
    if (s.field !== null || s.radio) return done({ ...s, field: null, radio: false });
    if (s.query) return done({ ...s, query: "", selected: 0 });
    return done(s, { type: "close" });
  }
  if (k.key === "Tab") {
    // La búsqueda va primero, luego los radios de fuente y después los argumentos; al final
    // vuelve a la búsqueda.
    const stops: (number | "source" | null)[] = [
      null,
      ...(sources.length ? (["source"] as const) : []),
      ...args.map((_, i) => i),
    ];
    if (stops.length < 2) return done(s);
    const at = stops.indexOf(s.radio ? "source" : s.field);
    const next = stops[(at + (k.shift ? stops.length - 1 : 1)) % stops.length];
    return done({ ...s, field: typeof next === "number" ? next : null, radio: next === "source" });
  }
  if (k.key === "Enter" && row?.id === CREATE_ROW) return done(s, { type: "edit", id: null });
  if (k.key === "Enter" && row?.id === SETTINGS_ROW) return done(s, { type: "settings" });
  if (k.key === "Enter" && row?.id === IMPORT_ROW) return done(s, { type: "import" });
  if (k.key === "Enter" && row?.id === EXPORT_ROW) return done(s, { type: "export", id: null });
  if (k.key === "Enter" && row) {
    const value = (i: number) => s.values[i] ?? "";
    const marked = args.flatMap((a, i) => (!value(i) && a.default === null ? [i] : []));
    if (marked.length) return done({ ...s, marked, field: marked[0] });
    const values = Object.fromEntries(args.map((a, i) => [a.name, value(i)]));
    const source = sources[s.source] ?? null;
    return done(s, { type: "launch", id: row.id, arguments: values, source, review: k.meta });
  }
  if (k.key === "Enter") return done(s);
  return { state: s, effect: null, handled: false };
}
