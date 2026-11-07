import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { symbols } from "./Launcher";
import { accelerator } from "./recorder";

type Entry = { target: string; title: string; hotkey: string | null };
type Applied = { status: "ok" | "unchanged" | "spotlight" | "rejected"; message: string };

declare global {
  interface Window {
    /** Grabador a enfocar al abrir (lo pone Rust si el atajo del launcher falla al arrancar). */
    __ZAPDOS_FOCUS__?: string;
  }
}

/** Sección «Atajos» de Ajustes: un grabador por atajo. Rust valida, guarda y aplica. */
export function Shortcuts() {
  const [entries, setEntries] = useState<Entry[]>([]);
  const [recording, setRecording] = useState<string | null>(null);
  const [result, setResult] = useState<{ target: string } & Applied>();
  const fields = useRef(new Map<string, HTMLButtonElement>());

  const load = () => invoke<Entry[]>("hotkeys").then(setEntries);
  useEffect(() => {
    load().then(() => {
      const focus = window.__ZAPDOS_FOCUS__;
      if (focus) fields.current.get(focus)?.focus();
    });
  }, []);

  // Graba al hacer clic (o Espacio con el foco), no al enfocar: enfocar no suelta atajos.
  // Mientras graba, los atajos globales se sueltan para que la combinación llegue aquí.
  const start = (target: string) => {
    setRecording(target);
    invoke("record", { on: true });
  };
  const stop = () => {
    if (recording) invoke("record", { on: false });
    setRecording(null);
  };
  const save = async (target: string, hotkey: string) => {
    const r = await invoke<Applied>("save_hotkey", { target, hotkey });
    setResult({ target, ...r });
    await load();
  };

  const keyDown = (target: string, e: KeyboardEvent) => {
    if (recording !== target) return;
    e.preventDefault();
    const plain = !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey;
    if (e.key === "Escape" && plain) return stop();
    const hotkey = accelerator(e);
    if (!hotkey) return;
    save(target, hotkey).finally(stop);
  };

  return (
    <section className="shortcuts">
      <h2>Atajos</h2>
      <ul className="rows">
        {entries.map((e) => (
          <li key={e.target}>
            <span className="title">{e.title}</span>
            <button
              ref={(b) => void (b ? fields.current.set(e.target, b) : fields.current.delete(e.target))}
              className={"recorder" + (recording === e.target ? " recording" : "")}
              onClick={() => start(e.target)}
              onBlur={stop}
              onKeyDown={(k) => keyDown(e.target, k)}
            >
              {recording === e.target ? "Pulsa la combinación…" : e.hotkey ? symbols(e.hotkey) : "Sin atajo"}
            </button>
            {/* Con Spotlight activo, ⌘Space nunca llega al WebView: se elige con un botón. */}
            {e.target === "launcher" && (
              <button onClick={() => save("launcher", "Cmd+Space")}>Usar ⌘Space</button>
            )}
          </li>
        ))}
      </ul>
      {result && result.status !== "spotlight" && (
        <p className={result.status === "rejected" ? "error" : "meta"}>{result.message}</p>
      )}
      {result?.status === "spotlight" && (
        <div className="guide">
          <p>
            Spotlight usa ⌘Space. Para dárselo a Zapdos, abre System Settings → Keyboard → Keyboard
            Shortcuts… → Spotlight, desmarca «Show Spotlight search» y vuelve a pulsar «Usar ⌘Space».
          </p>
          <button onClick={() => invoke("open_keyboard_settings")}>Abrir ajustes de Teclado</button>
        </div>
      )}
      <p className="meta">Haz clic en un atajo y pulsa la combinación. Esc cancela.</p>
    </section>
  );
}
