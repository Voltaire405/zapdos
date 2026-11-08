import { StrictMode, Suspense, lazy, useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Chat } from "./Chat";
import { Editor } from "./Editor";
import { Launcher } from "./Launcher";
import { Settings } from "./Settings";
import "./style.css";

// CodeMirror solo en la ventana de notas: el launcher arranca sin él (e2e-latencia).
const Notes = lazy(() => import("./Notes").then((m) => ({ default: m.Notes })));

/// Una ventana, tres vistas: el launcher, el editor de comandos y el chat (donde también se ve
/// el resultado de un comando). Tab avanza del launcher al chat; Esc retrocede.
function Root() {
  const [view, setView] = useState<"launcher" | "editor" | "result">("result");
  // El comando del editor (`null`: nuevo; `from`: copia de ese) y cuántas veces se abrió,
  // para montarlo de cero.
  const [editing, setEditing] = useState<{ id: string | null; from?: string; n: number }>({ id: null, n: 0 });
  const [review, setReview] = useState(false);
  // Lo escrito en la búsqueda al pulsar Tab; `n` distingue dos Tab con el mismo texto.
  const [draft, setDraft] = useState({ text: "", n: 0 });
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
  const onChat = useCallback((text: string) => {
    launched.current = true;
    setReview(false);
    setDraft((d) => ({ text, n: d.n + 1 }));
    setView("result");
  }, []);
  // La marca de agua: el icono completo en el launcher, el badge de comandos en el resto.
  useEffect(() => {
    document.getElementById("root")!.dataset.bg = view === "launcher" ? "" : "comandos";
  }, [view]);
  return (
    <>
      <div hidden={view !== "launcher"}>
        <Launcher active={view === "launcher"} onOpen={onOpen} onLaunch={onLaunch} onChat={onChat} onEdit={onEdit} />
      </div>
      {view === "editor" && <Editor key={editing.n} id={editing.id} from={editing.from} onBack={onBack} />}
      <div hidden={view !== "result"}>
        <Chat active={view === "result"} review={view === "result" && review} draft={draft} />
      </div>
    </>
  );
}

// Ajustes y Notas llevan su propio badge; la ventana principal lo fija en `Root`.
const root = document.getElementById("root")!;
if (location.hash.startsWith("#settings")) root.dataset.bg = "ajustes";
else if (location.hash.startsWith("#notes")) root.dataset.bg = "notas";
else root.dataset.win = "main";

createRoot(root).render(
  <StrictMode>
    {location.hash.startsWith("#settings") ? (
      <Settings />
    ) : location.hash.startsWith("#notes") ? (
      <Suspense>
        <Notes />
      </Suspense>
    ) : (
      <Root />
    )}
  </StrictMode>,
);
