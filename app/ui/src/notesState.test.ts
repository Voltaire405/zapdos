// Zapdos Notes sin React: `pnpm test` (node --test, sin dependencias).
import { test } from "node:test";
import assert from "node:assert/strict";
import { EMPTY_HISTORY, actionOptions, ago, browseOptions, forget, go, noteTitle, plainText, visit, words, zoom } from "./notesState.ts";

test("el título es la primera línea con texto, sin almohadillas", () => {
  assert.equal(noteTitle("\n## Glosario\ntexto".split("\n")), "Glosario");
  assert.equal(noteTitle("  \n#\n".split("\n")), "Sin título");
});

test("⌘K solo ofrece atrás/adelante si hay adonde ir y filtra por lo escrito", () => {
  const ids = (o: { id: string }[]) => o.map((x) => x.id);
  const base = { pinned: false, back: false, forward: false, effects: true };
  assert.ok(!ids(actionOptions(base)).includes("back"));
  assert.ok(ids(actionOptions({ ...base, back: true })).includes("back"));
  assert.equal(actionOptions({ ...base, pinned: true }).find((o) => o.id === "pin")?.label, "Desfijar nota");
  assert.deepEqual(ids(actionOptions(base, "borrar")), ["delete", "delete_all"]);
});

test("explorar agrupa fijadas y notas y marca la actual", () => {
  const now = Date.UTC(2026, 10, 8);
  const notes = [
    { id: "a", title: "Prompt base", chars: 2197, pinned: true, at: now - 3 * 86400e3 },
    { id: "b", title: "Glosario", chars: 1, pinned: false, at: now },
  ];
  const o = browseOptions(notes, "b", "", now);
  assert.deepEqual(
    o.map((x) => [x.section, x.sub]),
    [
      ["Fijadas", "Abierta hace 3 días · 2197 caracteres"],
      ["Notas", "Actual · 1 carácter"],
    ],
  );
  assert.deepEqual(browseOptions(notes, "b", "glos", now).map((x) => x.id), ["b"]);
});

test("tiempo relativo en español", () => {
  const now = 1e12;
  assert.equal(ago(now - 86400e3, now), "ayer");
  assert.equal(ago(now - 10e3, now), "ahora");
  assert.equal(ago(now - 2 * 3600e3, now), "hace 2 horas");
});

test("atrás y adelante como un navegador; abrir otra descarta lo de delante", () => {
  let h = ["a", "b", "c"].reduce(visit, EMPTY_HISTORY);
  assert.equal(go(h, 1), null);
  const back = go(h, -1)!;
  assert.equal(back.id, "b");
  h = visit(back.history, "d");
  assert.deepEqual(h, { stack: ["a", "b", "d"], at: 2 });
  assert.deepEqual(visit(h, "d"), h, "reabrir la misma no duplica");
});

test("una nota borrada sale del historial", () => {
  const h = ["a", "b", "a", "c"].reduce(visit, EMPTY_HISTORY);
  assert.deepEqual(forget(h, "c"), { stack: ["a", "b", "a"], at: 2 });
  assert.deepEqual(forget({ stack: ["a", "b", "c"], at: 1 }, "b"), { stack: ["a", "c"], at: 0 });
  assert.deepEqual(forget({ stack: ["a"], at: 0 }, "a"), { stack: [], at: -1 });
  assert.deepEqual(forget({ stack: ["a", "b", "a"], at: 2 }, "b"), { stack: ["a"], at: 0 });
});

test("copiar como texto plano quita las marcas de markdown y deja el código", () => {
  const md = "# Título\n\n**negrita** y _cursiva_ con `code` y [enlace](http://x)\n> cita\n- [x] hecho\n```rust\nlet a_b = *p;\n```";
  assert.equal(plainText(md), "Título\n\nnegrita y cursiva con code y enlace\ncita\n- hecho\nlet a_b = *p;");
});

test("el zoom va de 0,6 a 2 y ⌘0 vuelve a 1", () => {
  assert.equal(zoom(1, 1), 1.1);
  assert.equal(zoom(2, 1), 2);
  assert.equal(zoom(0.6, -1), 0.6);
  assert.equal(zoom(1.7, 0), 1);
});

test("cuenta palabras con acentos y números", () => {
  assert.equal(words("Él escribió 3 notas, ¿sí?"), 5);
  assert.equal(words(""), 0);
});
