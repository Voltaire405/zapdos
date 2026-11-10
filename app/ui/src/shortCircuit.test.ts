import { test } from "node:test";
import assert from "node:assert/strict";
import { bolt } from "./shortCircuit.ts";

test("el rayo une sus dos extremos y se quiebra entre ellos", () => {
  const from = { x: 10, y: 100 };
  const to = { x: 90, y: 100 };
  const points = bolt(from, to, () => 1);
  assert.deepEqual(points[0], from);
  assert.deepEqual(points.at(-1), to);
  assert.ok(points.length > 3);
  assert.ok(points.slice(1, -1).every((p) => p.y !== 100));
});

test("un rayo de longitud cero no produce NaN", () => {
  const at = { x: 5, y: 5 };
  assert.ok(bolt(at, at).every((p) => Number.isFinite(p.x) && Number.isFinite(p.y)));
});
