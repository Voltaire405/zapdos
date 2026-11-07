import { StrictMode, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
// Sin HTML crudo: el resultado del LLM no puede inyectar marcado en un WebView con IPC.
import Markdown from "react-markdown";
import "./style.css";

type Phase = "streaming" | "done" | "error";

/// Vista de resultado: solo recibe eventos de stream y estado desde Rust.
function ResultView() {
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [phase, setPhase] = useState<Phase>("streaming");
  const phaseRef = useRef(phase);
  phaseRef.current = phase;

  useEffect(() => {
    const unlisten = [
      listen<string>("invocation://start", (e) => {
        setTitle(e.payload);
        setText("");
        setError("");
        setPhase("streaming");
      }),
      listen<string>("invocation://delta", (e) => setText((t) => t + e.payload)),
      listen("invocation://done", () => setPhase("done")),
      listen<string>("invocation://error", (e) => {
        setError(e.payload);
        setPhase("error");
      }),
    ];
    const onKey = (e: KeyboardEvent) => {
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
      <footer>
        {phase === "streaming" && "Generando…  Esc cancela"}
        {phase === "done" && "↵ Acción primaria   Esc descarta"}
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
