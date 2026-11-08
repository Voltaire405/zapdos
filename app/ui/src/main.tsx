import { StrictMode, useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
// Sin HTML crudo: el resultado del LLM no puede inyectar marcado en un WebView con IPC.
import Markdown from "react-markdown";
import { Editor } from "./Editor";
import { Launcher } from "./Launcher";
import { Settings } from "./Settings";
import "./style.css";

type Phase = "streaming" | "done" | "error";

/// Menú de acciones (⌘K): `id` es el argumento del comando `menu` de Rust.
const ACTIONS = [
  { id: "paste", label: "Pegar" },
  { id: "copy_response", label: "Copiar respuesta" },
  { id: "retry", label: "Reintentar" },
  { id: "copy_input", label: "Copiar entrada" },
];

/// Vista de resultado: solo recibe eventos de stream y estado desde Rust. Sigue montada
/// tras el launcher para no perder eventos; `active` dice si las teclas son suyas y
/// `review` (⌘Enter en el launcher) quita la acción primaria.
function ResultView({ active, review }: { active: boolean; review: boolean }) {
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  // El error es el de sin key (`llm::NO_KEY` en Rust): Enter abre Ajustes en «IA».
  const [noKey, setNoKey] = useState(false);
  const [phase, setPhase] = useState<Phase>("streaming");
  // Índice seleccionado del menú de acciones; `null` = cerrado.
  const [menu, setMenu] = useState<number | null>(null);
  const phaseRef = useRef(phase);
  phaseRef.current = phase;
  const noKeyRef = useRef(noKey);
  noKeyRef.current = noKey;
  const menuRef = useRef(menu);
  menuRef.current = menu;
  const props = useRef({ active, review });
  props.current = { active, review };

  useEffect(() => {
    const unlisten = [
      listen<string>("invocation://start", (e) => {
        setTitle(e.payload);
        setText("");
        setError("");
        setNoKey(false);
        setPhase("streaming");
        setMenu(null);
      }),
      listen<string>("invocation://delta", (e) => setText((t) => t + e.payload)),
      listen("invocation://done", () => setPhase("done")),
      listen<{ message: string; no_key: boolean }>("invocation://error", (e) => {
        setError(e.payload.message);
        setNoKey(e.payload.no_key);
        setPhase("error");
      }),
    ];
    const onKey = (e: KeyboardEvent) => {
      if (!props.current.active) return;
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
      if (e.key === "Enter" && phaseRef.current === "error" && noKeyRef.current) {
        e.preventDefault();
        invoke("open_settings", { section: "ia" });
      } else if (e.key === "Enter" && phaseRef.current === "done" && !props.current.review) {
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
        {phase === "done" &&
          `${review ? "" : "↵ Acción primaria   "}⌘K Acciones   Esc descarta`}
        {phase === "error" && (noKey ? "↵ Abrir Ajustes   Esc cierra" : "Esc cierra")}
      </footer>
    </main>
  );
}

/// Una ventana, tres vistas: el launcher, el editor de comandos y la vista de resultado.
function Root() {
  const [view, setView] = useState<"launcher" | "editor" | "result">("result");
  // El comando del editor (`null`: nuevo; `from`: copia de ese) y cuántas veces se abrió,
  // para montarlo de cero.
  const [editing, setEditing] = useState<{ id: string | null; from?: string; n: number }>({ id: null, n: 0 });
  const [review, setReview] = useState(false);
  const launched = useRef(false);
  const onOpen = useCallback(() => setView("launcher"), []);
  useEffect(() => {
    // El atajo de un comando abre directamente la vista de resultado, con acción primaria.
    const unlisten = listen("invocation://start", () => {
      if (!launched.current) setReview(false);
      launched.current = false;
      setView("result");
    });
    return () => void unlisten.then((f) => f());
  }, []);
  // El campo del launcher, ya oculto, no debe quedarse con las teclas de la vista de resultado.
  useEffect(() => {
    if (view === "result") (document.activeElement as HTMLElement | null)?.blur();
  }, [view]);
  // El launcher deja de elegir; guardar o volver lo reabren con la configuración nueva.
  const onEdit = useCallback((id: string | null, from?: string) => {
    invoke("leave_launcher");
    setEditing((e) => ({ id, from, n: e.n + 1 }));
    setView("editor");
  }, []);
  const onBack = useCallback(() => {
    setView("launcher");
    invoke("open_launcher");
  }, []);
  const onLaunch = useCallback((r: boolean) => {
    launched.current = true;
    setReview(r);
    setView("result");
  }, []);
  return (
    <>
      <div hidden={view !== "launcher"}>
        <Launcher onOpen={onOpen} onLaunch={onLaunch} onEdit={onEdit} />
      </div>
      {view === "editor" && <Editor key={editing.n} id={editing.id} from={editing.from} onBack={onBack} />}
      <div hidden={view !== "result"}>
        <ResultView active={view === "result"} review={view === "result" && review} />
      </div>
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {location.hash.startsWith("#settings") ? <Settings /> : <Root />}
  </StrictMode>,
);
