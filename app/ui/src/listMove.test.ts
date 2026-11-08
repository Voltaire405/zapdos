// ⌃⌘↑/↓ de Notes sin vista: `pnpm test` (node --test).
import { test } from "node:test";
import assert from "node:assert/strict";
import { EditorState } from "@codemirror/state";
import { ensureSyntaxTree } from "@codemirror/language";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { moveListItem } from "./listMove.ts";

/** `|` marca el cursor. */
function move(doc: string, dir: -1 | 1) {
  const at = doc.indexOf("|");
  let state = EditorState.create({ doc: doc.replace("|", ""), selection: { anchor: at }, extensions: markdown({ base: markdownLanguage }) });
  ensureSyntaxTree(state, state.doc.length, 1000);
  const spec = moveListItem(state, dir);
  if (!spec) return spec;
  state = state.update(spec).state;
  const pos = state.selection.main.head;
  return state.doc.toString().slice(0, pos) + "|" + state.doc.toString().slice(pos);
}

test("sube el ítem con sus subítems y el cursor va con él", () => {
  const doc = "- uno\n- d|os\n  - dos.a\n  - dos.b\n- tres";
  assert.equal(move(doc, -1), "- d|os\n  - dos.a\n  - dos.b\n- uno\n- tres");
});

test("baja el ítem entero, también una tarea", () => {
  assert.equal(move("- [ ] a|\n  sigue\n- [x] b\n", 1), "- [x] b\n- [ ] a|\n  sigue\n");
});

test("un subítem se mueve entre sus hermanos, no sale de su lista", () => {
  assert.equal(move("- a\n  - x\n  - y|\n- b", -1), "- a\n  - y|\n  - x\n- b");
  assert.equal(move("- a\n  - x|\n- b", -1), null, "sin hermano arriba: nada");
});

test("fuera de una lista no decide: la vista mueve la línea", () => {
  assert.equal(move("texto|\n- a", -1), undefined);
});
