import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Glyph } from "./Glyph";
import { Pref } from "./Pref";
import { Recorder } from "./HotkeyRecorder";

/** `label`: el atajo con los símbolos de macOS, ya formateado en Rust. */
type Entry = { target: string; title: string; hotkey: string | null; label: string | null };
type Applied = { status: "ok" | "unchanged" | "spotlight" | "rejected"; message: string };

/** Sección «Atajos» de Ajustes: un grabador por atajo. Rust valida, guarda y aplica. */
export function Shortcuts() {
  const [entries, setEntries] = useState<Entry[]>([]);
  const [result, setResult] = useState<{ target: string } & Applied>();
  const fields = useRef(new Map<string, HTMLButtonElement>());

  const load = () => invoke<Entry[]>("hotkeys").then(setEntries);
  // La pestaña monta al abrirse (también cuando Rust abre Ajustes en «atajos», p. ej. si el
  // atajo del launcher falló al arrancar): enfoca su grabador. Enfocar no graba; Espacio o un
  // clic, sí.
  useEffect(() => {
    const focus = () => fields.current.get("launcher")?.focus();
    load().then(() => setTimeout(focus));
    const unlisten = listen<string>("settings://open", (e) => (load(), e.payload === "atajos" && focus()));
    return () => void unlisten.then((f) => f());
  }, []);

  const save = async (target: string, hotkey: string) => {
    const r = await invoke<Applied>("save_hotkey", { target, hotkey });
    setResult({ target, ...r });
    await load();
  };

  return (
    <>
      {entries.map((e) => (
        <Pref key={e.target} label={e.title}>
          <Recorder
            ref={(b) => void (b ? fields.current.set(e.target, b) : fields.current.delete(e.target))}
            label={e.label}
            onHotkey={(hotkey) => save(e.target, hotkey)}
          />
          {/* Con Spotlight activo, ⌘Space nunca llega al WebView: se elige con un botón. */}
          {e.target === "launcher" && (
            <button onClick={() => save("launcher", "Cmd+Space")}>
              <Glyph name="keyboard" />
              Usar ⌘Space
            </button>
          )}
        </Pref>
      ))}
      <Pref
        label=""
        note={
          result && result.status !== "spotlight" ? (
            <span className={result.status === "rejected" ? "error" : ""}>{result.message}</span>
          ) : (
            "Haz clic en un atajo y pulsa la combinación. Esc cancela."
          )
        }
      >
        {null}
      </Pref>
      {result?.status === "spotlight" && (
        <div className="guide">
          <p>
            Spotlight usa ⌘Space. Para dárselo a Zapdos, abre System Settings → Keyboard → Keyboard
            Shortcuts… → Spotlight, desmarca «Show Spotlight search» y vuelve a pulsar «Usar ⌘Space».
          </p>
          <button onClick={() => invoke("open_keyboard_settings")}>
            <Glyph name="external" />
            Abrir ajustes de Teclado
          </button>
        </div>
      )}
    </>
  );
}
