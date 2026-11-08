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
  /** Los campos que aparecen junto a la búsqueda al resaltarlo. */
  arguments: Argument[];
};

/** `{argument name="…" default="…"}` del prompt. */
export type Argument = { name: string; default: string | null };

export type State = {
  query: string;
  selected: number;
  /** Índice del campo de argumento con el foco; `null` = la búsqueda. */
  field: number | null;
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
  | { type: "launch"; id: string; arguments: Record<string, string>; review: boolean }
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

export const initial: State = { query: "", selected: 0, field: null, values: [], marked: [], menu: null, confirm: null };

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

/** `handled`: la tecla es del launcher (preventDefault). */
export function onKey(s: State, rows: Row[], k: Key): { state: State; effect: Effect; handled: boolean } {
  const done = (state: State, effect: Effect = null) => ({ state, effect, handled: true });
  const row = rows[s.selected];
  const args = row?.arguments ?? [];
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
  if (cmdK) return done(row?.model && s.field === null ? { ...s, menu: 0 } : s);
  if (k.key === "ArrowDown" || (k.ctrl && k.key === "n")) {
    return select(Math.min(s.selected + 1, rows.length - 1));
  }
  if (k.key === "ArrowUp" || (k.ctrl && k.key === "p")) return select(Math.max(s.selected - 1, 0));
  if (k.meta && k.key === ",") return done(s, { type: "settings" });
  if (k.key === "Escape") {
    if (s.field !== null) return done({ ...s, field: null });
    if (s.query) return done({ ...s, query: "", selected: 0 });
    return done(s, { type: "close" });
  }
  if (k.key === "Tab") {
    if (!args.length) return done(s);
    // La búsqueda va antes del primer campo y después del último.
    const n = args.length + 1;
    const at = (s.field ?? -1) + 1 + (k.shift ? n - 1 : 1);
    const next = (at % n) - 1;
    return done({ ...s, field: next < 0 ? null : next });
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
    return done(s, { type: "launch", id: row.id, arguments: values, review: k.meta });
  }
  if (k.key === "Enter") return done(s);
  return { state: s, effect: null, handled: false };
}
