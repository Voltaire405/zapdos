// Historial del portapapeles: `pnpm test` (node --test, sin dependencias).
import { test } from "node:test";
import assert from "node:assert/strict";
import { actions, dayLabel, info, menuItems, section, selectedIndex, shortcut, size, visible, type Entry } from "./clipboardState.ts";

const NOW = new Date(2026, 10, 8, 12, 0);
const entry = (id: string, patch: Partial<Entry> = {}): Entry => ({
  id,
  kind: "text",
  title: id,
  text: id,
  chars: id.length,
  words: 1,
  width: null,
  height: null,
  bytes: 10,
  source: "Notas",
  first: NOW.getTime(),
  last: NOW.getTime(),
  times: 1,
  pinned: false,
  ...patch,
});
const key = (key: string, mods: { meta?: boolean; ctrl?: boolean; shift?: boolean } = {}) => ({
  key,
  meta: !!mods.meta,
  ctrl: !!mods.ctrl,
  shift: !!mods.shift,
});

test("filtra por tipo y por lo escrito, sin tildes, con las fijadas primero", () => {
  const all = [
    entry("canción"),
    entry("https://x.y", { kind: "link" }),
    entry("img", { kind: "image", text: null, title: "Imagen (2×2)" }),
    entry("fija", { pinned: true }),
  ];
  assert.deepEqual(visible(all, "", "all").map((e) => e.id), ["fija", "canción", "https://x.y", "img"]);
  assert.deepEqual(visible(all, "CANCION", "all").map((e) => e.id), ["canción"]);
  assert.deepEqual(visible(all, "", "link").map((e) => e.id), ["https://x.y"]);
  assert.deepEqual(visible(all, "imagen", "image").map((e) => e.id), ["img"]);
});

test("la selección sigue a la entrada al fijarla y, si se borra, se queda en su sitio", () => {
  const before = [entry("a"), entry("b"), entry("c")];
  // Fijar «c» la sube a la primera fila: el resaltado va con ella.
  const pinned = visible([entry("a"), entry("b"), entry("c", { pinned: true })], "", "all");
  assert.equal(selectedIndex(pinned, "c", 2), 0);
  // Borrada «b»: la que ocupa su sitio; al final, la última.
  assert.equal(selectedIndex([entry("a"), entry("c")], "b", 1), 1);
  assert.equal(selectedIndex([entry("a")], "b", 1), 0);
  assert.equal(selectedIndex(before, null, 7), 2);
  assert.equal(selectedIndex([], null, 0), 0);
});

test("las secciones son Fijadas, Hoy, Ayer o la fecha", () => {
  const day = 24 * 60 * 60 * 1000;
  assert.equal(section(entry("a", { pinned: true }), NOW), "Fijadas");
  assert.equal(section(entry("a"), NOW), "Hoy");
  // Ayer por calendario, aunque hayan pasado menos de 24 horas.
  assert.equal(dayLabel(new Date(2026, 10, 7, 23, 59).getTime(), NOW), "Ayer");
  assert.match(dayLabel(NOW.getTime() - 3 * day, NOW), /^[A-ZÁÉÍÓÚ].*5 de noviembre/);
});

test("la información depende del tipo", () => {
  const labels = (e: Entry) => info(e, NOW).map(([l]) => l);
  assert.deepEqual(labels(entry("t")), ["Origen", "Tipo", "Caracteres", "Palabras", "Veces copiada", "Última copia"]);
  const img = entry("i", { kind: "image", width: 1498, height: 944, bytes: 223_400, times: 2 });
  assert.deepEqual(info(img, NOW).slice(2, 4), [
    ["Dimensiones", "1498×944"],
    ["Tamaño", "223 kB"],
  ]);
  assert.ok(labels(img).includes("Primera copia"));
  assert.deepEqual(info(entry("f", { kind: "file", text: "/a\n/b" }), NOW)[2], ["Archivos", "2"]);
  assert.equal(size(999), "999 B");
  assert.equal(size(2_500_000), "2,5 MB");
});

test("las acciones dependen del tipo y dicen dónde se pega", () => {
  const ids = (e: Entry) => actions(e, "Notas").map((a) => a.id);
  assert.deepEqual(ids(entry("t")), ["paste", "copy", "plain", "pin", "delete", "deleteAll"]);
  assert.deepEqual(ids(entry("i", { kind: "image" })), ["paste", "copy", "quicklook", "finder", "pin", "delete", "deleteAll"]);
  assert.equal(actions(entry("t"), "Notas")[0].label, "Pegar en Notas");
  assert.equal(actions(entry("t"), null)[0].label, "Pegar");
  assert.equal(actions(entry("t", { pinned: true }), null).find((a) => a.id === "pin")?.label, "Desfijar entrada");
  assert.deepEqual(actions(undefined, null), []);
  assert.deepEqual(menuItems(actions(entry("t"), null), "elimin").map((a) => a.id), ["delete", "deleteAll"]);
});

test("cada atajo anunciado lleva a su acción, solo si la entrada la tiene", () => {
  const text = actions(entry("t"), null);
  const image = actions(entry("i", { kind: "image" }), null);
  assert.equal(shortcut(key("Enter"), text), "paste");
  assert.equal(shortcut(key("Enter", { meta: true }), text), "copy");
  assert.equal(shortcut(key("Enter", { shift: true }), text), "plain");
  assert.equal(shortcut(key("Enter", { shift: true }), image), null);
  assert.equal(shortcut(key("y", { meta: true }), image), "quicklook");
  assert.equal(shortcut(key("y", { meta: true }), text), null);
  assert.equal(shortcut(key("O", { meta: true, shift: true }), image), "finder");
  assert.equal(shortcut(key(".", { meta: true }), text), "pin");
  assert.equal(shortcut(key("x", { ctrl: true }), text), "delete");
  assert.equal(shortcut(key("X", { ctrl: true, shift: true }), text), "deleteAll");
  assert.equal(shortcut(key("a"), text), null);
  // Cada atajo del menú tiene su tecla.
  for (const a of [...text, ...image]) assert.ok(a.keys.length, a.id);
});
