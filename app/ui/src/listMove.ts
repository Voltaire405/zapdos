// ⌃⌘↑/↓ en Notes: mueve el ítem de lista del cursor, con sus subítems y líneas, por encima o por
// debajo de su hermano. Sin vista: lo prueba `listMove.test.ts`.

import type { EditorState, TransactionSpec } from "@codemirror/state";
import { syntaxTree } from "@codemirror/language";

type SyntaxNode = ReturnType<ReturnType<typeof syntaxTree>["resolveInner"]>;

/** Las líneas completas de un nodo: `[inicio de su primera línea, fin de la última]`. */
function lines(state: EditorState, node: SyntaxNode): [number, number] {
  const doc = state.doc;
  // Un nodo que acaba justo al empezar una línea no la incluye.
  const end = node.to > node.from && doc.lineAt(node.to).from === node.to ? node.to - 1 : node.to;
  return [doc.lineAt(node.from).from, doc.lineAt(end).to];
}

/** El cambio que mueve el ítem del cursor (`-1` arriba, `1` abajo); `undefined` si el cursor no
 * está en un ítem de lista, y `null` si lo está pero no tiene hermano hacia ese lado. */
export function moveListItem(state: EditorState, dir: -1 | 1): TransactionSpec | null | undefined {
  const head = state.selection.main.head;
  let item: SyntaxNode | null = syntaxTree(state).resolveInner(head, -1);
  while (item && item.name !== "ListItem") item = item.parent;
  if (!item) return undefined;
  const sibling = dir < 0 ? item.prevSibling : item.nextSibling;
  if (sibling?.name !== "ListItem") return null;
  const [first, second] = dir < 0 ? [sibling, item] : [item, sibling];
  const [aFrom, aTo] = lines(state, first);
  const [bFrom, bTo] = lines(state, second);
  const a = state.sliceDoc(aFrom, aTo);
  const b = state.sliceDoc(bFrom, bTo);
  const gap = state.sliceDoc(aTo, bFrom); // el salto de línea (y las líneas en blanco de una lista suelta)
  // El cursor sigue en el mismo sitio del ítem movido.
  const anchor = dir < 0 ? aFrom + (head - bFrom) : aFrom + b.length + gap.length + (head - aFrom);
  return { changes: { from: aFrom, to: bTo, insert: b + gap + a }, selection: { anchor }, scrollIntoView: true };
}
