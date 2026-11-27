// Los colores son clases (`tok-*`, `cm-h*`) que pinta `style.css` con sus tokens.

import { Compartment, EditorState, RangeSetBuilder, type Extension, type Text } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, WidgetType, drawSelection, keymap, placeholder, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab, moveLineDown, moveLineUp } from "@codemirror/commands";
import { moveListItem } from "./listMove";
import { HighlightStyle, bracketMatching, indentOnInput, syntaxHighlighting, syntaxTree } from "@codemirror/language";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { languages } from "@codemirror/language-data";
import { search, searchKeymap } from "@codemirror/search";
import { tags as t } from "@lezer/highlight";

export { languages };

export type Hooks = {
  /** Sin convertirlo a texto: eso, al guardar. */
  onChange: (doc: Text) => void;
  /** `from`–`to`: el lenguaje en la info string (vacío si no tiene). */
  onLanguage: (from: number, to: number, code: string) => void;
  onCopy: (code: string) => void;
};

const style = HighlightStyle.define([
  { tag: t.heading1, class: "cm-h1" },
  { tag: t.heading2, class: "cm-h2" },
  { tag: t.heading3, class: "cm-h3" },
  { tag: [t.heading4, t.heading5, t.heading6], class: "cm-h4" },
  { tag: t.strong, class: "cm-strong" },
  { tag: t.emphasis, class: "cm-em" },
  { tag: t.strikethrough, class: "cm-strike" },
  { tag: [t.link, t.url], class: "tok-link" },
  { tag: t.monospace, class: "cm-inline-code" },
  { tag: t.quote, class: "cm-quote" },
  // Las marcas de markdown (#, **, ```, >) se ven pero atenuadas.
  { tag: [t.processingInstruction, t.contentSeparator], class: "tok-mark" },
  { tag: [t.keyword, t.operatorKeyword, t.modifier, t.controlKeyword, t.definitionKeyword], class: "tok-keyword" },
  { tag: [t.string, t.special(t.string), t.regexp, t.character], class: "tok-string" },
  { tag: [t.number, t.bool, t.null, t.atom], class: "tok-number" },
  { tag: [t.comment, t.lineComment, t.blockComment, t.docComment], class: "tok-comment" },
  { tag: [t.typeName, t.className, t.namespace, t.tagName], class: "tok-type" },
  { tag: [t.function(t.variableName), t.function(t.propertyName), t.macroName], class: "tok-function" },
  { tag: [t.propertyName, t.attributeName, t.labelName], class: "tok-property" },
]);

const SVG_NS = "http://www.w3.org/2000/svg";

function codeHeaderButton(className: string, title: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = className;
  button.title = title;
  return button;
}

class CodeHeader extends WidgetType {
  constructor(
    readonly lang: string,
    readonly from: number,
    readonly to: number,
  ) {
    super();
  }
  eq(o: CodeHeader) {
    return o.lang === this.lang && o.from === this.from && o.to === this.to;
  }
  toDOM() {
    const box = document.createElement("span");
    box.className = "cm-code-header";
    const lang = codeHeaderButton("cm-code-lang", "Cambiar lenguaje");
    lang.textContent = this.lang || "Texto";
    const copy = codeHeaderButton("cm-code-copy", "Copiar código");
    copy.setAttribute("aria-label", "Copiar código");
    const svg = document.createElementNS(SVG_NS, "svg");
    svg.setAttribute("class", "glyph");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(SVG_NS, "path");
    path.setAttribute("d", "M9 9h11v11H9zM5 15H4V4h11v1");
    svg.append(path);
    copy.append(svg);
    box.append(lang, copy);
    box.dataset.from = String(this.from);
    box.dataset.to = String(this.to);
    return box;
  }
  ignoreEvent() {
    return true;
  }
}

class TaskBox extends WidgetType {
  constructor(
    readonly done: boolean,
    readonly pos: number,
  ) {
    super();
  }
  eq(o: TaskBox) {
    return o.done === this.done && o.pos === this.pos;
  }
  toDOM() {
    const box = document.createElement("input");
    box.type = "checkbox";
    box.className = "cm-task";
    box.checked = this.done;
    box.dataset.pos = String(this.pos);
    box.setAttribute("aria-label", this.done ? "Tarea hecha" : "Tarea pendiente");
    return box;
  }
  ignoreEvent() {
    return true;
  }
}

function decorations(view: EditorView): DecorationSet {
  const marks: { from: number; deco: Decoration }[] = [];
  const doc = view.state.doc;
  for (const { from, to } of view.visibleRanges) {
    syntaxTree(view.state).iterate({
      from,
      to,
      enter: (node) => {
        if (node.name === "FencedCode") {
          const first = doc.lineAt(node.from).number;
          const last = doc.lineAt(node.to).number;
          // Solo las líneas visibles: un bloque de miles de líneas no se decora entero.
          const lo = Math.max(first, doc.lineAt(from).number);
          const hi = Math.min(last, doc.lineAt(to).number);
          for (let n = lo; n <= hi; n++) {
            const cls = "cm-codeblock" + (n === first ? " cm-codeblock-first" : "") + (n === last ? " cm-codeblock-last" : "");
            marks.push({ from: doc.line(n).from, deco: Decoration.line({ class: cls }) });
          }
          const info = node.node.getChild("CodeInfo");
          const mark = node.node.getChild("CodeMark");
          // El lenguaje es la primera palabra de la info string; lo que siga (`title=x`) se conserva.
          const lang = info ? doc.sliceString(info.from, info.to).split(/\s/)[0] : "";
          const start = info?.from ?? mark?.to ?? node.from;
          const at = [start, start + lang.length];
          const end = doc.line(first).to;
          marks.push({ from: end, deco: Decoration.widget({ widget: new CodeHeader(lang, at[0], at[1]), side: 1 }) });
        } else if (node.name === "TaskMarker") {
          const done = /x/i.test(doc.sliceString(node.from, node.to));
          marks.push({ from: node.from, deco: Decoration.replace({ widget: new TaskBox(done, node.from) }) });
          return false;
        }
      },
    });
  }
  // El builder exige orden; a igual posición, las de línea primero.
  marks.sort((a, b) => a.from - b.from || a.deco.startSide - b.deco.startSide);
  const builder = new RangeSetBuilder<Decoration>();
  for (const m of marks) {
    const to = m.deco.spec.widget instanceof TaskBox ? m.from + 3 : m.from;
    builder.add(m.from, to, m.deco);
  }
  return builder.finish();
}

function blocks(hooks: Hooks, effects: () => boolean) {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = decorations(view);
      }
      update(u: ViewUpdate) {
        if (u.docChanged || u.viewportChanged || syntaxTree(u.startState) !== syntaxTree(u.state)) this.decorations = decorations(u.view);
      }
    },
    {
      decorations: (v) => v.decorations,
      eventHandlers: {
        mousedown(e, view) {
          const el = e.target as HTMLElement;
          const header = el.closest<HTMLElement>(".cm-code-header");
          if (header) {
            e.preventDefault();
            const from = +header.dataset.from!;
            const node = syntaxTree(view.state).resolveInner(from, 1);
            const text = (node.name === "FencedCode" ? node : node.parent)?.getChild("CodeText");
            const code = text ? view.state.sliceDoc(text.from, text.to) : "";
            if (el.closest(".cm-code-copy")) hooks.onCopy(code);
            else if (el.closest(".cm-code-lang")) hooks.onLanguage(from, +header.dataset.to!, code);
            return true;
          }
          if (el.classList.contains("cm-task")) {
            e.preventDefault();
            const pos = +el.dataset.pos!;
            const done = !/x/i.test(view.state.sliceDoc(pos + 1, pos + 2));
            view.dispatch({ changes: { from: pos + 1, to: pos + 2, insert: done ? "x" : " " } });
            if (done && effects()) spark(view, pos, true);
            return true;
          }
          return false;
        },
      },
    },
  );
}

/** Mide dentro del ciclo de CodeMirror, sin forzar un reflow aparte. */
function spark(view: EditorView, pos: number, burst = false) {
  view.requestMeasure({
    read: (v) => ({ at: v.coordsAtPos(pos), box: v.scrollDOM.getBoundingClientRect() }),
    write: ({ at, box }, v) => at && sparks(v, at, box, burst),
  });
}

function sparks(view: EditorView, at: { left: number; top: number; bottom: number }, box: DOMRect, burst: boolean) {
  const n = burst ? 10 : 1;
  for (let i = 0; i < n; i++) {
    const el = document.createElement("span");
    el.className = burst ? "cm-spark burst" : "cm-spark";
    const angle = burst ? (i / n) * Math.PI * 2 : -Math.PI / 2 + (Math.random() - 0.5);
    const dist = burst ? 22 + Math.random() * 10 : 10 + Math.random() * 8;
    el.style.left = `${at.left - box.left + view.scrollDOM.scrollLeft}px`;
    el.style.top = `${(at.top + at.bottom) / 2 - box.top + view.scrollDOM.scrollTop}px`;
    el.style.setProperty("--dx", `${Math.cos(angle) * dist}px`);
    el.style.setProperty("--dy", `${Math.sin(angle) * dist}px`);
    el.addEventListener("animationend", () => el.remove());
    view.scrollDOM.appendChild(el);
  }
}

function typing(enabled: () => boolean) {
  let last = 0;
  return EditorView.updateListener.of((u) => {
    if (!u.docChanged || !enabled() || !u.transactions.some((tr) => tr.isUserEvent("input.type"))) return;
    const now = performance.now();
    if (now - last < 40) return;
    last = now;
    spark(u.view, u.state.selection.main.head);
  });
}

export function moveItem(dir: -1 | 1) {
  return (view: EditorView) => {
    const spec = moveListItem(view.state, dir);
    if (spec === undefined) return (dir < 0 ? moveLineUp : moveLineDown)(view);
    if (spec) view.dispatch(spec);
    return true;
  };
}

const PHRASES = {
  Find: "Buscar",
  Replace: "Reemplazar",
  next: "siguiente",
  previous: "anterior",
  all: "todas",
  "match case": "mayúsculas",
  regexp: "regex",
  "by word": "palabra completa",
  replace: "reemplazar",
  "replace all": "reemplazar todas",
  close: "cerrar",
  "current match": "coincidencia actual",
  "on line": "en la línea",
};

/** Lo que el tema base de CodeMirror pinta con más especificidad que `style.css`. */
const theme = EditorView.theme(
  {
    "&": { height: "100%", background: "transparent", color: "var(--fg)" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: '"Zapdos Ligaduras", -apple-system, BlinkMacSystemFont, sans-serif', lineHeight: "1.6", padding: "2px 18px 14px" },
    ".cm-content": { fontSize: "calc(15px * var(--note-zoom, 1))", caretColor: "var(--accent)" },
    ".cm-cursor, .cm-dropCursor": { borderLeft: "2px solid var(--accent)" },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground": { background: "var(--text-selection)" },
    ".cm-line": { padding: "0 4px" },
    ".cm-placeholder": { color: "var(--muted)" },
    ".cm-searchMatch": { background: "var(--match)" },
    ".cm-searchMatch-selected": { background: "var(--match-selected)" },
    ".cm-matchingBracket, &.cm-focused .cm-matchingBracket": { background: "var(--chip)", outline: "1px solid var(--line)" },
    ".cm-panels": { background: "var(--acrylic)", color: "var(--fg)", backdropFilter: "blur(30px) saturate(1.8)" },
    ".cm-panels-top": { borderBottom: "1px solid var(--line)" },
    ".cm-search": { fontSize: "12px", padding: "6px 10px" },
    ".cm-search label": { color: "var(--muted)" },
    ".cm-textfield": { background: "var(--chip)", border: "1px solid var(--line)", borderRadius: "6px", color: "var(--fg)" },
    ".cm-button": { backgroundImage: "none", background: "var(--chip)", border: "1px solid var(--line)", borderRadius: "6px", color: "var(--fg)" },
    ".cm-panel.cm-search [name=close]": { color: "var(--muted)" },
  },
  { dark: true },
);

const measuring = new Compartment();
const nudges = [EditorView.theme({}), EditorView.theme({})];

/** Al abrir la ventana, el mapa de alturas de CodeMirror puede quedar desfasado del DOM y no se
 * corrige solo: el clic y ↑/↓ caen en otras líneas. Cambiar de tema es lo único público que le
 * obliga a medir de nuevo las líneas, sin perder el scroll ni el deshacer. */
export function remeasure(view: EditorView) {
  const next = measuring.get(view.state) === nudges[0] ? nudges[1] : nudges[0];
  view.dispatch({ effects: measuring.reconfigure(next) });
}

export function extensions(hooks: Hooks, effects: () => boolean): Extension[] {
  return [
    measuring.of(nudges[0]),
    theme,
    history(),
    drawSelection(),
    indentOnInput(),
    bracketMatching(),
    EditorView.lineWrapping,
    EditorState.phrases.of(PHRASES),
    placeholder("Escribe en markdown…"),
    markdown({ base: markdownLanguage, codeLanguages: languages }),
    syntaxHighlighting(style),
    search({ top: true }),
    blocks(hooks, effects),
    typing(effects),
    keymap.of([
      { key: "Ctrl-Mod-ArrowUp", run: moveItem(-1) },
      { key: "Ctrl-Mod-ArrowDown", run: moveItem(1) },
      indentWithTab,
      ...searchKeymap,
      ...historyKeymap,
      ...defaultKeymap,
    ]),
    EditorView.updateListener.of((u) => u.docChanged && hooks.onChange(u.state.doc)),
  ];
}
