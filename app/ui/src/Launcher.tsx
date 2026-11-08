import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { initial, onKey, typed, type Row, type State } from "./keys";

type Opened = { source: string; preview: string; rows: Row[] };

/** Búsqueda de comandos. `onOpen` avisa a la raíz; `onLaunch` pasa a la vista de resultado. */
export function Launcher({ onOpen, onLaunch }: { onOpen: () => void; onLaunch: (review: boolean) => void }) {
  const [opened, setOpened] = useState<Opened>({ source: "", preview: "", rows: [] });
  const [rows, setRows] = useState<Row[]>([]);
  const [state, setState] = useState<State>(initial);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const unlisten = listen<Opened>("launcher://open", (e) => {
      setOpened(e.payload);
      setRows(e.payload.rows);
      setState(initial);
      onOpen();
      input.current?.focus();
    });
    return () => void unlisten.then((f) => f());
  }, [onOpen]);

  const change = (s: State) => {
    if (s.query !== state.query) invoke<Row[]>("search", { query: s.query }).then(setRows);
    setState(s);
  };

  const keyDown = (e: KeyboardEvent) => {
    const r = onKey(state, rows, { key: e.key, meta: e.metaKey, ctrl: e.ctrlKey });
    if (!r.handled) return;
    e.preventDefault();
    change(r.state);
    const fx = r.effect;
    if (fx?.type === "launch") {
      onLaunch(fx.review);
      invoke("launch", { id: fx.id, argument: fx.argument });
    } else if (fx?.type === "close") {
      invoke("close_launcher");
    } else if (fx?.type === "settings") {
      invoke("open_settings");
    }
  };

  // Solo en depuración (e2e): `zapdos --launcher-key=<tecla>` entra por el mismo camino que el
  // teclado, porque las teclas de System Events no llegan al campo del panel.
  const keyDownRef = useRef(keyDown);
  keyDownRef.current = keyDown;
  useEffect(() => {
    const unlisten = listen<string>("debug://launcher-key", ({ payload }) => {
      const meta = payload.startsWith("Meta+");
      const key = meta ? payload.slice(5) : payload;
      keyDownRef.current({ key, metaKey: meta, ctrlKey: false, preventDefault: () => {} } as KeyboardEvent);
    });
    return () => void unlisten.then((f) => f());
  }, []);

  const arg = rows.find((r) => r.id === state.argumentFor);
  return (
    <main>
      <input
        ref={input}
        className="search"
        autoFocus
        spellCheck={false}
        placeholder={arg ? `Argumento para «${arg.title}»` : "Buscar comandos…"}
        value={arg ? state.argument : state.query}
        onChange={(e) => change(typed(state, e.target.value))}
        onKeyDown={keyDown}
      />
      <div className="context">
        <strong>{opened.source}</strong> {opened.preview}
      </div>
      <ul className="rows">
        {rows.map((r, i) => (
          <li
            key={r.id}
            className={(i === state.selected ? "selected " : "") + (r.state === "disabled" ? "disabled" : "")}
            onMouseMove={() => i !== state.selected && setState({ ...state, selected: i })}
          >
            <span className="icon">{r.title.charAt(0).toUpperCase()}</span>
            <span className="title">{r.title}</span>
            {r.state === "disabled" && <span className="meta">requiere selección</span>}
            {r.hotkey && <kbd>{r.hotkey}</kbd>}
            {r.model && (
              <span className="meta">
                {r.provider}/{r.model}
              </span>
            )}
          </li>
        ))}
      </ul>
      <footer>↵ Ejecutar ⌘↵ Sin acción ⇥ Argumento ⌘, Ajustes Esc Cerrar</footer>
    </main>
  );
}
