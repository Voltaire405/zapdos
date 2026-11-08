import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Dropdown } from "./Dropdown";
import { Glyph } from "./Glyph";
import { USES } from "./keys";
import { Recorder } from "./HotkeyRecorder";
import {
  EFFORTS,
  MARKERS,
  argumentMarker,
  effortsOf,
  insert,
  missing,
  withModel,
  type Draft,
  type ModelInfo,
} from "./draft";

/** Lo que envía Rust (`editor::View`). */
type View = { draft: Draft; hotkey_label: string | null; models: ModelInfo[]; default_model: ModelInfo };
type Applied = { status: string; message: string };
/** El menú `{` del prompt: `typed` si lo abrió la tecla (Esc deja la llave escrita). */
type MarkerMenu = { index: number; start: number; end: number; typed: boolean; naming: string | null };

/** Editor de comandos: `id` null crea uno nuevo (`from`: una copia de ese comando). ⌘Enter
 * guarda (Rust vuelve al launcher); Esc o ← vuelven, con confirmación si hay cambios. */
export function Editor({ id, from, onBack }: { id: string | null; from?: string; onBack: () => void }) {
  const [view, setView] = useState<View>();
  const [draft, setDraft] = useState<Draft>();
  const [label, setLabel] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [hotkeyMsg, setHotkeyMsg] = useState("");
  const [tried, setTried] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [menu, setMenu] = useState<MarkerMenu | null>(null);
  const prompt = useRef<HTMLTextAreaElement>(null);
  const title = useRef<HTMLInputElement>(null);

  useEffect(() => {
    invoke<View>("editor_state", { id, from })
      .then((v) => (setView(v), setDraft(v.draft), setLabel(v.hotkey_label)))
      .catch((e) => setError(String(e)));
  }, [id, from]);
  useEffect(() => title.current?.focus(), [view]);
  // Con cambios sin guardar, Rust ignora los atajos de comando: no descartan el borrador.
  const dirty = !!view && JSON.stringify(draft) !== JSON.stringify(view.draft);
  useEffect(() => void invoke("editor_dirty", { dirty }), [dirty]);
  // Solo en depuración (e2e): `--editor-key=<tecla>` y `--editor-set=<json>` entran como
  // el teclado y los campos, porque System Events no escribe en el panel.
  const keyDownRef = useRef<(e: KeyboardEvent) => void>(() => {});
  useEffect(() => {
    if (!import.meta.env.DEV && import.meta.env.TAURI_ENV_DEBUG !== "true") return;
    const unlisten = [
      listen<string>("debug://editor-key", ({ payload }) => {
        const meta = payload.startsWith("Meta+");
        const key = meta ? payload.slice(5) : payload;
        keyDownRef.current({ key, metaKey: meta, ctrlKey: false, defaultPrevented: false, preventDefault: () => {} } as KeyboardEvent);
      }),
      listen<string>("debug://editor-set", ({ payload }) => setDraft((d) => d && { ...d, ...JSON.parse(payload) })),
    ];
    return () => unlisten.forEach((p) => p.then((f) => f()));
  }, []);

  if (!view || !draft) return <main className="editor">{error && <p className="error">{error}</p>}</main>;

  const set = (patch: Partial<Draft>) => setDraft({ ...draft, ...patch });
  const invalid = tried ? missing(draft) : [];
  const back = () => (dirty ? setConfirm(true) : onBack());

  const save = async () => {
    setTried(true);
    if (missing(draft).length) return;
    try {
      await invoke("save_command", { id, from, draft });
    } catch (e) {
      setError(String(e));
    }
  };

  const openMenu = (typed: boolean) => {
    const t = prompt.current!;
    // Las flechas y Enter las lleva el textarea: con el botón, el foco debe seguir (o volver) a él.
    t.focus();
    setMenu({ index: 0, start: t.selectionStart, end: t.selectionEnd, typed, naming: null });
  };
  const closeMenu = (m: MarkerMenu, snippet: string | null) => {
    setMenu(null);
    const text = snippet ?? (m.typed ? "{" : "");
    const r = insert(draft.prompt, m.start, m.end, text);
    set({ prompt: r.text });
    requestAnimationFrame(() => (prompt.current?.focus(), prompt.current?.setSelectionRange(r.caret, r.caret)));
  };
  const choose = (m: MarkerMenu, index: number) => {
    const marker = MARKERS[index].marker;
    if (marker) closeMenu(m, marker);
    else setMenu({ ...m, index, naming: "" });
  };

  const promptKey = (e: KeyboardEvent) => {
    if (menu && menu.naming === null) {
      const n = MARKERS.length;
      if (e.key === "ArrowDown") setMenu({ ...menu, index: (menu.index + 1) % n });
      else if (e.key === "ArrowUp") setMenu({ ...menu, index: (menu.index + n - 1) % n });
      else if (e.key === "Enter" && !e.metaKey) choose(menu, menu.index);
      else if (e.key === "Escape") closeMenu(menu, null);
      else return;
      e.preventDefault();
    } else if (e.key === "{" && !e.metaKey && !e.ctrlKey) {
      e.preventDefault();
      openMenu(true);
    }
  };
  const nameKey = (e: KeyboardEvent) => {
    if (!menu || menu.naming === null) return;
    if (e.key === "Enter" && !e.metaKey) {
      e.preventDefault();
      const marker = argumentMarker(menu.naming);
      if (marker) closeMenu(menu, marker);
    } else if (e.key === "Escape") {
      e.preventDefault();
      closeMenu(menu, null);
    }
  };

  const keyDown = (e: KeyboardEvent) => {
    if (e.defaultPrevented) return;
    if (confirm) {
      if (e.key === "Escape") (e.preventDefault(), setConfirm(false));
      return;
    }
    if (e.key === "Enter" && e.metaKey) {
      e.preventDefault();
      save();
    } else if (e.key === "Escape") {
      e.preventDefault();
      if (menu) closeMenu(menu, null);
      else back();
    }
  };
  keyDownRef.current = keyDown;

  const onHotkey = async (hotkey: string) => {
    const r = await invoke<Applied>("check_hotkey", { target: id ?? "", hotkey });
    if (r.status === "ok") {
      setDraft((d) => d && { ...d, hotkey });
      setLabel(r.message);
      setHotkeyMsg("");
    } else setHotkeyMsg(r.message);
  };

  const efforts = effortsOf(draft.model, view.models, view.default_model.id);
  const heading = id ? "Editar comando" : from ? "Duplicar comando" : "Crear comando";
  return (
    <main className="editor" onKeyDown={keyDown}>
      <div className="editor-head">
        <button type="button" className="icon-button" aria-label="Volver al launcher" onClick={back}>
          ‹
        </button>
        <span>{heading}</span>
      </div>
      <section className="form">
        {/* Izquierda: el prompt, que es el comando; derecha: cómo se ejecuta. */}
        <div className="column prompt-column">
          <label htmlFor="prompt">Prompt</label>
          <div className="prompt-box">
            <textarea
              id="prompt"
              ref={prompt}
              className={invalid.includes("prompt") ? "invalid" : ""}
              value={draft.prompt}
              spellCheck={false}
              onChange={(e) => set({ prompt: e.target.value })}
              onKeyDown={promptKey}
            />
            <button type="button" className="marker-button" title="Insertar marcador" onMouseDown={(e) => e.preventDefault()} onClick={() => openMenu(false)}>
              {"{ }"}
            </button>
            {menu && (
              <ul className="menu markers" role="listbox">
                {MARKERS.map((m, i) => (
                  <li
                    key={m.label}
                    role="option"
                    aria-selected={i === menu.index}
                    onMouseMove={() => menu.naming === null && i !== menu.index && setMenu({ ...menu, index: i })}
                    onMouseDown={(e) => (e.preventDefault(), choose(menu, i))}
                  >
                    <span className="icons">
                      {USES[m.use].icons.map((g) => (
                        <Glyph key={g} name={g} />
                      ))}
                    </span>
                    {m.label}
                  </li>
                ))}
                {menu.naming !== null && (
                  <li>
                    <input
                      autoFocus
                      placeholder="Nombre del argumento"
                      value={menu.naming}
                      onChange={(e) => setMenu({ ...menu, naming: e.target.value })}
                      onKeyDown={nameKey}
                    />
                  </li>
                )}
              </ul>
            )}
          </div>
          <p className="help">
            Escribe <code>{"{"}</code> para insertar un marcador: la selección, el portapapeles o un argumento.
          </p>
          {hotkeyMsg && <p className="error">{hotkeyMsg}</p>}
          {invalid.length > 0 && <p className="error">Falta el nombre o el prompt.</p>}
          {error && <p className="error">{error}</p>}
        </div>
        <div className="column">
          <label>
            Nombre
            <input
              ref={title}
              className={"control" + (invalid.includes("title") ? " invalid" : "")}
              value={draft.title}
              spellCheck={false}
              placeholder="Nombre del comando"
              onChange={(e) => set({ title: e.target.value })}
            />
          </label>
          <div className="field">
            Modelo
            <Dropdown
              label="Modelo"
              options={[
                { value: null as string | null, label: `Predeterminado (${view.default_model.name})`, icon: "cube" },
                ...view.models.map((m) => ({ value: m.id as string | null, label: m.name, icon: "cube" })),
              ]}
              value={draft.model}
              onChange={(model) => setDraft(withModel(draft, model, view.models, view.default_model.id))}
            />
          </div>
          <div className="field">
            Esfuerzo de razonamiento
            <Dropdown
              label="Esfuerzo de razonamiento"
              options={[
                { value: null as string | null, label: "Predeterminado", icon: "cube" },
                ...efforts.map((e) => ({ value: e as string | null, label: EFFORTS[e] ?? e, icon: "cube" })),
              ]}
              value={draft.effort}
              onChange={(effort) => set({ effort })}
            />
          </div>
          <div className="field">
            Acción primaria
            <Dropdown
              label="Acción primaria"
              options={[
                { value: "paste" as Draft["output"], label: "Pegar en la app", icon: "paste" },
                { value: "copy" as Draft["output"], label: "Copiar al portapapeles", icon: "copy" },
              ]}
              value={draft.output}
              onChange={(output) => set({ output })}
            />
          </div>
          <div className="field">
            Atajo
            <span className="hotkey">
              <Recorder label={label} onHotkey={onHotkey} />
              {draft.hotkey && (
                <button type="button" className="icon-button" aria-label="Quitar atajo" title="Quitar atajo" onClick={() => (set({ hotkey: null }), setLabel(null))}>
                  ×
                </button>
              )}
            </span>
          </div>
        </div>
      </section>
      {confirm && (
        <div className="confirm" role="alertdialog">
          <p>¿Descartar los cambios sin guardar?</p>
          <button type="button" autoFocus onClick={onBack}>
            Descartar
          </button>{" "}
          <button type="button" onClick={() => setConfirm(false)}>
            Seguir editando
          </button>
        </div>
      )}
      <footer className="actions">
        <div className="pill">
          <button type="button" className="primary" onMouseDown={(e) => (e.preventDefault(), save())}>
            <Glyph name="check" />
            {id ? "Guardar cambios" : "Crear comando"}
            <kbd>⌘</kbd>
            <kbd>↵</kbd>
          </button>
        </div>
      </footer>
    </main>
  );
}
