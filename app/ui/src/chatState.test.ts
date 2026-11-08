import { test } from "node:test";
import assert from "node:assert/strict";
import { EMPTY, actionOptions, configure, effortLabel, options, pasteLabel, type ChatState } from "./chatState.ts";

const models = [
  { id: "opus", name: "Claude Opus 5.5", provider: "anthropic", efforts: ["low", "medium", "high"] },
  { id: "haiku", name: "Claude Haiku 5.5", provider: "anthropic", efforts: ["low"] },
];
const chat: ChatState = { ...EMPTY, models, model_id: "opus", model: "Claude Opus 5.5", effort: "high" };

test("el selector de modelos lista el registro y marca el vigente; filtra por nombre o proveedor", () => {
  const all = options("model", chat, "");
  assert.deepEqual(all.map((o) => [o.label, o.hint, o.current]), [
    ["Claude Opus 5.5", "Anthropic", true],
    ["Claude Haiku 5.5", "Anthropic", false],
  ]);
  assert.deepEqual(options("model", chat, "haiku").map((o) => o.id), ["haiku"]);
  assert.equal(options("model", chat, "anthropic").length, 2);
  assert.equal(options("model", chat, "zzz").length, 0);
});

test("el selector de esfuerzo ofrece el predeterminado y los del modelo vigente", () => {
  assert.deepEqual(options("effort", chat, "").map((o) => [o.id, o.current]), [
    ["", false],
    ["low", false],
    ["medium", false],
    ["high", true],
  ]);
  assert.equal(options("effort", { ...chat, effort: null }, "")[0].current, true);
  assert.deepEqual(options("effort", { ...chat, model_id: "haiku" }, "").map((o) => o.id), ["", "low"]);
});

test("un modelo nuevo conserva el esfuerzo solo si lo admite", () => {
  assert.deepEqual(configure("model", chat, "haiku"), { model: "haiku", effort: null });
  assert.deepEqual(configure("model", { ...chat, effort: "low" }, "haiku"), { model: "haiku", effort: "low" });
  assert.deepEqual(configure("effort", chat, "medium"), { model: "opus", effort: "medium" });
  assert.deepEqual(configure("effort", chat, ""), { model: "opus", effort: null });
});

test("el menú ⌘K siempre ofrece cambiar de modelo; lo demás, solo con algo sobre lo que actuar", () => {
  assert.deepEqual(actionOptions(chat, false).map((a) => a.id), ["model", "effort"]);
  const answered = { ...chat, input: true, messages: [{ role: "user" as const, text: "a", label: null }, { role: "assistant" as const, text: "b", label: null }] };
  const all = actionOptions(answered, false);
  assert.deepEqual(all.map((a) => a.id), ["paste", "copy_response", "retry", "copy_input", "new_chat", "model", "effort"]);
  // Dos grupos: lo de la respuesta y lo del chat.
  assert.deepEqual(all.map((a) => a.group), [0, 0, 0, 0, 1, 1, 1]);
  // Enter es la acción primaria: pegar, o copiar si el comando lo pide; ⌘Enter la quita.
  assert.deepEqual(all.filter((a) => a.keys?.[0] === "↵").map((a) => a.id), ["paste"]);
  assert.deepEqual(actionOptions({ ...answered, copy: true }, false).filter((a) => a.keys?.[0] === "↵").map((a) => a.id), ["copy_response"]);
  assert.equal(actionOptions(answered, true).some((a) => a.keys?.[0] === "↵"), false);
  assert.deepEqual(options("actions", answered, "chat").map((a) => a.id), ["new_chat"]);
});

test("la cabecera muestra el esfuerzo solo si el modelo lo admite", () => {
  assert.equal(effortLabel(chat), "Alto");
  assert.equal(effortLabel({ ...chat, effort: null }), "Predeterminado");
  assert.equal(effortLabel({ ...chat, models: [{ ...models[0], efforts: [] }] }), null);
});

test("pegar nombra la app que tenía el foco, si se conoce", () => {
  assert.equal(pasteLabel({ ...EMPTY, target: "Notas" }), "Pegar en Notas");
  assert.equal(pasteLabel(EMPTY), "Pegar respuesta");
});
