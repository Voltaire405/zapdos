// Teclado del launcher: `pnpm test` (node --test, sin dependencias).
import { test } from "node:test";
import assert from "node:assert/strict";
import { COMMAND_ACTIONS, CREATE_ROW, SETTINGS_ROW, initial, onKey, typed, type Row } from "./keys.ts";

const row = (id: string, state: Row["state"], argument = false): Row => ({
  id,
  title: id,
  hotkey: null,
  provider: "p",
  model: "m",
  state,
  argument,
  uses: "",
});
const rows = [row("fix", "ready"), row("ask", "needs_argument", true), row("sel", "ready")];
const key = (key: string, mods: { meta?: boolean; ctrl?: boolean } = {}) => ({
  key,
  meta: !!mods.meta,
  ctrl: !!mods.ctrl,
});

test("flechas y Ctrl+N/P mueven la selección sin salirse de la lista", () => {
  let s = initial;
  s = onKey(s, rows, key("ArrowDown")).state;
  s = onKey(s, rows, key("n", { ctrl: true })).state;
  s = onKey(s, rows, key("ArrowDown")).state;
  assert.equal(s.selected, 2);
  s = onKey(s, rows, key("p", { ctrl: true })).state;
  s = onKey(s, rows, key("ArrowUp")).state;
  s = onKey(s, rows, key("ArrowUp")).state;
  assert.equal(s.selected, 0);
});

test("Enter ejecuta; ⌘Enter ejecuta sin acción primaria; una fila deshabilitada no", () => {
  assert.deepEqual(onKey(initial, rows, key("Enter")).effect, {
    type: "launch",
    id: "fix",
    argument: null,
    review: false,
  });
  assert.deepEqual(onKey(initial, rows, key("Enter", { meta: true })).effect, {
    type: "launch",
    id: "fix",
    argument: null,
    review: true,
  });
  // Abrir no lee nada: ninguna fila se deshabilita; un marcador vacío se avisa al ejecutar.
  assert.equal(onKey({ ...initial, selected: 2 }, rows, key("Enter")).effect?.type, "launch");
});

test("Tab abre el argumento y Enter lo envía con el comando", () => {
  let s = onKey({ ...initial, selected: 1 }, rows, key("Tab")).state;
  assert.equal(s.argumentFor, "ask");
  s = typed(s, "un saludo");
  assert.equal(s.query, "");
  assert.deepEqual(onKey(s, rows, key("Enter")).effect, {
    type: "launch",
    id: "ask",
    argument: "un saludo",
    review: false,
  });
  // Un comando que no acepta argumento ignora Tab.
  assert.equal(onKey(initial, rows, key("Tab")).state.argumentFor, null);
  // Enter sobre un comando que solo tiene argumento también abre el campo.
  assert.equal(onKey({ ...initial, selected: 1 }, rows, key("Enter")).state.argumentFor, "ask");
});

test("Esc sale del argumento, luego borra la búsqueda y, vacía, cierra", () => {
  let s = typed(initial, "co");
  s = onKey({ ...s, argumentFor: "ask", argument: "x" }, rows, key("Escape")).state;
  assert.equal(s.argumentFor, null);
  assert.equal(s.query, "co");
  const cleared = onKey(s, rows, key("Escape"));
  assert.equal(cleared.state.query, "");
  assert.equal(cleared.effect, null);
  assert.deepEqual(onKey(cleared.state, rows, key("Escape")).effect, { type: "close" });
});

test("⌘, abre Ajustes y escribir reinicia la selección", () => {
  assert.deepEqual(onKey(initial, rows, key(",", { meta: true })).effect, { type: "settings" });
  assert.equal(typed({ ...initial, selected: 2 }, "t").selected, 0);
});

const create = { ...row(CREATE_ROW, "ready"), model: "", provider: "" };

test("Enter sobre «Crear comando» abre el editor vacío", () => {
  assert.deepEqual(onKey({ ...initial, selected: 3 }, [...rows, create], key("Enter")).effect, {
    type: "edit",
    id: null,
  });
});

test("⌘K sobre un comando abre su menú: flechas, Enter en Editar y Esc lo cierra", () => {
  let s = onKey({ ...initial, selected: 2 }, rows, key("k", { meta: true })).state;
  assert.equal(s.menu, 0);
  assert.equal(COMMAND_ACTIONS[0].label, "Editar");
  s = onKey(s, rows, key("ArrowDown")).state;
  assert.equal(s.menu, 0, "no se sale del menú");
  assert.equal(s.selected, 2, "las flechas no mueven la fila");
  // Con el menú abierto, ninguna tecla llega a la búsqueda.
  assert.equal(onKey(s, rows, key("a")).handled, true);
  const chosen = onKey(s, rows, key("Enter"));
  assert.deepEqual(chosen.effect, { type: "edit", id: "sel" });
  assert.equal(chosen.state.menu, null);
  const closed = onKey(s, rows, key("Escape"));
  assert.equal(closed.state.menu, null);
  assert.equal(closed.effect, null, "Esc cierra el menú, no el launcher");
  assert.equal(onKey(s, rows, key("k", { meta: true })).state.menu, null);
});

test("⌘K no abre menú sobre una fila fija ni escribiendo el argumento", () => {
  assert.equal(onKey({ ...initial, selected: 3 }, [...rows, create], key("k", { meta: true })).state.menu, null);
  const arg = { ...initial, selected: 1, argumentFor: "ask" };
  assert.equal(onKey(arg, rows, key("k", { meta: true })).state.menu, null);
});

test("Enter sobre la fila «Ajustes» abre Ajustes en vez de ejecutar", () => {
  const withSettings = [...rows, row(SETTINGS_ROW, "ready")];
  const s = { ...initial, selected: 3 };
  assert.deepEqual(onKey(s, withSettings, key("Enter")).effect, { type: "settings" });
});
