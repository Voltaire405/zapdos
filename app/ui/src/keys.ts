// Estado de teclado del launcher, sin React: lo prueba `keys.test.ts`.

/** Una fila tal como la envía Rust (`launcher::Row`). */
export type Row = {
  id: string;
  /** `command`, o una fila fija del launcher (`create`: «Crear comando»). */
  kind: "command" | "create";
  title: string;
  /** Con los símbolos de macOS («⌃⌥U»). */
  hotkey: string | null;
  provider: string;
  model: string;
  state: "ready" | "needs_argument";
  /** Qué leerá al ejecutarse («Usa: selección»); vacío si nada. */
  uses: string;
  /** El comando acepta argumento: Tab abre el campo. */
  argument: boolean;
};

export type State = {
  query: string;
  selected: number;
  /** Id del comando cuyo argumento se está escribiendo. */
  argumentFor: string | null;
  argument: string;
  /** Índice en `COMMAND_ACTIONS` del menú ⌘K abierto sobre la fila; `null` = cerrado. */
  menu: number | null;
};

/** Menú ⌘K sobre un comando: `id` es también el tipo del efecto que produce Enter. */
export const COMMAND_ACTIONS = [{ id: "edit", label: "Editar" }] as const;

export type Key = { key: string; meta: boolean; ctrl: boolean };

export type Effect =
  | { type: "launch"; id: string; argument: string | null; review: boolean }
  | { type: "close" }
  | { type: "settings" }
  /** Abre el editor de comandos; `id: null` = comando nuevo. */
  | { type: "edit"; id: string | null }
  | null;

export const initial: State = { query: "", selected: 0, argumentFor: null, argument: "", menu: null };

/** El texto del campo: la búsqueda o, tras Tab, el argumento. */
export function typed(s: State, text: string): State {
  return s.argumentFor ? { ...s, argument: text } : { ...s, query: text, selected: 0 };
}

/** `handled`: la tecla es del launcher (preventDefault). */
export function onKey(s: State, rows: Row[], k: Key): { state: State; effect: Effect; handled: boolean } {
  const done = (state: State, effect: Effect = null) => ({ state, effect, handled: true });
  const row = rows[s.selected];
  const withArgument = (r: Row) => done({ ...s, argumentFor: r.id, argument: "" });
  const cmdK = k.meta && k.key === "k";
  if (s.menu !== null) {
    const n = COMMAND_ACTIONS.length;
    const closed = { ...s, menu: null };
    if (k.key === "ArrowDown") return done({ ...s, menu: Math.min(s.menu + 1, n - 1) });
    if (k.key === "ArrowUp") return done({ ...s, menu: Math.max(s.menu - 1, 0) });
    if (k.key === "Escape" || cmdK) return done(closed);
    if (k.key === "Enter") return done(closed, { type: COMMAND_ACTIONS[s.menu].id, id: row.id });
    return done(s);
  }
  if (cmdK) return done(row?.kind === "command" && !s.argumentFor ? { ...s, menu: 0 } : s);
  if (k.key === "ArrowDown" || (k.ctrl && k.key === "n")) {
    return done({ ...s, selected: Math.min(s.selected + 1, rows.length - 1) });
  }
  if (k.key === "ArrowUp" || (k.ctrl && k.key === "p")) {
    return done({ ...s, selected: Math.max(s.selected - 1, 0) });
  }
  if (k.meta && k.key === ",") return done(s, { type: "settings" });
  if (k.key === "Escape") {
    if (s.argumentFor) return done({ ...s, argumentFor: null, argument: "" });
    if (s.query) return done({ ...s, query: "", selected: 0 });
    return done(s, { type: "close" });
  }
  if (k.key === "Tab") return row?.argument && !s.argumentFor ? withArgument(row) : done(s);
  if (k.key === "Enter") {
    if (row?.kind === "create" && !s.argumentFor) return done(s, { type: "edit", id: null });
    if (s.argumentFor) {
      return done(s, { type: "launch", id: s.argumentFor, argument: s.argument, review: k.meta });
    }
    if (row?.state === "ready") {
      return done(s, { type: "launch", id: row.id, argument: null, review: k.meta });
    }
    return row?.state === "needs_argument" ? withArgument(row) : done(s);
  }
  return { state: s, effect: null, handled: false };
}
