// Estado de teclado del launcher, sin React: lo prueba `keys.test.ts`.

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
  /** La clave del Borrador si la fila es uno (el id del comando, o `:nuevo`); Enter lo abre en el editor. */
  draft: string | null;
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
  /** Índice en `menuItems(menuQuery)` del menú ⌘K abierto sobre la fila; `null` = cerrado. */
  menu: number | null;
  /** Lo escrito en la búsqueda del menú ⌘K. */
  menuQuery: string;
  /** El comando que Eliminar pide confirmar; `null` = sin preguntar. */
  confirm: string | null;
};

/** Una acción del menú ⌘K: icono (`Glyph`), atajo y grupo (los grupos se separan con una línea). */
export type MenuItem = {
  id: "run" | "review" | "edit" | "duplicate" | "export" | "delete" | "settings" | "draft" | "discard";
  label: string;
  icon: string;
  keys?: string[];
  group: number;
};

/** Menú ⌘K sobre un comando, al estilo Raycast: ejecutar, gestionar el comando, eliminar y Ajustes. */
export const COMMAND_ACTIONS: MenuItem[] = [
  { id: "run", label: "Ejecutar", icon: "play", keys: ["↵"], group: 0 },
  { id: "review", label: "Ejecutar sin acción", icon: "eye", keys: ["⌘", "↵"], group: 0 },
  { id: "edit", label: "Editar", icon: "edit", group: 1 },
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

/** Las acciones del menú (las de un Borrador si `draft`) que coinciden con lo escrito en su búsqueda. */
export function menuItems(query: string, draft = false): MenuItem[] {
  const q = query.trim().toLowerCase();
  return (draft ? DRAFT_ACTIONS : COMMAND_ACTIONS).filter((a) => a.label.toLowerCase().includes(q));
}

/** Lo escrito en la búsqueda del menú ⌘K: resalta la primera coincidencia. */
export function menuTyped(s: State, text: string): State {
  return { ...s, menuQuery: text, menu: 0 };
}

/** Mueve el resaltado `delta` filas y se detiene en el primero y el último: no da la vuelta. */
export function step(at: number, count: number, delta: number): number {
  return Math.max(0, Math.min(at + delta, count - 1));
}

/** Lo que una tecla hace en una lista: dónde queda el resaltado y, si acaso, un efecto. */
export type Nav = { at: number; effect: "pick" | "close" | null };

/** ↑/↓ mueven el resaltado (sin dar la vuelta), Enter elige y Esc cierra; con la lista vacía Enter
 * no elige. `null` = otra tecla, que es del campo de búsqueda de la lista. */
export function navigate(at: number, count: number, key: string): Nav | null {
  if (key === "ArrowDown") return { at: step(at, count, 1), effect: null };
  if (key === "ArrowUp") return { at: step(at, count, -1), effect: null };
  if (key === "Enter") return { at, effect: count ? "pick" : null };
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

/** Elegir la opción `at` (Enter o clic); si pide confirmación (`ask`), antes pregunta. */
export function menuPick(m: Menu, at: number, ask: boolean): Step {
  return ask ? { menu: { ...m, at, confirming: true }, pick: null } : { menu: { ...m, at }, pick: at };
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
  /** Enter sobre un Borrador: abre el editor con él (`key`: el id del comando, o `:nuevo`). */
  | { type: "draft"; key: string }
  /** ⌘K → Descartar borrador: lo quita de la lista y del disco. */
  | { type: "discard"; key: string }
  /** Tab sobre una fila sin campos: abre el chat con lo escrito en la búsqueda como borrador. */
  | { type: "chat"; text: string }
  /** Guarda en un JSON ese comando; `id: null` = todos. */
  | { type: "export"; id: string | null }
  | null;

/** Id que manda `launch` para abrir el chat (`launcher::CHAT_ROW` en Rust). No es una fila. */
export const CHAT_ROW = "zapdos:chat";
/** Id de la fila fija «Ajustes» (`launcher::SETTINGS_ROW` en Rust). */
export const SETTINGS_ROW = "zapdos:ajustes";
/** Id de la fila fija «Zapdos Notes» (`launcher::NOTES_ROW` en Rust). */
export const NOTES_ROW = "zapdos:notas";
/** Id de la fila fija «Historial del portapapeles» (`launcher::CLIPBOARD_ROW` en Rust); `launch`
 * con este id pega o copia una entrada. */
export const CLIPBOARD_ROW = "zapdos:portapapeles";
/** Id de la fila fija «Crear comando» (`launcher::CREATE_ROW` en Rust). */
export const CREATE_ROW = "zapdos:crear";
/** Id de la fila fija «Importar comandos» (`launcher::IMPORT_ROW` en Rust). */
export const IMPORT_ROW = "zapdos:importar";
/** Id de la fila fija «Exportar comandos» (`launcher::EXPORT_ROW` en Rust). */
export const EXPORT_ROW = "zapdos:exportar";

/** La clave del Borrador del comando nuevo (`drafts::NEW` en Rust). */
export const NEW_DRAFT = ":nuevo";

/** El editor que abre un Borrador: nuevo, el de un comando o la copia de uno (`drafts::copy_key`). */
export function draftTarget(key: string): { id: string | null; from?: string } {
  if (key === NEW_DRAFT) return { id: null };
  const COPY = ":copia:";
  return key.startsWith(COPY) ? { id: null, from: key.slice(COPY.length) } : { id: key };
}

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
  menuQuery: "",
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
  [NOTES_ROW]: "Abrir Notes",
  [CLIPBOARD_ROW]: "Abrir historial",
  [IMPORT_ROW]: "Importar",
  [EXPORT_ROW]: "Exportar",
};

/** Si la fila tiene menú ⌘K: los comandos (las filas fijas no tienen modelo) y los Borradores. */
const hasMenu = (row: Row | undefined) => !!row && (!!row.model || row.draft != null);

/** El pie, al estilo Raycast: la acción de Enter y, sobre un comando, Acciones (⌘K). El resto vive
 * en el menú ⌘K. Con el menú o una confirmación abiertos, nada: tienen sus propias teclas. */
export function hints(s: State, rows: Row[]): Hint[] {
  if (s.confirm !== null || s.menu !== null) return [];
  const row = rows[s.selected];
  const out: Hint[] = [];
  if (row) out.push({ label: row.draft != null ? "Abrir borrador" : (ENTER_LABEL[row.id] ?? "Ejecutar"), keys: ["↵"], key: "Enter" });
  if (hasMenu(row) && s.field === null && !s.radio) out.push({ label: "Acciones", keys: ["⌘", "K"], key: "k", meta: true });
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
    const r = menuKey({ ...MENU, confirming: true }, 0, k.key)!;
    const closed = { ...s, confirm: null };
    if (r.pick !== null) return done(closed, { type: "delete", id: s.confirm });
    return done(r.menu ? s : closed);
  }
  // Ejecutar el comando resaltado (Enter, ⌘Enter o desde el menú): sin un argumento obligatorio,
  // lo marca y le da el foco.
  const launch = (st: State, review: boolean) => {
    const value = (i: number) => st.values[i] ?? "";
    const marked = args.flatMap((a, i) => (!value(i) && a.default === null ? [i] : []));
    if (marked.length) return done({ ...st, marked, field: marked[0], radio: false });
    const values = Object.fromEntries(args.map((a, i) => [a.name, value(i)]));
    const source = sources[st.source] ?? null;
    return done(st, { type: "launch", id: row.id, arguments: values, source, review });
  };
  if (s.menu !== null) {
    const items = menuItems(s.menuQuery, row?.draft != null);
    const closed = { ...s, menu: null, menuQuery: "" };
    if (cmdK) return done(closed);
    const r = menuKey({ ...MENU, at: s.menu, query: s.menuQuery }, items.length, k.key);
    if (r) {
      if (!r.menu) return done(closed);
      if (r.pick === null) return done({ ...s, menu: r.menu.at });
      const action = items[r.pick].id;
      if (action === "draft" || action === "discard") return done(closed, { type: action, key: row.draft! });
      if (action === "run" || action === "review") return launch(closed, action === "review");
      if (action === "settings") return done(closed, { type: "settings" });
      if (action === "delete") return done({ ...closed, confirm: row.id });
      return done(closed, { type: action, id: row.id });
    }
    // El resto lo escribe la búsqueda del menú.
    return { state: s, effect: null, handled: false };
  }
  // Solo sobre un comando o un Borrador y desde la búsqueda.
  if (cmdK) return done(hasMenu(row) && s.field === null && !s.radio ? { ...s, menu: 0 } : s);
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
  if (k.key === "Enter" && row?.draft != null) return done(s, { type: "draft", key: row.draft });
  if (k.key === "Enter" && row?.id === CREATE_ROW) return done(s, { type: "edit", id: null });
  if (k.key === "Enter" && row?.id === SETTINGS_ROW) return done(s, { type: "settings" });
  if (k.key === "Enter" && row?.id === IMPORT_ROW) return done(s, { type: "import" });
  if (k.key === "Enter" && row?.id === NOTES_ROW) return done(s, { type: "notes" });
  if (k.key === "Enter" && row?.id === CLIPBOARD_ROW) return done(s, { type: "clipboard" });
  if (k.key === "Enter" && row?.id === EXPORT_ROW) return done(s, { type: "export", id: null });
  if (k.key === "Enter" && row) return launch(s, k.meta);
  if (k.key === "Enter") return done(s);
  return { state: s, effect: null, handled: false };
}
