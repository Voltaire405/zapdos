import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { EditorState, Text } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { openSearchPanel, searchPanelOpen } from "@codemirror/search";
import { Glyph } from "./Glyph";
import { Popup } from "./Popup";
import { extensions, languages, moveItem } from "./noteEditor";
import {
  COPY_OPTIONS,
  EMPTY_HISTORY,
  actionOptions,
  browseOptions,
  chars,
  detectLanguage,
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
/** El menú abierto; el de lenguaje trae la etiqueta que reemplaza (`range`) y el código del bloque. */
type Menu = { kind: PopupKind; query: string; at: number; range?: [number, number]; code?: string };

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

/** Zapdos Notes: una nota markdown a la vez en una ventana siempre al frente. Se guarda sola. */
export function Notes() {
  const [note, setNote] = useState<Note | null>(null);
  // El documento de CodeMirror (inmutable): título y contador sin copiarlo a un string.
  const [doc, setDoc] = useState<Text>(Text.empty);
  const [list, setList] = useState<NoteSummary[]>([]);
  const [trash, setTrash] = useState<NoteSummary[]>([]);
  const [menu, setMenu] = useState<Menu | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [history, setHistory] = useState<History>(EMPTY_HISTORY);
  const [zoom, setZoom] = useState(() => stored("notes.zoom", 1));
  const [effects, setEffects] = useState(() => stored("notes.effects", 1) === 1);
  // Palabras escritas desde que se abrió la nota; se cuentan al guardar, no en cada tecla.
  const [written, setWritten] = useState(0);
  const [toast, setToast] = useState("");
  const [error, setError] = useState("");
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const pending = useRef<{ id: string; timer: number } | null>(null);
  const baseline = useRef(0);

  const flash = (msg: string) => {
    setToast(msg);
    setTimeout(() => setToast((t) => (t === msg ? "" : t)), 1600);
  };
  const fail = (e: unknown) => setError(String(e));
  const refresh = () => invoke<NoteSummary[]>("notes_list").then(setList, fail);

  /** Guarda ya lo pendiente (antes de cambiar de nota u ocultar la ventana): el texto es el del
   * editor, que siempre muestra la nota pendiente. */
  const flush = async () => {
    const p = pending.current;
    if (!p || !view.current) return;
    clearTimeout(p.timer);
    pending.current = null;
    const text = view.current.state.doc.toString();
    setWritten(Math.max(words(text) - baseline.current, 0));
    await invoke("notes_save", { id: p.id, text }).catch(fail);
  };

  /** Muestra una nota: estado nuevo de CodeMirror (su deshacer es de esa nota). */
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
    pending.current = { id, timer: window.setTimeout(() => latest.current.flush(), 400) };
  };

  // Perezoso: se crean una vez; leen lo vigente por `latest`.
  const [ext] = useState(() =>
    extensions(
      {
        onChange: (d) => latest.current.onChange(d),
        onLanguage: (from, to, code) => setMenu({ kind: "language", query: "", at: 0, range: [from, to], code }),
        onCopy: (code) => invoke("notes_copy", { text: code }).then(() => flash("Código copiado"), fail),
      },
      () => latest.current.effects,
    ),
  );

  const close = async () => {
    setMenu(null);
    await flush();
    getCurrentWindow().close(); // Rust solo la oculta
  };

  /** Abre (o cierra, si ya está abierto) un menú; explorar y borradas traen antes su lista. */
  const toggle = async (kind: PopupKind) => {
    if (latest.current.menu?.kind === kind) return setMenu(null);
    if (kind === "browse") await flush().then(refresh);
    if (kind === "trash") await invoke<NoteSummary[]>("notes_trash").then(setTrash, fail);
    setMenu({ kind, query: "", at: 0 });
  };

  const pin = async (id: string, pinned: boolean) => {
    await invoke("notes_pin", { id, pinned }).catch(fail);
    if (id === note?.id) setNote({ id, pinned });
  };

  /** Una acción del ⌘K (y de su atajo). */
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
        await pin(note.id, !note.pinned);
        return flash(note.pinned ? "Nota desfijada" : "Nota fijada");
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
        return setConfirm(true);
    }
  };

  /** Borra `id`; si es la abierta, abre la anterior del historial (o la que elija Rust). */
  const remove = async (id: string) => {
    if (id === note?.id) await flush();
    await invoke("notes_delete", { id }).catch(fail);
    const h = forget(history, id);
    setHistory(h);
    if (id !== note?.id) return refresh();
    flash("Nota borrada · recupérala en Notas borradas");
    await open(h.stack[h.at] ?? null, false);
    refresh();
  };

  /** Enter o clic en una opción del menú abierto. */
  const pick = async (m: Menu, o: Option) => {
    setMenu(null);
    const v = view.current;
    if (m.kind === "actions") return run(o.id);
    if (m.kind === "browse") return open(o.id);
    if (m.kind === "trash") {
      const r = await invoke<Opened>("notes_restore", { id: o.id }).catch(fail);
      return r && (show(r), flash("Nota restaurada"));
    }
    if (m.kind === "copy" && v) {
      const text = v.state.doc.toString();
      const out = o.id === "plain" ? plainText(text) : text;
      return invoke("notes_copy", { text: out }).then(() => flash(`Copiada como ${o.label.toLowerCase()}`), fail);
    }
    if (m.kind === "language" && m.range && v) {
      const tag = o.id === "auto" ? detectLanguage(m.code ?? "") : o.id;
      if (tag === null) return flash("No se reconoció el lenguaje");
      v.dispatch({ changes: { from: m.range[0], to: m.range[1], insert: tag } });
      v.focus();
    }
  };

  const deleteAll = async () => {
    setConfirm(false);
    await flush();
    await invoke("notes_delete_all").catch(fail);
    setHistory(EMPTY_HISTORY);
    flash("Notas borradas · recupéralas en Notas borradas");
    open(null);
  };

  // Solo cambian con el menú, su búsqueda o sus datos: mover la selección no los recalcula.
  const items = useMemo((): Option[] => {
    if (!menu) return [];
    const q = menu.query;
    switch (menu.kind) {
      case "actions":
        return actionOptions({ pinned: !!note?.pinned, back: !!go(history, -1), forward: !!go(history, 1), effects }, q);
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
  const latest = useRef({ note, menu, confirm, effects, items, run, pick, close, toggle, deleteAll, onChange, flush, open });
  latest.current = { note, menu, confirm, effects, items, run, pick, close, toggle, deleteAll, onChange, flush, open };

  // El editor se crea una vez; cada nota le da un estado nuevo.
  useEffect(() => {
    view.current = new EditorView({ parent: host.current!, state: EditorState.create({ extensions: ext }) });
    open();
    const unlisten = listen("notes://open", () => {
      // Al mostrarse: relee la vigente (pudo editarse fuera) salvo con cambios sin guardar.
      if (!pending.current) latest.current.open(latest.current.note?.id, false);
      else view.current?.focus();
    });
    const onBlur = () => void latest.current.flush();
    window.addEventListener("blur", onBlur);
    return () => {
      unlisten.then((f) => f());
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
      const { menu, confirm, items, run, pick, close, toggle, deleteAll } = latest.current;
      if (e.isComposing) return;
      const handled = () => (e.preventDefault(), e.stopPropagation());
      if (confirm) {
        if (e.key === "Enter") (handled(), deleteAll());
        else if (e.key === "Escape") (handled(), setConfirm(false));
        return;
      }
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
      if (menu) {
        const n = Math.max(items.length, 1);
        const arrow = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
        if (arrow) setMenu({ ...menu, at: (menu.at + arrow + n) % n });
        else if (e.key === "Enter" && items[menu.at]) pick(menu, items[menu.at]);
        else if (e.key === "Escape") setMenu(null);
        else return; // el resto es del campo de búsqueda del menú
        return handled();
      }
      // Esc con la búsqueda abierta la cierra CodeMirror; si no, oculta la ventana.
      if (e.key === "Escape" && !(view.current && searchPanelOpen(view.current.state))) (handled(), close());
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const count = doc.length;
  // Botón de la cabecera o de una fila de explorar (sin elegir la fila: no propaga).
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
      <footer className="notes-foot">
        {error ? (
          <span className="error">{error}</span>
        ) : toast ? (
          <span className="toast">{toast}</span>
        ) : (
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
          at={menu.at}
          query={menu.query}
          onHover={(at) => setMenu({ ...menu, at })}
          onPick={(o) => pick(menu, o)}
          onQuery={(query) => setMenu({ ...menu, query, at: 0 })}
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
      {confirm && (
        <div className="launcher-confirm" role="alertdialog">
          <p>¿Borrar todas las notas? Quedan en «Notas borradas» durante 30 días.</p>
          <button type="button" onMouseDown={(e) => (e.preventDefault(), deleteAll())}>
            Borrar todas
          </button>{" "}
          <button type="button" onMouseDown={(e) => (e.preventDefault(), setConfirm(false))}>
            Cancelar
          </button>
        </div>
      )}
    </main>
  );
}
