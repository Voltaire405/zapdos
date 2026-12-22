import { test } from "node:test";
import assert from "node:assert/strict";
import { argumentMarker, effortsOf, insert, missing, type Draft, type ModelInfo } from "./draft.ts";

const draft: Draft = { title: "T", prompt: "x", model: null, effort: null, output: "paste", hotkey: null };

test("el marcador se inserta en el cursor, sustituye la selección y deja el cursor detrás", () => {
  assert.deepEqual(insert("Corrige: ", 9, 9, "{selection}"), { text: "Corrige: {selection}", caret: 20 });
  assert.deepEqual(insert("a XX b", 2, 4, "{clipboard}"), { text: "a {clipboard} b", caret: 13 });
});

test("Argument usa la sintaxis de Raycast con el nombre recortado y sin comillas", () => {
  assert.equal(argumentMarker(" idioma "), '{argument name="idioma"}');
  assert.equal(argumentMarker('el "tono"'), '{argument name="el tono"}');
  assert.equal(argumentMarker("  "), null);
});

test("no se puede guardar sin nombre o sin prompt", () => {
  assert.deepEqual(missing(draft), []);
  assert.deepEqual(missing({ ...draft, title: " ", prompt: "\n" }), ["title", "prompt"]);
});

test("los esfuerzos son los del modelo elegido o, sin él, los del predeterminado", () => {
  const models: ModelInfo[] = [
    { id: "a", name: "A", efforts: ["low", "medium", "high"] },
    { id: "b", name: "B", efforts: [] },
  ];
  assert.deepEqual(effortsOf(null, models, "a"), ["low", "medium", "high"]);
  assert.deepEqual(effortsOf("b", models, "a"), []);
});
