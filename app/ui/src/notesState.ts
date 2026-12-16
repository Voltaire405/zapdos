// Sin React ni CodeMirror: lo prueba `notesState.test.ts`.

/** Lo que manda Rust (`zapdos_core::notes::Summary`). `at`: abierta (en la papelera, borrada), ms. */
export type NoteSummary = { id: string; title: string; chars: number; pinned: boolean; at: number };

import type { PopupItem } from "./Popup";

/** Debe coincidir con `notes::title` en Rust. Recibe líneas para parar en la primera con texto sin
 * recorrer la nota entera. */
export function noteTitle(lines: Iterable<string>): string {
  for (const line of lines) {
    const t = line.trim();
    if (!t) continue;
    // Contar puntos de código como Rust, sin partir un emoji entre dos unidades UTF-16.
    const title = t.replace(/^#+/, "").trim().match(/^.{1,120}/su);
    if (title) return title[0];
    break;
  }
  return "Sin título";
}

/** Zapdos Notes, HU-01 (2, 4–7). Captura la Nota antes de esperar al exportador. */
export async function exportNotePdf(
  doc: { toString(): string; iterLines(): Iterable<string> },
  save: (text: string, title: string) => Promise<boolean | null>,
): Promise<{ ok: boolean; title: string; detail?: string } | null> {
  const text = doc.toString();
  const empty = { ok: false, title: "La nota no tiene contenido para exportar" };
  if (!text.trim()) return empty;
  try {
    const saved = await save(text, noteTitle(doc.iterLines()));
    if (saved === null) return empty;
    return saved ? { ok: true, title: "PDF guardado" } : null;
  } catch (error) {
    const detail = error instanceof Error ? error.message : typeof error === "string" ? error : "No se pudo preparar la nota";
    return { ok: false, title: "No se pudo exportar el PDF", detail };
  }
}

/** `pinned` lo usan los botones de explorar. */
export type Option = PopupItem & { pinned?: boolean };

export const matches = (o: { label: string }, q: string) => o.label.toLowerCase().includes(q.trim().toLowerCase());

/** `back`/`forward` solo si hay adonde ir: solo se muestra un atajo que funciona. */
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
    o("pdf", "Exportar a PDF…", "export", 1),
    o("up", "Subir ítem de lista", "up", 1, ["⌃", "⌘", "↑"]),
    o("down", "Bajar ítem de lista", "down", 1, ["⌃", "⌘", "↓"]),
    o("zoom_reset", "Tamaño real", "zoom", 2, ["⌘", "0"]),
    o("zoom_in", "Ampliar", "zoom", 2, ["⌘", "+"]),
    o("zoom_out", "Reducir", "zoom", 2, ["⌘", "-"]),
    o("effects", c.effects ? "Desactivar efectos al escribir" : "Activar efectos al escribir", "sparkles", 3),
    o("settings", "Ajustes de Notes", "settings", 3, ["⌘", ","]),
    o("trash", "Notas borradas", "trash", 4),
    o("delete", "Borrar nota", "trash", 4, ["⌃", "X"], true),
    {
      ...o("delete_all", "Borrar todas las notas", "trash", 4, ["⌃", "⇧", "X"], true),
      confirm: { text: "¿Borrar todas las notas? Quedan en «Notas borradas» durante 30 días.", yes: "Borrar todas" },
    },
  ].filter((x) => matches(x, query));
}

/** «hace 3 días», «ayer», «ahora». */
const rtf = new Intl.RelativeTimeFormat("es", { numeric: "auto" });

export function ago(ms: number, now: number): string {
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

export const chars = (n: number) => `${n} ${n === 1 ? "carácter" : "caracteres"}`;

export function browseOptions(notes: NoteSummary[], current: string | null, query: string, now: number): Option[] {
  return notes
    .map((n) => ({
      id: n.id,
      label: n.title,
      section: n.pinned ? "Fijadas" : "Notas",
      sub: `${n.id === current ? "Actual" : `Abierta ${ago(n.at, now)}`} · ${chars(n.chars)}`,
      pinned: n.pinned,
    }))
    .filter((o) => matches(o, query));
}

export function trashOptions(notes: NoteSummary[], query: string, now: number): Option[] {
  return notes
    .map((n) => ({ id: n.id, label: n.title, icon: "retry", sub: `Borrada ${ago(n.at, now)} · ${chars(n.chars)}` }))
    .filter((o) => matches(o, query));
}

export const COPY_OPTIONS: Option[] = [
  { id: "markdown", label: "Markdown", icon: "copy" },
  { id: "plain", label: "Texto plano", icon: "copy" },
];

export type History = { stack: string[]; at: number };

export const EMPTY_HISTORY: History = { stack: [], at: -1 };

export function visit(h: History, id: string): History {
  if (h.stack[h.at] === id) return h;
  const stack = [...h.stack.slice(0, h.at + 1), id];
  return { stack, at: stack.length - 1 };
}

export function go(h: History, step: -1 | 1): { history: History; id: string } | null {
  const at = h.at + step;
  return at >= 0 && at < h.stack.length ? { history: { ...h, at }, id: h.stack[at] } : null;
}

/** Al sacarla, dos visitas a la misma nota que quedan juntas se funden en una. */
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

export function zoom(z: number, step: -1 | 0 | 1): number {
  if (step === 0) return 1;
  return Math.min(2, Math.max(0.6, Math.round((z + step * 0.1) * 10) / 10));
}

export const words = (text: string) => (text.match(/[\p{L}\p{N}_]+/gu) ?? []).length;

/** Lo que escribe el selector tras ```: el nombre del lenguaje en minúsculas («javascript»,
 * «c++») o, si lleva espacios, su primer alias. CodeMirror reconoce ambos. */
export function languageTag(name: string, alias: readonly string[]): string {
  const n = name.toLowerCase();
  return /^[a-z0-9+#.-]+$/.test(n) ? n : (alias[0] ?? n.replace(/\s+/g, "-"));
}

/** Pistas para «Detectar automáticamente», de la más específica a la más general: gana la primera
 * que casa. ponytail: heurística por palabras clave para los lenguajes habituales; un detector
 * estadístico (highlight.js) si se queda corta. */
const DETECT: [string, RegExp][] = [
  ["rust", /\bfn\s+\w+\s*[<(]|\blet\s+mut\b|\bimpl\b|\w+!\(|::\w+\(|\bpub\s+(fn|struct|enum)\b/],
  ["go", /^\s*package\s+\w+|\bfunc\s+(\(\w+ \*?\w+\)\s*)?\w+\(|\w+\s*:=/m],
  ["typescript", /\binterface\s+\w+\s*\{|\btype\s+\w+\s*=|\w+\s*:\s*(string|number|boolean)\b/],
  ["java", /\bpublic\s+(static\s+)?(class|void|final)\b|System\.out\./],
  ["python", /^\s*(def|class)\s+\w+[^\n]*:\s*$|^\s*(from\s+[\w.]+\s+)?import\s+\w+\s*$|\bself\.\w+|\belif\b/m],
  ["javascript", /\b(const|let|var)\s+\w+\s*=|=>|\bfunction\b|console\.log|\brequire\(/],
  ["sql", /^\s*(select\s[\s\S]+\sfrom|insert\s+into|update\s+\w+\s+set|delete\s+from|create\s+table)\b/im],
  ["html", /^\s*<(!doctype|html|head|body|div|span|p|a|ul|section)\b/im],
  ["css", /^\s*[\w.#:\-[\]="]+(\s*,\s*[\w.#:-]+)*\s*\{\s*[\w-]+\s*:/m],
  ["bash", /^#!.*\b(ba|z)?sh\b|^\s*\$\s|^\s*(sudo|echo|cd|export|grep|curl|brew|npm|pnpm|cargo|git)\s/m],
  ["yaml", /^[\w-]+:\s*\S*\n[\w-]+:/m],
];

export function detectLanguage(code: string): string | null {
  const t = code.trim();
  if (!t) return null;
  if (/^[[{]/.test(t)) {
    try {
      JSON.parse(t);
      return "json";
    } catch {
      /* no es JSON: sigue con las pistas */
    }
  }
  return DETECT.find(([, re]) => re.test(t))?.[0] ?? null;
}
