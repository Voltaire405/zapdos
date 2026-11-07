import { StrictMode, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
// Sin HTML crudo: el resultado del LLM no puede inyectar marcado en un WebView con IPC.
import Markdown from "react-markdown";
import "./style.css";

type Phase = "streaming" | "done" | "error";

/// Menú de acciones (⌘K): `id` es el argumento del comando `menu` de Rust.
const ACTIONS = [
  { id: "paste", label: "Paste" },
  { id: "copy_response", label: "Copy Response" },
  { id: "retry", label: "Retry" },
  { id: "copy_input", label: "Copiar la entrada" },
];

/// Vista de resultado: solo recibe eventos de stream y estado desde Rust.
function ResultView() {
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [phase, setPhase] = useState<Phase>("streaming");
  // Índice seleccionado del menú de acciones; `null` = cerrado.
  const [menu, setMenu] = useState<number | null>(null);
  const phaseRef = useRef(phase);
  phaseRef.current = phase;
  const menuRef = useRef(menu);
  menuRef.current = menu;

  useEffect(() => {
    const unlisten = [
      listen<string>("invocation://start", (e) => {
        setTitle(e.payload);
        setText("");
        setError("");
        setPhase("streaming");
        setMenu(null);
      }),
      listen<string>("invocation://delta", (e) => setText((t) => t + e.payload)),
      listen("invocation://done", () => setPhase("done")),
      listen<string>("invocation://error", (e) => {
        setError(e.payload);
        setPhase("error");
      }),
    ];
    const onKey = (e: KeyboardEvent) => {
      const open = menuRef.current;
      if (open !== null) {
        e.preventDefault();
        const n = ACTIONS.length;
        if (e.key === "ArrowDown") setMenu((open + 1) % n);
        else if (e.key === "ArrowUp") setMenu((open + n - 1) % n);
        else if (e.key === "Escape" || (e.key === "k" && e.metaKey)) setMenu(null);
        else if (e.key === "Enter") {
          setMenu(null);
          invoke("menu", { action: ACTIONS[open].id });
        }
        return;
      }
      if (e.key === "k" && e.metaKey && phaseRef.current === "done") {
        e.preventDefault();
        setMenu(0);
        return;
      }
      // Enter solo actúa con el resultado completo: nunca se pega a medias.
      if (e.key === "Enter" && phaseRef.current === "done") {
        e.preventDefault();
        invoke("primary");
      } else if (e.key === "Escape") {
        e.preventDefault();
        invoke("cancel");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      unlisten.forEach((p) => p.then((f) => f()));
    };
  }, []);

  return (
    <main>
      <header>{title}</header>
      <section className="result">
        {error ? <p className="error">{error}</p> : <Markdown>{text}</Markdown>}
      </section>
      {menu !== null && (
        <ul className="menu" role="listbox">
          {ACTIONS.map((a, i) => (
            <li
              key={a.id}
              role="option"
              aria-selected={i === menu}
              onMouseEnter={() => setMenu(i)}
              onClick={() => {
                setMenu(null);
                invoke("menu", { action: a.id });
              }}
            >
              {a.label}
            </li>
          ))}
        </ul>
      )}
      <footer>
        {phase === "streaming" && "Generando…  Esc cancela"}
        {phase === "done" && "↵ Acción primaria   ⌘K Acciones   Esc descarta"}
        {phase === "error" && "Esc cierra"}
      </footer>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ResultView />
  </StrictMode>,
);
