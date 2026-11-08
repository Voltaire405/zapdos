// Estado y selectores de Zapdos Notes, sin React ni CodeMirror: lo prueba `notesState.test.ts`.

/** Lo que manda Rust (`zapdos_core::notes::Summary`). `at`: abierta (en la papelera, borrada), ms. */
export type NoteSummary = { id: string; title: string; chars: number; pinned: boolean; at: number };

export const UNTITLED = "Sin título";

/** El título: la primera línea con texto sin las `#` (como `notes::title` en Rust). */
export function noteTitle(text: string): string {
  const line = text
    .split("\n")
    .map((l) => l.trim())
    .find((l) => l);
  const t = line?.replace(/^#+/, "").trim();
  return t ? t.slice(0, 120) : UNTITLED;
}

/** Una opción de un menú emergente de Notes. */
export type Option = {
  id: string;
  label: string;
  icon?: string;
  /** Glifos de las teclas del atajo. */
  keys?: string[];
  /** Los grupos se separan con una línea (o con `section`, si lo hay). */
  group: number;
  /** Encabezado del grupo (Fijadas, Notas). */
  section?: string;
  /** Segunda línea atenuada (explorar notas). */
  sub?: string;
  danger?: boolean;
  pinned?: boolean;
};

const matches = (o: Option, q: string) => o.label.toLowerCase().includes(q.trim().toLowerCase());

/** Menú ⌘K. `back`/`forward` solo si hay adonde ir: solo se muestra un atajo que funciona. */
export function actionOptions(c: { pinned: boolean; back: boolean; forward: boolean; effects: boolean }, query = ""): Option[] {
  const o = (id: string, label: string, icon: string, group: number, keys?: string[], danger?: boolean): Option => ({ id, label, icon, group, keys, danger });
  return [
    o("new", "Nueva nota", "plus", 0, ["⌘", "N"]),
    o("pin", c.pinned ? "Desfijar nota" : "Fijar nota", "pin", 0, ["⇧", "⌘", "P"]),
    o("browse", "Explorar notas", "notes", 0, ["⌘", "P"]),
    ...(c.back ? [o("back", "Atrás", "back", 0, ["⌘", "["])] : []),
    ...(c.forward ? [o("forward", "Adelante", "forward", 0, ["⌘", "]"])] : []),
    o("find", "Buscar en la nota", "search", 1, ["⌘", "F"]),
    o("copy", "Copiar nota como…", "copy", 1, ["⇧", "⌘", "C"]),
    o("up", "Subir ítem de lista", "up", 1, ["⌃", "⌘", "↑"]),
    o("down", "Bajar ítem de lista", "down", 1, ["⌃", "⌘", "↓"]),
    o("zoom_reset", "Tamaño real", "zoom", 2, ["⌘", "0"]),
    o("zoom_in", "Ampliar", "zoom", 2, ["⌘", "+"]),
    o("zoom_out", "Reducir", "zoom", 2, ["⌘", "-"]),
    o("effects", c.effects ? "Desactivar efectos al escribir" : "Activar efectos al escribir", "sparkles", 3),
    o("settings", "Ajustes de Notes", "settings", 3, ["⌘", ","]),
    o("trash", "Notas borradas", "trash", 4),
    o("delete", "Borrar nota", "trash", 4, ["⌃", "X"], true),
    o("delete_all", "Borrar todas las notas", "trash", 4, ["⌃", "⇧", "X"], true),
  ].filter((x) => matches(x, query));
}

/** «hace 3 días», «ayer», «ahora». */
export function ago(ms: number, now: number): string {
  const rtf = new Intl.RelativeTimeFormat("es", { numeric: "auto" });
  const s = Math.round((ms - now) / 1000);
  const steps: [Intl.RelativeTimeFormatUnit, number][] = [
    ["year", 31536000],
    ["month", 2592000],
    ["week", 604800],
    ["day", 86400],
    ["hour", 3600],
    ["minute", 60],
  ];
  for (const [unit, secs] of steps) if (Math.abs(s) >= secs) return rtf.format(Math.round(s / secs), unit);
  return "ahora";
}

const chars = (n: number) => `${n} ${n === 1 ? "carácter" : "caracteres"}`;

/** Explorar notas (⌘P): fijadas y el resto, cada grupo con su encabezado; la actual, marcada. */
export function browseOptions(notes: NoteSummary[], current: string | null, query: string, now: number): Option[] {
  return notes
    .map((n) => ({
      id: n.id,
      label: n.title,
      group: n.pinned ? 0 : 1,
      section: n.pinned ? "Fijadas" : "Notas",
      sub: `${n.id === current ? "Actual" : `Abierta ${ago(n.at, now)}`} · ${chars(n.chars)}`,
      pinned: n.pinned,
    }))
    .filter((o) => matches(o, query));
}

/** Notas borradas: Enter restaura. */
export function trashOptions(notes: NoteSummary[], query: string, now: number): Option[] {
  return notes
    .map((n) => ({ id: n.id, label: n.title, icon: "retry", group: 0, sub: `Borrada ${ago(n.at, now)} · ${chars(n.chars)}` }))
    .filter((o) => matches(o, query));
}

export const COPY_OPTIONS: Option[] = [
  { id: "markdown", label: "Markdown", icon: "copy", group: 0 },
  { id: "plain", label: "Texto plano", icon: "copy", group: 0 },
];

/** Atrás/adelante entre las notas abiertas, como un navegador. */
export type History = { stack: string[]; at: number };

export const EMPTY_HISTORY: History = { stack: [], at: -1 };

/** Abrir `id` descarta lo que había por delante. */
export function visit(h: History, id: string): History {
  if (h.stack[h.at] === id) return h;
  const stack = [...h.stack.slice(0, h.at + 1), id];
  return { stack, at: stack.length - 1 };
}

/** `step` -1 atrás, 1 adelante; `null` si no hay adonde. */
export function go(h: History, step: -1 | 1): { history: History; id: string } | null {
  const at = h.at + step;
  return at >= 0 && at < h.stack.length ? { history: { ...h, at }, id: h.stack[at] } : null;
}

/** Una nota borrada sale del historial. */
export function forget(h: History, id: string): History {
  const stack: string[] = [];
  let at = -1;
  h.stack.forEach((x, i) => {
    if (x !== id && x !== stack.at(-1)) stack.push(x);
    if (i === h.at) at = stack.length - 1;
  });
  return { stack, at: Math.max(at, stack.length ? 0 : -1) };
}

/** Markdown → texto plano: sin marcas de título, énfasis, código, enlaces ni citas. */
export function plainText(md: string): string {
  return md
    .split("\n")
    .filter((l) => !/^\s*(```|~~~)/.test(l))
    .map((l) =>
      l
        .replace(/^(\s*)#{1,6}\s+/, "$1")
        .replace(/^(\s*)>\s?/, "$1")
        .replace(/^(\s*)([-*+]|\d+\.)\s+\[[ xX]\]\s+/, "$1$2 ")
        .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
        .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
        .replace(/(\*\*|__|~~)(.+?)\1/g, "$2")
        .replace(/(^|[^\w*])[*_]([^*_\s][^*_]*?)[*_](?=[^\w*]|$)/g, "$1$2")
        .replace(/`([^`]+)`/g, "$1"),
    )
    .join("\n");
}

/** Zoom del editor: de 0,6 a 2 en pasos de 0,1. */
export function zoom(z: number, step: -1 | 0 | 1): number {
  if (step === 0) return 1;
  return Math.min(2, Math.max(0.6, Math.round((z + step * 0.1) * 10) / 10));
}

/** Palabras de un texto (racha de la sesión: las escritas desde que se abrió la nota). */
export const words = (text: string) => (text.match(/[\p{L}\p{N}_]+/gu) ?? []).length;
