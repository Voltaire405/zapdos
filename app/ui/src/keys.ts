// Estado de teclado del launcher, sin React: lo prueba `keys.test.ts`.

/** La clase de una fila (`zapdos_core::launcher::RowKind`): de ella decide Enter. */
export type RowKind = "command" | "draft" | "notes" | "clipboard" | "create" | "import" | "export" | "settings";

/** Lo que `launch` envía a Rust (`zapdos_core::launcher::Choice`, escrito a mano como espejo). */
export type Choice =
  | { type: "run"; id: string; arguments: Record<string, string>; source: string | null }
  | { type: "chat" }
  | { type: "notes" }
  | { type: "paste"; entry: string; action: "paste" | "plain" | "copy" }
  | { type: "import" }
  | { type: "export"; command: string | null };

/** La clave de un Borrador (`zapdos_core::drafts::Key`, espejo a mano): editar un comando,
 * duplicarlo o el comando nuevo. */
export type DraftKey = { type: "command"; id: string } | { type: "copy"; from: string } | { type: "new" };

/** Una fila tal como la envía Rust (`launcher::Row`). */
export type Row = {
  id: string;
  title: string;
  /** Con los símbolos de macOS («⌃⌥U»). */
  hotkey: string | null;
  provider: string;
  model: string;
  /** Los tipos de entrada que usa (`USES`); vacío si ninguno. */
  uses: string[];
  /** Las fuentes entre las que elige el usuario (`{selection|clipboard}`), la primera por defecto. */
  sources: string[];
  /** Los campos que aparecen junto a la búsqueda al resaltarlo. */
  arguments: Argument[];
  /** El encabezado sobre esta fila («Borradores», «Sugerencias», «Comandos»); solo en la primera de cada sección. */
  section: string | null;
  /** La clave del Borrador si la fila es uno (`kind: "draft"`); Enter lo abre en el editor. */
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
  /** Lo escrito en cada campo del comando resaltado. */
  values: string[];
  /** Los campos vacíos sin default que bloquearon Enter. */
  marked: number[];
  /** El menú ⌘K abierto sobre la fila (sus teclas son del `Popup`); `null` = cerrado. */
  menu: Menu | null;
};

/** Una acción del menú ⌘K: icono (`Glyph`), atajo y grupo (los grupos se separan con una línea).
 * `confirm`: elegirla pregunta antes (Eliminar). */
export type MenuItem = {
  id: "run" | "review" | "edit" | "duplicate" | "export" | "delete" | "settings" | "draft" | "discard";
  label: string;
  icon: string;
  keys?: string[];
  group: number;
  confirm?: { text: string; yes: string };
};

/** Menú ⌘K sobre un comando, al estilo Raycast: ejecutar, gestionar el comando, eliminar y Ajustes. */
export const COMMAND_ACTIONS: MenuItem[] = [
  { id: "run", label: "Ejecutar", icon: "play", keys: ["↵"], group: 0 },
  { id: "review", label: "Ejecutar sin acción", icon: "eye", keys: ["⌘", "↵"], group: 0 },
  { id: "edit", label: "Editar", icon: "edit", keys: ["⌘", "E"], group: 1 },
  { id: "duplicate", label: "Duplicar", icon: "copy", group: 1 },
  { id: "export", label: "Exportar", icon: "export", group: 1 },
  { id: "delete", label: "Eliminar", icon: "trash", group: 2 },
  { id: "settings", label: "Ajustes", icon: "settings", keys: ["⌘", ","], group: 3 },
];

/** Menú ⌘K sobre un Borrador: abrirlo, descartarlo y Ajustes. */
export const DRAFT_ACTIONS: MenuItem[] = [
  { id: "draft", label: "Abrir borrador", icon: "edit", keys: ["↵"], group: 0 },
  { id: "discard", label: "Descartar borrador", icon: "trash", group: 1 },
  { id: "settings", label: "Ajustes", icon: "settings", keys: ["⌘", ","], group: 2 },
];

/** Las acciones del menú de `row` (las de un Borrador si lo es) que coinciden con lo escrito en su búsqueda. */
export function menuItems(query: string, row: Row | undefined): MenuItem[] {
  const q = query.trim().toLowerCase();
  return (row?.kind === "draft" ? DRAFT_ACTIONS : COMMAND_ACTIONS)
    .filter((a) => a.label.toLowerCase().includes(q))
    .map((a) => (a.id === "delete" ? { ...a, confirm: { text: `¿Eliminar «${row?.title ?? ""}»? No se puede deshacer.`, yes: "Eliminar" } } : a));
}

/** Mueve el resaltado `delta` filas y se detiene en el primero y el último: no da la vuelta. */
export function step(at: number, count: number, delta: number): number {
  return Math.max(0, Math.min(at + delta, count - 1));
}

/** Lo que una tecla hace en una lista: dónde queda el resaltado y, si acaso, un efecto. */
export type Nav = { at: number; effect: "pick" | "close" | null };

/** ↑/↓ mueven el resaltado (sin dar la vuelta), Enter elige y Esc cierra; con la lista vacía Enter
 * no elige, y ⌘Enter (`meta`) es de la vista, no de la lista. `null` = otra tecla, que es del
 * campo de búsqueda de la lista. */
export function navigate(at: number, count: number, key: string, meta = false): Nav | null {
  if (key === "ArrowDown") return { at: step(at, count, 1), effect: null };
  if (key === "ArrowUp") return { at: step(at, count, -1), effect: null };
  if (key === "Enter") return meta ? null : { at, effect: count ? "pick" : null };
  if (key === "Escape") return { at, effect: "close" };
  return null;
}

/** El menú emergente de una vista: el resaltado, lo escrito en su filtro y si pregunta «¿seguro?». */
export type Menu = { at: number; query: string; confirming: boolean };
export const MENU: Menu = { at: 0, query: "", confirming: false };

/** Lo que una tecla o un clic hacen en un menú: cómo queda (`null` = cerrado) y qué opción se elige. */
export type Step = { menu: Menu | null; pick: number | null };

/** Lo escrito en el filtro: resalta la primera coincidencia. */
export const menuSearch = (m: Menu, query: string): Menu => ({ ...m, query, at: 0 });

/** El menú `m` ya preguntando «¿seguro?» sobre la opción `at` (atajos que saltan directo a confirmar). */
export const menuAsk = <M extends Menu>(m: M, at: number): M => ({ ...m, at, confirming: true });

/** Elegir la opción `at` (Enter o clic); si pide confirmación (`ask`), antes pregunta. */
export function menuPick(m: Menu, at: number, ask: boolean): Step {
  return ask ? { menu: menuAsk(m, at), pick: null } : { menu: { ...m, at }, pick: at };
}

/** Una tecla en un menú de `count` opciones, sobre `navigate`. Preguntando: Enter confirma, Esc
 * cancela (y cierra) y cualquier otra tecla no hace nada. `ask`: la opción resaltada pide confirmar.
 * `null` = otra tecla, que es del filtro del menú. */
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
  /** Abre el editor de comandos; `id: null` = comando nuevo. */
  | { type: "edit"; id: string | null }
  /** Abre el editor con una copia del comando, sin guardarla aún. */
  | { type: "duplicate"; id: string }
  /** Ya confirmado. */
  | { type: "delete"; id: string }
  | { type: "import" }
  /** La fila «Zapdos Notes»: abre la ventana de notas. */
  | { type: "notes" }
  /** La fila «Historial del portapapeles»: su vista, dentro del launcher. */
  | { type: "clipboard" }
  /** Enter sobre un Borrador: abre el editor con él. */
  | { type: "draft"; key: DraftKey }
  /** ⌘K → Descartar borrador: lo quita de la lista y del disco. */
  | { type: "discard"; key: DraftKey }
  /** Tab sobre una fila sin campos: abre el chat con lo escrito en la búsqueda como borrador. */
  | { type: "chat"; text: string }
  /** Guarda en un JSON ese comando; `id: null` = todos. */
  | { type: "export"; id: string | null }
  | null;

/** Cómo nombra el launcher cada fuente de `Row.sources`. */
export const SOURCE_LABEL: Record<string, string> = { selection: "Selección", clipboard: "Portapapeles" };

/** El badge de cada tipo de entrada de `Row.uses`: iconos (`Glyph`) y pista al pasar el ratón. */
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

/** Si la fila tiene menú ⌘K: los comandos (las filas fijas no tienen modelo) y los Borradores. */
const hasMenu = (row: Row | undefined) => row?.kind === "command" || row?.kind === "draft";

/** El pie, al estilo Raycast: la acción de Enter y, sobre un comando, Acciones (⌘K). El resto vive
 * en el menú ⌘K. Con el menú o una confirmación abiertos, nada: tienen sus propias teclas. */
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

/** Ejecutar `row` (Enter, ⌘Enter o desde el menú): sin un argumento obligatorio, lo marca y le da el foco. */
function launchRow(s: State, row: Row, review: boolean): Result {
  const value = (i: number) => s.values[i] ?? "";
  const marked = row.arguments.flatMap((a, i) => (!value(i) && a.default === null ? [i] : []));
  if (marked.length) return done({ ...s, marked, field: marked[0], radio: false });
  const values = Object.fromEntries(row.arguments.map((a, i) => [a.name, value(i)]));
  const source = row.sources[s.source] ?? null;
  return done(s, { type: "launch", id: row.id, arguments: values, source, review });
}

/** Elegir `action` en el menú ⌘K (ya confirmada, si la pide): lo cierra y hace lo que dice sobre la fila resaltada. */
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

/** `handled`: la tecla es del launcher (preventDefault). Con el menú ⌘K abierto solo ⌘K es suyo
 * (lo cierra): el resto es del `Popup`. */
export function onKey(s: State, rows: Row[], k: Key): Result {
  const row = rows[s.selected];
  const args = row?.arguments ?? [];
  const sources = row?.sources ?? [];
  // Otra fila resaltada: sus campos empiezan vacíos.
  const select = (i: number) => done({ ...initial, query: s.query, selected: i });
  const cmdK = k.meta && k.key === "k";
  // El atajo de «Editar» del menú ⌘K, con o sin el menú abierto: solo sobre un comando y desde la búsqueda.
  const cmdE = k.meta && k.key === "e";
  const onCommand = row?.kind === "command" && s.field === null && !s.radio;
  if (s.menu !== null) {
    if (cmdK) return done({ ...s, menu: null });
    if (cmdE && onCommand && !s.menu.confirming) return done({ ...s, menu: null }, { type: "edit", id: row.id });
    return { state: s, effect: null, handled: false };
  }
  // Solo sobre un comando o un Borrador y desde la búsqueda.
  if (cmdK) return done(hasMenu(row) && s.field === null && !s.radio ? { ...s, menu: MENU } : s);
  if (cmdE) return done(s, onCommand ? { type: "edit", id: row.id } : null);
  // Con el foco en los radios, ←/→ y espacio cambian la fuente.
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
    // La búsqueda va primero, luego los radios de fuente y después los argumentos; al final
    // vuelve a la búsqueda.
    const stops: (number | "source" | null)[] = [
      null,
      ...(sources.length ? (["source"] as const) : []),
      ...args.map((_, i) => i),
    ];
    // Sin campos entre los que saltar, Tab avanza al chat.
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
    notes: { type: "notes" },
    clipboard: { type: "clipboard" },
    export: { type: "export", id: null },
  };
  if (k.key === "Enter" && row && row.kind in byKind) return done(s, byKind[row.kind]);
  if (k.key === "Enter" && row) return launchRow(s, row, k.meta);
  if (k.key === "Enter") return done(s);
  return { state: s, effect: null, handled: false };
}
