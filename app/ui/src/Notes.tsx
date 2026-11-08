import { Fragment, useEffect, useRef, useState, type CSSProperties } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { moveLineDown, moveLineUp } from "@codemirror/commands";
import { openSearchPanel, searchPanelOpen } from "@codemirror/search";
import { Glyph } from "./Glyph";
import { extensions, languages, spark } from "./noteEditor";
import {
  COPY_OPTIONS,
  EMPTY_HISTORY,
  actionOptions,
  browseOptions,
  forget,
  go,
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

type Opened = { id: string; text: string };
type PopupKind = "actions" | "browse" | "trash" | "copy" | "language";
type Popup = { kind: PopupKind; query: string; at: number; range?: [number, number] };

const PLACEHOLDERS: Record<PopupKind, string> = {
  actions: "Buscar acciones…",
  browse: "Buscar notas…",
  trash: "Buscar notas borradas…",
  copy: "Buscar formatos…",
  language: "Buscar lenguajes…",
};
const TITLES: Partial<Record<PopupKind, string>> = { trash: "Notas borradas · ↵ restaura", copy: "Copiar nota como…", language: "Lenguaje del bloque" };
const LANGUAGES: Option[] = [
  { id: "", label: "Texto plano", group: 0 },
  ...languages.map((l) => ({ id: l.alias[0] ?? l.name.toLowerCase(), label: l.name, group: 0 })),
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
  const [note, setNote] = useState<Opened | null>(null);
  const [text, setText] = useState("");
  const [list, setList] = useState<NoteSummary[]>([]);
  const [trash, setTrash] = useState<NoteSummary[]>([]);
  const [popup, setPopup] = useState<Popup | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [history, setHistory] = useState<History>(EMPTY_HISTORY);
  const [zoom, setZoom] = useState(() => stored("notes.zoom", 1));
  const [effects, setEffects] = useState(() => stored("notes.effects", 1) === 1);
  const [baseline, setBaseline] = useState(0);
  const [toast, setToast] = useState("");
  const [error, setError] = useState("");
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const pending = useRef<{ id: string; text: string; timer: number } | null>(null);
  const effectsRef = useRef(effects);
  effectsRef.current = effects;

  const flash = (msg: string) => {
    setToast(msg);
    setTimeout(() => setToast((t) => (t === msg ? "" : t)), 1600);
  };
  const fail = (e: unknown) => setError(String(e));

  /** Guarda ya lo que esté pendiente (antes de cambiar de nota u ocultar la ventana). */
  const flush = async () => {
    const p = pending.current;
    if (!p) return;
    clearTimeout(p.timer);
    pending.current = null;
    await invoke("notes_save", { id: p.id, text: p.text }).catch(fail);
  };

  const refresh = () => invoke<NoteSummary[]>("notes_list").then(setList, fail);

  /** Muestra una nota: estado nuevo de CodeMirror (su deshacer es de esa nota). */
  const show = (o: Opened, remember = true) => {
    const v0 = view.current;
    // Reabrir la misma sin cambios en disco conserva el cursor y el deshacer.
    if (v0 && o.id === noteRef.current?.id && o.text === v0.state.doc.toString()) return v0.focus();
    setNote(o);
    setText(o.text);
    setBaseline(words(o.text));
    setError("");
    if (remember) setHistory((h) => visit(h, o.id));
    const v = view.current;
    if (v) {
      v.setState(EditorState.create({ doc: o.text, extensions: editorExtensions.current }));
      v.dispatch({ selection: { anchor: o.text.length } });
      v.focus();
    }
    refresh();
  };

  const open = async (id?: string | null, remember = true) => {
    await flush();
    const o = await invoke<Opened>("notes_open", { id: id ?? null }).catch(fail);
    if (o) show(o, remember);
  };

  const onChange = (t: string) => {
    setText(t);
    const id = noteRef.current?.id;
    if (!id) return;
    if (pending.current) clearTimeout(pending.current.timer);
    const timer = window.setTimeout(flush, 400);
    pending.current = { id, text: t, timer };
  };
  const noteRef = useRef(note);
  noteRef.current = note;

  // Perezoso: se crean una vez, no en cada render.
  const [editorExt] = useState(() =>
    extensions(
      {
        onChange: (t) => handlers.current.onChange(t),
        onLanguage: (from, to) => setPopup({ kind: "language", query: "", at: 0, range: [from, to] }),
        onCopy: (code) => invoke("notes_copy", { text: code }).then(() => flash("Código copiado"), fail),
        onTaskDone: (pos) => effectsRef.current && view.current && spark(view.current, pos, true),
      },
      () => effectsRef.current,
    ),
  );
  const editorExtensions = useRef(editorExt);

  const current = list.find((n) => n.id === note?.id);
  const close = async () => {
    setPopup(null);
    await flush();
    getCurrentWindow().close(); // Rust solo la oculta
  };

  /** Una acción del ⌘K (y de su atajo). */
  const run = async (id: string) => {
    const v = view.current;
    setPopup(null);
    switch (id) {
      case "new": {
        await flush();
        const o = await invoke<Opened>("notes_create").catch(fail);
        if (o) show(o);
        return;
      }
      case "pin":
        if (!note) return;
        await invoke("notes_pin", { id: note.id, pinned: !current?.pinned }).catch(fail);
        flash(current?.pinned ? "Nota desfijada" : "Nota fijada");
        return refresh();
      case "browse":
        await flush();
        await refresh();
        return setPopup({ kind: "browse", query: "", at: 0 });
      case "trash":
        await invoke<NoteSummary[]>("notes_trash").then(setTrash, fail);
        return setPopup({ kind: "trash", query: "", at: 0 });
      case "back":
      case "forward": {
        const to = go(history, id === "back" ? -1 : 1);
        if (!to) return;
        setHistory(to.history);
        return open(to.id, false);
      }
      case "find":
        return v && (v.focus(), openSearchPanel(v));
      case "copy":
        return setPopup({ kind: "copy", query: "", at: 0 });
      case "up":
      case "down":
        return v && (v.focus(), (id === "up" ? moveLineUp : moveLineDown)(v));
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
      case "delete": {
        if (!note) return;
        await flush();
        await invoke("notes_delete", { id: note.id }).catch(fail);
        const h = forget(history, note.id);
        setHistory(h);
        flash("Nota borrada · recupérala en Notas borradas");
        return open(h.stack[h.at] ?? null, false);
      }
      case "delete_all":
        return setConfirm(true);
    }
  };

  /** Enter o clic en una opción del menú abierto. */
  const pick = async (p: Popup, o: Option) => {
    setPopup(null);
    if (p.kind === "actions") return run(o.id);
    if (p.kind === "browse") return open(o.id);
    if (p.kind === "trash") {
      const r = await invoke<Opened>("notes_restore", { id: o.id }).catch(fail);
      if (r) (show(r), flash("Nota restaurada"));
      return;
    }
    if (p.kind === "copy") {
      const out = o.id === "plain" ? plainText(text) : text;
      return invoke("notes_copy", { text: out }).then(() => flash(`Copiada como ${o.label.toLowerCase()}`), fail);
    }
    if (p.kind === "language" && p.range && view.current) {
      view.current.dispatch({ changes: { from: p.range[0], to: p.range[1], insert: o.id } });
      view.current.focus();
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

  const options = (p: Popup): Option[] => {
    const now = Date.now();
    switch (p.kind) {
      case "actions":
        return actionOptions({ pinned: !!current?.pinned, back: !!go(history, -1), forward: !!go(history, 1), effects }, p.query);
      case "browse":
        return browseOptions(list, note?.id ?? null, p.query, now);
      case "trash":
        return trashOptions(trash, p.query, now);
      case "copy":
        return COPY_OPTIONS.filter((o) => o.label.toLowerCase().includes(p.query.toLowerCase()));
      case "language":
        return LANGUAGES.filter((o) => o.label.toLowerCase().includes(p.query.toLowerCase()));
    }
  };

  const toggle = (kind: PopupKind) => (popup?.kind === kind ? setPopup(null) : kind === "browse" ? run("browse") : setPopup({ kind, query: "", at: 0 }));

  const handlers = useRef({ run, pick, options, close, toggle, deleteAll, onChange });
  handlers.current = { run, pick, options, close, toggle, deleteAll, onChange };
  const live = useRef({ popup, confirm });
  live.current = { popup, confirm };

  // El editor se crea una vez; cada nota le da un estado nuevo.
  useEffect(() => {
    view.current = new EditorView({ parent: host.current!, state: EditorState.create({ extensions: editorExtensions.current }) });
    open();
    const unlisten = listen("notes://open", () => {
      // Al mostrarse: relee la vigente (pudo editarse fuera) salvo con cambios sin guardar.
      if (!pending.current) open(noteRef.current?.id, false);
      else view.current?.focus();
    });
    const onBlur = () => void flush();
    window.addEventListener("blur", onBlur);
    return () => {
      unlisten.then((f) => f());
      window.removeEventListener("blur", onBlur);
      view.current?.destroy();
    };
  }, []);

  useEffect(() => {
    if (!popup) view.current?.focus();
  }, [popup === null]);

  // Fase de captura: los atajos de Notes ganan a los de CodeMirror (⌘[ ⌘] sangraban).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const { popup, confirm } = live.current;
      const { run, pick, options, close, toggle, deleteAll } = handlers.current;
      if (e.isComposing) return;
      const k = e.key.toLowerCase();
      const handled = () => (e.preventDefault(), e.stopPropagation());
      if (confirm) {
        if (e.key === "Enter") (handled(), deleteAll());
        else if (e.key === "Escape") (handled(), setConfirm(false));
        return;
      }
      const meta = e.metaKey && !e.ctrlKey && !e.altKey;
      // En teclados españoles los corchetes llevan ⌥: ⌘[ y ⌘] se aceptan con o sin ella.
      const bracket = e.metaKey && !e.ctrlKey && !e.shiftKey && (e.key === "[" || e.key === "]" || e.code === "BracketLeft" || e.code === "BracketRight");
      const action = (() => {
        if (bracket) return e.key === "[" || (e.key !== "]" && e.code === "BracketLeft") ? "back" : "forward";
        if (meta && !e.shiftKey) {
          const map: Record<string, string> = { n: "new", p: "browse", "[": "back", "]": "forward", "0": "zoom_reset", "=": "zoom_in", "+": "zoom_in", "-": "zoom_out", ",": "settings" };
          if (k === "k") return "toggle-actions";
          if (k === "w") return "close";
          if (k === "f" && popup) return "find";
          return map[k];
        }
        if (meta && e.shiftKey) return ({ p: "pin", c: "copy" } as Record<string, string>)[k];
        if (e.ctrlKey && !e.metaKey && k === "x") return e.shiftKey ? "delete_all" : "delete";
      })();
      if (action) {
        handled();
        if (action === "toggle-actions") toggle("actions");
        else if (action === "close") close();
        else if (action === "browse" || action === "copy") toggle(action);
        else run(action);
        return;
      }
      if (popup) {
        const items = options(popup);
        const n = Math.max(items.length, 1);
        const arrow = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
        if (arrow) setPopup({ ...popup, at: (popup.at + arrow + n) % n });
        else if (e.key === "Enter" && items[popup.at]) pick(popup, items[popup.at]);
        else if (e.key === "Escape") setPopup(null);
        else return; // el resto es del campo de búsqueda del menú
        handled();
        return;
      }
      // Esc con la búsqueda abierta la cierra CodeMirror; si no, oculta la ventana.
      if (e.key === "Escape" && !(view.current && searchPanelOpen(view.current.state))) {
        handled();
        close();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const items = popup ? options(popup) : [];
  const written = Math.max(words(text) - baseline, 0);
  const chars = [...text].length;

  return (
    <main className="notes" style={{ "--note-zoom": zoom } as CSSProperties}>
      <header className="notes-head" data-tauri-drag-region>
        <span className="notes-title">{noteTitle(text)}</span>
        <div className="notes-tools">
          <button type="button" title="Acciones ⌘K" aria-label="Acciones" onMouseDown={(e) => (e.preventDefault(), toggle("actions"))}>
            ⌘
          </button>
          <button type="button" title="Explorar notas ⌘P" aria-label="Explorar notas" onMouseDown={(e) => (e.preventDefault(), toggle("browse"))}>
            <Glyph name="notes" />
          </button>
          <button type="button" title="Nueva nota ⌘N" aria-label="Nueva nota" onMouseDown={(e) => (e.preventDefault(), run("new"))}>
            <Glyph name="plus" />
          </button>
        </div>
      </header>
      <div className={"notes-editor" + (effects ? " effects" : "")} ref={host} />
      <footer className="notes-foot">
        {error ? (
          <span className="error">{error}</span>
        ) : toast ? (
          <span className="toast">{toast}</span>
        ) : (
          <>
            <span key={effects ? chars : 0} className={effects ? "tick" : ""}>
              {chars} {chars === 1 ? "carácter" : "caracteres"}
            </span>
            {written > 0 && <span className="streak">+{written} {written === 1 ? "palabra" : "palabras"}</span>}
          </>
        )}
      </footer>
      {popup && (
        <div className={"popup notes-popup " + popup.kind} role="dialog" aria-label={TITLES[popup.kind] ?? PLACEHOLDERS[popup.kind]}>
          {TITLES[popup.kind] && <div className="popup-title">{TITLES[popup.kind]}</div>}
          <ul role="listbox">
            {items.map((o, i) => (
              <Fragment key={o.id || "plain"}>
                {o.section && o.section !== items[i - 1]?.section ? (
                  <>
                    {i > 0 && <li role="separator" />}
                    <li className="section">{o.section}</li>
                  </>
                ) : (
                  i > 0 && o.group !== items[i - 1].group && <li role="separator" />
                )}
                <li
                  role="option"
                  aria-selected={i === popup.at}
                  className={(o.sub ? "two-line" : "") + (o.danger ? " danger" : "")}
                  onMouseMove={() => i !== popup.at && setPopup({ ...popup, at: i })}
                  onMouseDown={(e) => (e.preventDefault(), pick(popup, o))}
                >
                  {o.icon && <Glyph name={o.icon} />}
                  <span className="label">
                    {o.label}
                    {o.sub && <small>{o.sub}</small>}
                  </span>
                  {popup.kind === "browse" && (
                    <span className="row-tools">
                      <button
                        type="button"
                        title={o.pinned ? "Desfijar" : "Fijar"}
                        onMouseDown={(e) => (
                          e.preventDefault(), e.stopPropagation(), invoke("notes_pin", { id: o.id, pinned: !o.pinned }).then(refresh, fail)
                        )}
                      >
                        <Glyph name={o.pinned ? "pin-off" : "pin"} />
                      </button>
                      <button
                        type="button"
                        title="Borrar"
                        onMouseDown={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          if (o.id === note?.id) return run("delete").then(() => setPopup({ ...popup, at: 0 }));
                          invoke("notes_delete", { id: o.id }).then(() => (setHistory((h) => forget(h, o.id)), refresh()), fail);
                        }}
                      >
                        <Glyph name="trash" />
                      </button>
                    </span>
                  )}
                  {o.keys?.map((key) => (
                    <kbd key={key}>{key}</kbd>
                  ))}
                </li>
              </Fragment>
            ))}
            {!items.length && <li className="empty">{popup.kind === "trash" && !popup.query ? "No hay notas borradas" : "Sin resultados"}</li>}
          </ul>
          <input autoFocus spellCheck={false} placeholder={PLACEHOLDERS[popup.kind]} value={popup.query} onChange={(e) => setPopup({ ...popup, query: e.target.value, at: 0 })} />
        </div>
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
