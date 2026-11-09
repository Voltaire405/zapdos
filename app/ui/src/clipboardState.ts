// Historial del portapapeles sin React: filtro, secciones, acciones y teclas. Lo prueba
// `clipboardState.test.ts`.

import type { Key } from "./keys";

export type Kind = "text" | "link" | "email" | "image" | "file";

/** Una entrada tal como la envía Rust (`zapdos_core::clipboard::Entry`). */
export type Entry = {
  id: string;
  kind: Kind;
  title: string;
  /** El principio del texto o las rutas, una por línea; `null` en una imagen. */
  text: string | null;
  chars: number;
  words: number;
  width: number | null;
  height: number | null;
  bytes: number;
  source: string | null;
  /** Milisegundos Unix. */
  first: number;
  last: number;
  times: number;
  pinned: boolean;
};

export type Filter = "all" | Kind;

/** El desplegable de tipos, como «All Types» de Raycast. */
export const FILTERS: { value: Filter; label: string; icon: string }[] = [
  { value: "all", label: "Todos los tipos", icon: "list" },
  { value: "text", label: "Solo texto", icon: "input" },
  { value: "image", label: "Solo imágenes", icon: "image" },
  { value: "file", label: "Solo archivos", icon: "file" },
  { value: "link", label: "Solo enlaces", icon: "link" },
  { value: "email", label: "Solo correos", icon: "at" },
];

export const KIND: Record<Kind, { label: string; icon: string }> = {
  text: { label: "Texto", icon: "input" },
  link: { label: "Enlace", icon: "link" },
  email: { label: "Correo", icon: "at" },
  image: { label: "Imagen", icon: "image" },
  file: { label: "Archivo", icon: "file" },
};

/** Minúsculas y sin tildes, como la búsqueda del launcher. */
const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** Las entradas que se ven: del tipo elegido y con lo escrito; las fijadas primero y, dentro de
 * cada grupo, en el orden de Rust (la última copia primero). */
export function visible(entries: Entry[], query: string, filter: Filter): Entry[] {
  const q = fold(query.trim());
  const shown = entries.filter(
    (e) => (filter === "all" || e.kind === filter) && (!q || fold(e.title).includes(q) || fold(e.text ?? "").includes(q)),
  );
  return [...shown.filter((e) => e.pinned), ...shown.filter((e) => !e.pinned)];
}

/** La fila resaltada: la entrada `id` donde esté ahora (fijarla o una copia nueva la mueven) y, si
 * ya no está (se borró), la que ocupa su sitio `index`. */
export function selectedIndex(shown: Entry[], id: string | null, index: number): number {
  const i = id === null ? -1 : shown.findIndex((e) => e.id === id);
  return i >= 0 ? i : Math.min(index, Math.max(shown.length - 1, 0));
}

const DAY = 24 * 60 * 60 * 1000;
/** Días de calendario entre `ms` y `now` (0 = hoy). */
const daysAgo = (ms: number, now: Date) => {
  const day = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  return Math.round((day(now) - day(new Date(ms))) / DAY);
};
const capital = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** El día de `ms`: «Hoy», «Ayer» o «Lunes, 3 de noviembre». */
export function dayLabel(ms: number, now: Date): string {
  const n = daysAgo(ms, now);
  if (n <= 0) return "Hoy";
  if (n === 1) return "Ayer";
  return capital(new Date(ms).toLocaleDateString("es", { weekday: "long", day: "numeric", month: "long" }));
}

/** El título de sección de la lista: «Fijadas» o el día de la última copia. */
export const section = (e: Entry, now: Date) => (e.pinned ? "Fijadas" : dayLabel(e.last, now));

/** «Hoy, 22:05». */
export const when = (ms: number, now: Date) =>
  `${dayLabel(ms, now)}, ${new Date(ms).toLocaleTimeString("es", { hour: "2-digit", minute: "2-digit" })}`;

/** «223 kB», como Raycast (base 1000). */
export function size(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  if (bytes < 1e6) return `${Math.round(bytes / 1000)} kB`;
  return `${(bytes / 1e6).toFixed(1).replace(".", ",")} MB`;
}

/** Las filas de «Información» del panel de detalle. */
export function info(e: Entry, now: Date): [string, string][] {
  const rows: [string, string][] = [
    ["Origen", e.source ?? "—"],
    ["Tipo", KIND[e.kind].label],
  ];
  if (e.kind === "image") rows.push(["Dimensiones", `${e.width}×${e.height}`], ["Tamaño", size(e.bytes)]);
  else if (e.kind === "file") rows.push(["Archivos", String((e.text ?? "").split("\n").length)]);
  else rows.push(["Caracteres", String(e.chars)], ["Palabras", String(e.words)]);
  rows.push(["Veces copiada", String(e.times)], ["Última copia", when(e.last, now)]);
  if (e.times > 1) rows.push(["Primera copia", when(e.first, now)]);
  return rows;
}

export type ActionId = "paste" | "copy" | "plain" | "quicklook" | "finder" | "pin" | "delete" | "deleteAll";
export type Action = { id: ActionId; label: string; icon: string; keys: string[]; group: number; danger?: boolean; confirm?: { text: string; yes: string } };

/** El ⌘K sobre una entrada, al estilo Raycast: pegar y copiar, verla, fijarla y eliminar. Solo
 * lo que vale para su tipo. `target`: la app donde se pega. */
export function actions(e: Entry | undefined, target: string | null): Action[] {
  if (!e) return [];
  const out: Action[] = [
    { id: "paste", label: target ? `Pegar en ${target}` : "Pegar", icon: "paste", keys: ["↵"], group: 0 },
    { id: "copy", label: "Copiar al portapapeles", icon: "copy", keys: ["⌘", "↵"], group: 0 },
  ];
  if (e.kind !== "image" && e.kind !== "file") {
    out.push({ id: "plain", label: "Pegar como texto plano", icon: "input", keys: ["⇧", "↵"], group: 0 });
  }
  if (e.kind === "image" || e.kind === "file") {
    out.push(
      { id: "quicklook", label: "Quick Look", icon: "eye", keys: ["⌘", "Y"], group: 1 },
      { id: "finder", label: "Mostrar en Finder", icon: "folder", keys: ["⇧", "⌘", "O"], group: 1 },
    );
  }
  out.push(
    { id: "pin", label: e.pinned ? "Desfijar entrada" : "Fijar entrada", icon: e.pinned ? "pin-off" : "pin", keys: ["⌘", "."], group: 2 },
    { id: "delete", label: "Eliminar entrada", icon: "trash", keys: ["⌃", "X"], group: 3, danger: true },
    { id: "deleteAll", label: "Eliminar todas las entradas", icon: "trash", keys: ["⌃", "⇧", "X"], group: 3, danger: true, confirm: { text: "¿Eliminar todas las entradas? Las fijadas se conservan. No se puede deshacer.", yes: "Eliminar" } },
  );
  return out;
}

/** Las acciones del menú que coinciden con su búsqueda. */
export const menuItems = (all: Action[], query: string) => {
  const q = fold(query.trim());
  return all.filter((a) => fold(a.label).includes(q));
};

/** La acción del atajo `k`, si la entrada la tiene. */
export function shortcut(k: Key, available: Action[]): ActionId | null {
  const key = k.key.toLowerCase();
  const id: ActionId | null =
    k.key === "Enter"
      ? k.meta
        ? "copy"
        : k.shift
          ? "plain"
          : "paste"
      : k.meta && k.shift && key === "o"
        ? "finder"
        : k.meta && !k.shift && key === "y"
          ? "quicklook"
          : k.meta && key === "."
            ? "pin"
            : k.ctrl && key === "x"
              ? k.shift
                ? "deleteAll"
                : "delete"
              : null;
  return id && available.some((a) => a.id === id) ? id : null;
}
