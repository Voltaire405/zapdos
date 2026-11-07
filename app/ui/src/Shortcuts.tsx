import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { accelerator } from "./recorder";

/** `label`: el atajo con los símbolos de macOS, ya formateado en Rust. */
type Entry = { target: string; title: string; hotkey: string | null; label: string | null };
type Applied = { status: "ok" | "unchanged" | "spotlight" | "rejected"; message: string };

/** Sección «Atajos» de Ajustes: un grabador por atajo. Rust valida, guarda y aplica. */
export function Shortcuts() {
  const [entries, setEntries] = useState<Entry[]>([]);
  const [recording, setRecording] = useState<string | null>(null);
  const [result, setResult] = useState<{ target: string } & Applied>();
  const fields = useRef(new Map<string, HTMLButtonElement>());

  const load = () => invoke<Entry[]>("hotkeys").then(setEntries);
  // Ajustes abierto en «Atajos» (p. ej. el atajo del launcher falló al arrancar): enfoca su
  // grabador. Enfocar no graba; Espacio o un clic, sí.
  useEffect(() => {
    const focus = (section: string) => section === "atajos" && fields.current.get("launcher")?.focus();
    load().then(() => setTimeout(() => focus(location.hash.split(":")[1] ?? ""), 100));
    const unlisten = listen<string>("settings://open", (e) => (load(), focus(e.payload)));
    return () => void unlisten.then((f) => f());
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
    <div className="shortcuts">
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
              {recording === e.target ? "Pulsa la combinación…" : e.label ?? "Sin atajo"}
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
    </div>
  );
}
