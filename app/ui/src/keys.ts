// Sin React: lo prueba `keys.test.ts`.

/** Espejo de `zapdos_core::launcher::RowKind`. */
export type RowKind = "command" | "draft" | "application" | "notes" | "clipboard" | "create" | "import" | "export" | "settings";

/** Lo que `launch` envía a Rust (`zapdos_core::launcher::Choice`, escrito a mano como espejo). */
export type Choice =
  | { type: "run"; id: string; arguments: Record<string, string>; source: string | null }
  | { type: "chat" }
  | { type: "application"; id: string }
  | { type: "notes" }
  | { type: "paste"; entry: string; action: "paste" | "plain" | "copy" }
  | { type: "import" }
  | { type: "export"; command: string | null };

/** Espejo a mano de `zapdos_core::drafts::Key`. */
export type DraftKey = { type: "command"; id: string } | { type: "copy"; from: string } | { type: "new" };

/** Una fila tal como la envía Rust (`launcher::Row`). */
export type Row = {
  id: string;
  title: string;
  /** Con los símbolos de macOS («⌃⌥U»). */
  hotkey: string | null;
  provider: string;
  model: string;
  /** Claves de `USES`. */
  uses: string[];
  /** Las fuentes entre las que elige el usuario (`{selection|clipboard}`), la primera por defecto. */
  sources: string[];
  arguments: Argument[];
  /** Solo en la primera fila de cada sección. */
  section: string | null;
  /** Solo con `kind: "draft"`. */
  draft: DraftKey | null;
  kind: RowKind;
  /** La etiqueta de la acción de Enter sobre la fila («Ejecutar», «Abrir borrador»…). */
  enter: string;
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
  values: string[];
  /** Los campos vacíos sin default que bloquearon Enter. */
  marked: number[];
  /** Sus teclas son del `Popup`; `null`: cerrado. */
  menu: Menu | null;
};

export type MenuItem = {
  id: "run" | "review" | "edit" | "duplicate" | "export" | "delete" | "settings" | "draft" | "discard";
  label: string;
  icon: string;
  keys?: string[];
  group: number;
  confirm?: { text: string; yes: string };
};

export const COMMAND_ACTIONS: MenuItem[] = [
  { id: "run", label: "Ejecutar", icon: "play", keys: ["↵"], group: 0 },
  { id: "review", label: "Ejecutar sin acción", icon: "eye", keys: ["⌘", "↵"], group: 0 },
  { id: "edit", label: "Editar", icon: "edit", keys: ["⌘", "E"], group: 1 },
  { id: "duplicate", label: "Duplicar", icon: "copy", group: 1 },
  { id: "export", label: "Exportar", icon: "export", group: 1 },
  { id: "delete", label: "Eliminar", icon: "trash", group: 2 },
  { id: "settings", label: "Ajustes", icon: "settings", keys: ["⌘", ","], group: 3 },
];

export const DRAFT_ACTIONS: MenuItem[] = [
  { id: "draft", label: "Abrir borrador", icon: "edit", keys: ["↵"], group: 0 },
  { id: "discard", label: "Descartar borrador", icon: "trash", group: 1 },
  { id: "settings", label: "Ajustes", icon: "settings", keys: ["⌘", ","], group: 2 },
];

export function menuItems(query: string, row: Row | undefined): MenuItem[] {
  const q = query.trim().toLowerCase();
  return (row?.kind === "draft" ? DRAFT_ACTIONS : COMMAND_ACTIONS)
    .filter((a) => a.label.toLowerCase().includes(q))
    .map((a) => (a.id === "delete" ? { ...a, confirm: { text: `¿Eliminar «${row?.title ?? ""}»? No se puede deshacer.`, yes: "Eliminar" } } : a));
}

/** No da la vuelta: se detiene en el primero y el último. */
export function step(at: number, count: number, delta: number): number {
  return Math.max(0, Math.min(at + delta, count - 1));
}

export type Nav = { at: number; effect: "pick" | "close" | null };

/** ⌘Enter (`meta`) es de la vista, no de la lista. `null`: otra tecla, que es del campo de
 * búsqueda. */
export function navigate(at: number, count: number, key: string, meta = false): Nav | null {
  if (key === "ArrowDown") return { at: step(at, count, 1), effect: null };
  if (key === "ArrowUp") return { at: step(at, count, -1), effect: null };
  if (key === "Enter") return meta ? null : { at, effect: count ? "pick" : null };
  if (key === "Escape") return { at, effect: "close" };
  return null;
}

export type Menu = { at: number; query: string; confirming: boolean };
export const MENU: Menu = { at: 0, query: "", confirming: false };

/** `menu: null`: cerrado. */
export type Step = { menu: Menu | null; pick: number | null };

export const menuSearch = (m: Menu, query: string): Menu => ({ ...m, query, at: 0 });

/** Para los atajos que saltan directo a confirmar. */
export const menuAsk = <M extends Menu>(m: M, at: number): M => ({ ...m, at, confirming: true });

export function menuPick(m: Menu, at: number, ask: boolean): Step {
  return ask ? { menu: menuAsk(m, at), pick: null } : { menu: { ...m, at }, pick: at };
}

/** `ask`: la opción resaltada pide confirmar. `null`: otra tecla, que es del filtro del menú. */
export function menuKey(m: Menu, count: number, key: string, ask = false): Step | null {
  if (m.confirming) {
    if (key === "Enter") return { menu: { ...m, confirming: false }, pick: m.at };
    return { menu: key === "Escape" ? null : m, pick: null };
  }
  const nav = navigate(m.at, count, key);
  if (!nav) return null;
  if (nav.effect === "close") return { menu: null, pick: null };
  if (nav.effect === "pick") return menuPick(m, m.at, ask);
  return { menu: { ...m, at: nav.at }, pick: null };
}

export type Key = { key: string; meta: boolean; ctrl: boolean; shift: boolean };

export type Effect =
  | { type: "launch"; id: string; arguments: Record<string, string>; source: string | null; review: boolean }
  | { type: "close" }
  | { type: "settings" }
  /** `id: null`: comando nuevo. */
  | { type: "edit"; id: string | null }
  /** Sin guardar la copia aún. */
  | { type: "duplicate"; id: string }
  /** Ya confirmado. */
  | { type: "delete"; id: string }
  | { type: "import" }
  | { type: "application"; id: string }
  | { type: "notes" }
  /** Una vista dentro del launcher, no una ventana como Notes. */
  | { type: "clipboard" }
  | { type: "draft"; key: DraftKey }
  /** Lo borra también del disco. */
  | { type: "discard"; key: DraftKey }
  | { type: "chat"; text: string }
  /** `id: null`: todos. */
  | { type: "export"; id: string | null }
  | null;

export const SOURCE_LABEL: Record<string, string> = { selection: "Selección", clipboard: "Portapapeles" };

export const USES: Record<string, { icons: string[]; label: string }> = {
  selection: { icons: ["ibeam"], label: "Usa la selección" },
  clipboard: { icons: ["scissors"], label: "Usa el portapapeles" },
  either: { icons: ["ibeam", "scissors"], label: "Usa la selección o el portapapeles" },
  argument: { icons: ["input"], label: "Recibe argumentos" },
};

export const initial: State = {
  query: "",
  selected: 0,
  field: null,
  radio: false,
  source: 0,
  values: [],
  marked: [],
  menu: null,
};

/** Al abrir: el atajo de un comando con argumentos lo resalta con el foco en su primer campo. */
export function opened(rows: Row[], highlight: string | null): State {
  const i = rows.findIndex((r) => r.id === highlight);
  return i < 0 ? initial : { ...initial, selected: i, field: 0 };
}

export function typed(s: State, text: string): State {
  const f = s.field;
  if (f === null) return { ...initial, query: text };
  const values = [...s.values];
  values[f] = text;
  return { ...s, values, marked: s.marked.filter((m) => m !== f) };
}

/** `keys`: los glifos de cada tecla; `key`/`meta`: lo que envía al pulsarlo. */
export type Hint = { label: string; keys: string[]; key: string; meta?: boolean };

/** Las filas fijas no tienen modelo: sin menú ⌘K. */
const hasMenu = (row: Row | undefined) => row?.kind === "command" || row?.kind === "draft";

/** Con el menú o una confirmación abiertos, nada: tienen sus propias teclas. */
export function hints(s: State, rows: Row[]): Hint[] {
  if (s.menu !== null) return [];
  const row = rows[s.selected];
  const out: Hint[] = [];
  if (row) out.push({ label: row.enter, keys: ["↵"], key: "Enter" });
  if (hasMenu(row) && s.field === null && !s.radio) out.push({ label: "Acciones", keys: ["⌘", "K"], key: "k", meta: true });
  return out;
}

export type Result = { state: State; effect: Effect; handled: boolean };

const done = (state: State, effect: Effect = null): Result => ({ state, effect, handled: true });

function launchRow(s: State, row: Row, review: boolean): Result {
  const value = (i: number) => s.values[i] ?? "";
  const marked = row.arguments.flatMap((a, i) => (!value(i) && a.default === null ? [i] : []));
  if (marked.length) return done({ ...s, marked, field: marked[0], radio: false });
  const values = Object.fromEntries(row.arguments.map((a, i) => [a.name, value(i)]));
  const source = row.sources[s.source] ?? null;
  return done(s, { type: "launch", id: row.id, arguments: values, source, review });
}

/** `action` ya viene confirmada, si lo pide. */
export function pickAction(s: State, rows: Row[], action: MenuItem["id"]): Result {
  const row = rows[s.selected];
  const closed = { ...s, menu: null };
  // Las filas pudieron cambiar con el menú abierto: sin fila (o sin Borrador) no hay nada que hacer.
  if (!row) return done(closed);
  if (action === "draft" || action === "discard") return done(closed, row.draft ? { type: action, key: row.draft } : null);
  if (action === "run" || action === "review") return launchRow(closed, row, action === "review");
  if (action === "settings") return done(closed, { type: "settings" });
  return done(closed, { type: action, id: row.id });
}

/** `handled`: la tecla es del launcher (preventDefault). Con el menú ⌘K abierto solo lo son ⌘K y
 * ⌘E: el resto es del `Popup`. */
export function onKey(s: State, rows: Row[], k: Key): Result {
  const row = rows[s.selected];
  const args = row?.arguments ?? [];
  const sources = row?.sources ?? [];
  // Otra fila resaltada: sus campos empiezan vacíos.
  const select = (i: number) => done({ ...initial, query: s.query, selected: i });
  const cmdK = k.meta && k.key === "k";
  // El atajo de «Editar» del menú ⌘K vale también con el menú abierto.
  const cmdE = k.meta && k.key === "e";
  const onCommand = row?.kind === "command" && s.field === null && !s.radio;
  if (s.menu !== null) {
    if (cmdK) return done({ ...s, menu: null });
    if (cmdE && onCommand && !s.menu.confirming) return done({ ...s, menu: null }, { type: "edit", id: row.id });
    return { state: s, effect: null, handled: false };
  }
  if (cmdK) return done(hasMenu(row) && s.field === null && !s.radio ? { ...s, menu: MENU } : s);
  if (cmdE) return done(s, onCommand ? { type: "edit", id: row.id } : null);
  if (s.radio && sources.length && [" ", "ArrowLeft", "ArrowRight"].includes(k.key)) {
    const n = sources.length;
    return done({ ...s, source: (s.source + (k.key === "ArrowLeft" ? n - 1 : 1)) % n });
  }
  if (k.key === "ArrowDown" || (k.ctrl && k.key === "n")) {
    return select(step(s.selected, rows.length, 1));
  }
  if (k.key === "ArrowUp" || (k.ctrl && k.key === "p")) return select(step(s.selected, rows.length, -1));
  if (k.meta && k.key === ",") return done(s, { type: "settings" });
  if (k.key === "Escape") {
    if (s.field !== null || s.radio) return done({ ...s, field: null, radio: false });
    if (s.query) return done({ ...s, query: "", selected: 0 });
    return done(s, { type: "close" });
  }
  if (k.key === "Tab") {
    const stops: (number | "source" | null)[] = [
      null,
      ...(sources.length ? (["source"] as const) : []),
      ...args.map((_, i) => i),
    ];
    if (stops.length < 2) return done(s, k.shift ? null : { type: "chat", text: s.query });
    const at = stops.indexOf(s.radio ? "source" : s.field);
    const next = stops[(at + (k.shift ? stops.length - 1 : 1)) % stops.length];
    return done({ ...s, field: typeof next === "number" ? next : null, radio: next === "source" });
  }
  const byKind: Partial<Record<RowKind, Effect>> = {
    draft: row?.draft ? { type: "draft", key: row.draft } : null,
    create: { type: "edit", id: null },
    settings: { type: "settings" },
    import: { type: "import" },
    application: row ? { type: "application", id: row.id } : null,
    notes: { type: "notes" },
    clipboard: { type: "clipboard" },
    export: { type: "export", id: null },
  };
  if (k.key === "Enter" && row && row.kind in byKind) return done(s, byKind[row.kind]);
  if (k.key === "Enter" && row) return launchRow(s, row, k.meta);
  if (k.key === "Enter") return done(s);
  return { state: s, effect: null, handled: false };
}
