import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { MENU, menuAsk, type Menu as KeysMenu } from "./keys";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { EditorState, Text } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { openSearchPanel, searchPanelOpen } from "@codemirror/search";
import "@fontsource/jetbrains-mono/latin-400.css";
import "@fontsource/jetbrains-mono/latin-400-italic.css";
import { Glyph } from "./Glyph";
import { Toast, useToast } from "./Toast";
import { Popup } from "./Popup";
import { extensions, languages, moveItem, remeasure } from "./noteEditor";
import {
  COPY_OPTIONS,
  EMPTY_HISTORY,
  actionOptions,
  browseOptions,
  chars,
  detectLanguage,
  exportNotePdf,
  forget,
  go,
  languageTag,
  matches,
  noteTitle,
  plainText,
  trashOptions,
  visit,
  words,
  zoom as zoomStep,
  type History,
  type NoteSummary,
  type Option,
} from "./notesState";

type Opened = { id: string; text: string; pinned: boolean };
type Note = { id: string; pinned: boolean };
type PopupKind = "actions" | "browse" | "trash" | "copy" | "language";
/** Solo el de lenguaje: `range`, la etiqueta que reemplaza; `code`, el del bloque. */
type Menu = KeysMenu & { kind: PopupKind; range?: [number, number]; code?: string };

const PLACEHOLDERS: Record<PopupKind, string> = {
  actions: "Buscar acciones…",
  browse: "Buscar notas…",
  trash: "Buscar notas borradas…",
  copy: "Buscar formatos…",
  language: "Buscar lenguajes…",
};
const TITLES: Partial<Record<PopupKind, string>> = { trash: "Notas borradas", copy: "Copiar nota como…", language: "Lenguaje del bloque" };
const LANGUAGES: Option[] = [
  { id: "auto", label: "Detectar automáticamente", icon: "sparkles" },
  { id: "", label: "Texto plano" },
  ...languages.map((l) => ({ id: languageTag(l.name, l.alias), label: l.name })),
];

/** Preferencias de esta ventana: comodidades por usuario, nunca estado que deba sobrevivir. */
const stored = (key: string, fallback: number) => {
  try {
    const v = localStorage.getItem(key);
    return v === null ? fallback : +v;
  } catch {
    return fallback;
  }
};
const store = (key: string, value: number) => {
  try {
    localStorage.setItem(key, String(value));
  } catch {
    /* sin almacenamiento: solo dura la sesión */
  }
};

export function Notes() {
  const [note, setNote] = useState<Note | null>(null);
  // `Text` y no string: título y contador sin copiar la Nota.
  const [doc, setDoc] = useState<Text>(Text.empty);
  const [list, setList] = useState<NoteSummary[]>([]);
  const [trash, setTrash] = useState<NoteSummary[]>([]);
  const [menu, setMenu] = useState<Menu | null>(null);
  const [history, setHistory] = useState<History>(EMPTY_HISTORY);
  const [zoom, setZoom] = useState(() => stored("notes.zoom", 1));
  const [effects, setEffects] = useState(() => stored("notes.effects", 1) === 1);
  // Palabras escritas desde que se abrió la nota; se cuentan al guardar, no en cada tecla.
  const [written, setWritten] = useState(0);
  const { toast, show: notify } = useToast();
  const [error, setError] = useState("");
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const pending = useRef<{ id: string; timer: number } | null>(null);
  const baseline = useRef(0);
  const saving = useRef(0);
  const failed = useRef(new Set<string>());

  const fail = (e: unknown) => setError(String(e));
  const refresh = () => invoke<NoteSummary[]>("notes_list").then(setList, fail);

  /** El texto sale del editor, que siempre muestra la nota pendiente. */
  const flush = async () => {
    const p = pending.current;
    if (!p || !view.current) return;
    clearTimeout(p.timer);
    pending.current = null;
    const text = view.current.state.doc.toString();
    setWritten(Math.max(words(text) - baseline.current, 0));
    saving.current++;
    try {
      await invoke("notes_save", { id: p.id, text });
      failed.current.delete(p.id);
    } catch (e) {
      failed.current.add(p.id);
      fail(e);
    } finally {
      saving.current--;
      if (!pending.current && !saving.current && !failed.current.size) void invoke("update_dirty", { dirty: false });
    }
  };

  /** Estado nuevo de CodeMirror: el deshacer es de cada nota. */
  const show = (o: Opened, remember = true) => {
    const v = view.current;
    if (!v) return;
    setNote({ id: o.id, pinned: o.pinned });
    // Reabrir la misma sin cambios en disco conserva el cursor y el deshacer.
    if (o.id === latest.current.note?.id && o.text === v.state.doc.toString()) return v.focus();
    baseline.current = words(o.text);
    setWritten(0);
    setError("");
    if (remember) setHistory((h) => visit(h, o.id));
    v.setState(EditorState.create({ doc: o.text, extensions: ext }));
    v.dispatch({ selection: { anchor: o.text.length } });
    setDoc(v.state.doc);
    v.focus();
  };

  const open = async (id?: string | null, remember = true) => {
    await flush();
    const o = await invoke<Opened>("notes_open", { id: id ?? null }).catch(fail);
    if (o) show(o, remember);
  };

  const onChange = (d: Text) => {
    setDoc(d);
    const id = latest.current.note?.id;
    if (!id) return;
    if (pending.current) clearTimeout(pending.current.timer);
    else void invoke("update_dirty", { dirty: true });
    pending.current = { id, timer: window.setTimeout(() => latest.current.flush(), 400) };
  };

  // Perezoso: se crean una vez; leen lo vigente por `latest`.
  const [ext] = useState(() =>
    extensions(
      {
        onChange: (d) => latest.current.onChange(d),
        onLanguage: (from, to, code) => setMenu({ ...MENU, kind: "language", range: [from, to], code }),
        onCopy: (code) => invoke("notes_copy", { text: code }).then(() => notify(true, "Código copiado"), fail),
      },
      () => latest.current.effects,
    ),
  );

  const close = async () => {
    setMenu(null);
    await flush();
    getCurrentWindow().close(); // Rust solo la oculta
  };

  const toggle = async (kind: PopupKind) => {
    if (latest.current.menu?.kind === kind) return setMenu(null);
    if (kind === "browse") await flush().then(refresh);
    if (kind === "trash") await invoke<NoteSummary[]>("notes_trash").then(setTrash, fail);
    setMenu({ ...MENU, kind });
  };

  const pin = async (id: string, pinned: boolean) => {
    if (!(await invoke("notes_pin", { id, pinned }).then(() => true, fail))) return false;
    if (id === note?.id) setNote({ id, pinned });
    return true;
  };

  const run = async (id: string) => {
    const v = view.current;
    setMenu(null);
    switch (id) {
      case "new": {
        await flush();
        const o = await invoke<Opened>("notes_create").catch(fail);
        return o && show(o);
      }
      case "pin":
        if (!note) return;
        if (!(await pin(note.id, !note.pinned))) return;
        return notify(true, note.pinned ? "Nota desfijada" : "Nota fijada");
      case "browse":
      case "trash":
      case "copy":
        return toggle(id);
      case "back":
      case "forward": {
        const to = go(history, id === "back" ? -1 : 1);
        if (!to) return;
        setHistory(to.history);
        return open(to.id, false);
      }
      case "pdf": {
        if (!v) return;
        const message = await exportNotePdf(v.state.doc, async (text, title) => {
          const { noteHtml } = await import("./notePdf");
          const html = noteHtml(text);
          return html ? invoke<boolean>("notes_export_pdf", { title, html }) : null;
        });
        if (message) notify(message.ok, message.title, message.detail);
        return;
      }
      case "find":
        return v && (v.focus(), openSearchPanel(v));
      case "up":
      case "down":
        return v && (v.focus(), moveItem(id === "up" ? -1 : 1)(v));
      case "zoom_in":
      case "zoom_out":
      case "zoom_reset": {
        const z = zoomStep(zoom, id === "zoom_in" ? 1 : id === "zoom_out" ? -1 : 0);
        setZoom(z);
        return store("notes.zoom", z);
      }
      case "effects":
        store("notes.effects", effects ? 0 : 1);
        return setEffects(!effects);
      case "settings":
        await flush();
        return invoke("notes_settings");
      case "delete":
        return note && remove(note.id);
      case "delete_all":
        // Pregunta antes, como al elegirla en el menú.
        return setMenu(menuAsk({ ...MENU, kind: "actions" as const }, actions("").findIndex((o) => o.id === "delete_all")));
    }
  };

  /** Si era la abierta y no queda historial, Rust elige cuál abrir. */
  const remove = async (id: string) => {
    if (id === note?.id) await flush();
    if (!(await invoke("notes_delete", { id }).then(() => true, fail))) return;
    const h = forget(history, id);
    setHistory(h);
    if (id !== note?.id) return refresh();
    notify(true, "Nota borrada · recupérala en Notas borradas");
    await open(h.stack[h.at] ?? null, false);
    refresh();
  };

  const pick = async (m: Menu, o: Option) => {
    setMenu(null);
    const v = view.current;
    if (m.kind === "actions") return o.id === "delete_all" ? deleteAll() : run(o.id);
    if (m.kind === "browse") return open(o.id);
    if (m.kind === "trash") {
      const r = await invoke<Opened>("notes_restore", { id: o.id }).catch(fail);
      return r && (show(r), notify(true, "Nota restaurada"));
    }
    if (m.kind === "copy" && v) {
      const text = v.state.doc.toString();
      const out = o.id === "plain" ? plainText(text) : text;
      return invoke("notes_copy", { text: out }).then(() => notify(true, `Copiada como ${o.label.toLowerCase()}`), fail);
    }
    if (m.kind === "language" && m.range && v) {
      const tag = o.id === "auto" ? detectLanguage(m.code ?? "") : o.id;
      if (tag === null) return notify(false, "No se reconoció el lenguaje");
      v.dispatch({ changes: { from: m.range[0], to: m.range[1], insert: tag } });
      v.focus();
    }
  };

  const deleteAll = async () => {
    await flush();
    if (!(await invoke("notes_delete_all").then(() => true, fail))) return;
    setHistory(EMPTY_HISTORY);
    notify(true, "Notas borradas · recupéralas en Notas borradas");
    open(null);
  };

  const actions = (q: string) => actionOptions({ pinned: !!note?.pinned, back: !!go(history, -1), forward: !!go(history, 1), effects }, q);

  // Solo cambian con el menú, su búsqueda o sus datos: mover la selección no los recalcula.
  const items = useMemo((): Option[] => {
    if (!menu) return [];
    const q = menu.query;
    switch (menu.kind) {
      case "actions":
        return actions(q);
      case "browse":
        return browseOptions(list, note?.id ?? null, q, Date.now());
      case "trash":
        return trashOptions(trash, q, Date.now());
      case "copy":
        return COPY_OPTIONS.filter((o) => matches(o, q));
      case "language":
        return LANGUAGES.filter((o) => matches(o, q));
    }
  }, [menu?.kind, menu?.query, note, history, effects, list, trash]);

  // Lo vigente para los manejadores creados una sola vez (teclado, editor, eventos).
  const latest = useRef({ note, menu, effects, items, run, pick, close, toggle, onChange, flush, open });
  latest.current = { note, menu, effects, items, run, pick, close, toggle, onChange, flush, open };

  useEffect(() => {
    view.current = new EditorView({ parent: host.current!, state: EditorState.create({ extensions: ext }) });
    open();
    const unlisten = listen("notes://open", () => {
      // Al mostrarse: relee la vigente (pudo editarse fuera) salvo con cambios sin guardar.
      if (!pending.current) latest.current.open(latest.current.note?.id, false);
      else view.current?.focus();
    });
    const unfocus = getCurrentWindow().onFocusChanged(({ payload }) => payload && view.current && remeasure(view.current));
    const onBlur = () => void latest.current.flush();
    window.addEventListener("blur", onBlur);
    return () => {
      unlisten.then((f) => f());
      unfocus.then((f) => f());
      window.removeEventListener("blur", onBlur);
      view.current?.destroy();
    };
  }, []);

  useEffect(() => {
    if (!menu) view.current?.focus();
  }, [menu === null]);

  // Fase de captura: los atajos de Notes ganan a los de CodeMirror (⌘[ ⌘] sangraban).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const { menu, run, close, toggle } = latest.current;
      if (e.isComposing) return;
      const handled = () => (e.preventDefault(), e.stopPropagation());
      const k = e.key.toLowerCase();
      const cmd = e.metaKey && !e.ctrlKey;
      // En teclados españoles los corchetes llevan ⌥: ⌘[ y ⌘] valen con o sin ella.
      const bracket = cmd && !e.shiftKey && (e.key === "[" || e.key === "]" || e.code === "BracketLeft" || e.code === "BracketRight");
      const plain = cmd && !e.altKey && !e.shiftKey;
      const shifted = cmd && !e.altKey && e.shiftKey;
      const action: (() => unknown) | undefined = bracket
        ? () => run(e.key === "[" || (e.key !== "]" && e.code === "BracketLeft") ? "back" : "forward")
        : plain
          ? {
              k: () => toggle("actions"),
              w: close,
              n: () => run("new"),
              p: () => toggle("browse"),
              f: menu ? () => run("find") : undefined, // sin menú, ⌘F es de CodeMirror
              "0": () => run("zoom_reset"),
              "=": () => run("zoom_in"),
              "+": () => run("zoom_in"),
              "-": () => run("zoom_out"),
              ",": () => run("settings"),
            }[k]
          : shifted
            ? // «+» lleva ⇧ en un teclado estadounidense: ⌘+ amplía igual.
              { p: () => run("pin"), c: () => toggle("copy"), "+": () => run("zoom_in") }[k]
            : e.ctrlKey && !e.metaKey && k === "x"
              ? () => run(e.shiftKey ? "delete_all" : "delete")
              : undefined;
      if (action) return (handled(), action());
      if (menu) return; // sus teclas son del `Popup`
      // Esc con la búsqueda abierta la cierra CodeMirror; si no, oculta la ventana.
      if (e.key === "Escape" && !(view.current && searchPanelOpen(view.current.state))) (handled(), close());
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const count = doc.length;
  // `stopPropagation`: en una fila de explorar, pulsarlo no elige la fila.
  const tool = (title: string, label: string, onPress: () => unknown, content: ReactNode) => (
    <button type="button" title={title} aria-label={label} onMouseDown={(e) => (e.preventDefault(), e.stopPropagation(), onPress())}>
      {content}
    </button>
  );

  return (
    <main className="notes" style={{ "--note-zoom": zoom } as CSSProperties}>
      <header className="notes-head" data-tauri-drag-region>
        <span className="notes-title">{noteTitle(doc.iterLines())}</span>
        <div className="notes-tools">
          {tool("Acciones ⌘K", "Acciones", () => toggle("actions"), "⌘")}
          {tool("Explorar notas ⌘P", "Explorar notas", () => toggle("browse"), <Glyph name="notes" />)}
          {tool("Nueva nota ⌘N", "Nueva nota", () => run("new"), <Glyph name="plus" />)}
        </div>
      </header>
      <div className="notes-editor" ref={host} />
      {error && <div className="notes-error error" role="alert">{error}</div>}
      <footer className="notes-foot actions">
        <Toast toast={toast} />
        {!toast && !error && (
          <>
            <span key={effects ? count : 0} className={effects ? "tick" : ""}>
              {chars(count)}
            </span>
            {written > 0 && <span className="streak">+{written} {written === 1 ? "palabra" : "palabras"}</span>}
          </>
        )}
      </footer>
      {menu && (
        <Popup
          className={"notes-popup " + menu.kind}
          label={TITLES[menu.kind] ?? PLACEHOLDERS[menu.kind]}
          title={
            menu.kind === "trash" ? (
              <>
                Notas borradas · <kbd>↵</kbd> restaura
              </>
            ) : (
              TITLES[menu.kind]
            )
          }
          placeholder={PLACEHOLDERS[menu.kind]}
          empty={menu.kind === "trash" && !menu.query ? "No hay notas borradas" : undefined}
          items={items}
          menu={menu}
          onMenu={(m) => setMenu(m && { ...menu, ...m })}
          onPick={(o) => pick(menu, o)}
          extra={
            menu.kind === "browse"
              ? (o) => (
                  <span className="row-tools">
                    {tool(o.pinned ? "Desfijar" : "Fijar", o.pinned ? "Desfijar" : "Fijar", () => pin(o.id, !o.pinned).then(refresh), <Glyph name={o.pinned ? "pin-off" : "pin"} />)}
                    {tool("Borrar", "Borrar", () => remove(o.id).then(() => setMenu({ ...menu, at: 0 })), <Glyph name="trash" />)}
                  </span>
                )
              : undefined
          }
        />
      )}
    </main>
  );
}
