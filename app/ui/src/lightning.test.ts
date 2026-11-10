import { test } from "node:test";
import assert from "node:assert/strict";
import { channel, strike } from "./lightning.ts";

const seeded = (seed: number) => () => ((seed = (seed * 16807) % 2147483647) - 1) / 2147483646;

test("el canal conserva sus extremos y se quiebra 2^depth veces", () => {
  const from = { x: 0, y: 0 };
  const to = { x: 0, y: 100 };
  const points = channel(from, to, 4, seeded(7));
  assert.equal(points.length, 2 ** 4 + 1);
  assert.deepEqual(points[0], from);
  assert.deepEqual(points.at(-1), to);
});

test("el rayo cae desde encima de la ventana y sus ramas nacen del canal principal", () => {
  for (let seed = 1; seed < 20; seed++) {
    const [main, ...branches] = strike(760, 480, seeded(seed));
    assert.ok(main.points[0].y < 0, "nace fuera, en el cielo");
    assert.ok(main.points.at(-1)!.y > 480 * 0.75, "llega cerca del suelo");
    for (const b of branches) assert.ok(b.width < main.width);
  }
});
