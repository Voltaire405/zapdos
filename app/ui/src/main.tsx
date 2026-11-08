import { StrictMode, Suspense, lazy, useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Chat } from "./Chat";
import { ClipboardHistory } from "./ClipboardHistory";
import { Editor } from "./Editor";
import { Launcher } from "./Launcher";
import { Settings } from "./Settings";
import "./style.css";

// CodeMirror solo en la ventana de notas: el launcher arranca sin él (e2e-latencia).
const Notes = lazy(() => import("./Notes").then((m) => ({ default: m.Notes })));

/// Una ventana, cuatro vistas: el launcher, el editor de comandos, el historial del portapapeles y
/// el chat (donde también se ve el resultado de un comando). Tab avanza del launcher al chat; Esc
/// retrocede.
function Root() {
  const [view, setView] = useState<"launcher" | "editor" | "result" | "clipboard">("result");
  // El destino del launcher (donde pega el historial) y si el historial se abrió con su atajo.
  // `n`: cada apertura monta el historial de cero (búsqueda, selección y lista al día), también
  // cuando su atajo lo reabre sobre la misma vista.
  const [opened, setOpened] = useState<{ target: string | null; clipboard: boolean; n: number }>({ target: null, clipboard: false, n: 0 });
  // El comando del editor (`null`: nuevo; `from`: copia de ese) y cuántas veces se abrió,
  // para montarlo de cero.
  const [editing, setEditing] = useState<{ id: string | null; from?: string; n: number }>({ id: null, n: 0 });
  const [review, setReview] = useState(false);
  // Lo escrito en la búsqueda al pulsar Tab; `n` distingue dos Tab con el mismo texto.
  const [draft, setDraft] = useState({ text: "", n: 0 });
  const launched = useRef(false);
  const onOpen = useCallback((target: string | null, clipboard: boolean) => {
    setOpened((o) => ({ target, clipboard, n: o.n + 1 }));
    setView(clipboard ? "clipboard" : "launcher");
  }, []);
  const onClipboard = useCallback(() => {
    setOpened((o) => ({ ...o, clipboard: false, n: o.n + 1 }));
    setView("clipboard");
  }, []);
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
  // La marca de agua: el icono completo en el launcher, el del historial en su vista y el badge de
  // comandos en el resto.
  useEffect(() => {
    document.getElementById("root")!.dataset.bg = view === "launcher" ? "" : view === "clipboard" ? "portapapeles" : "comandos";
  }, [view]);
  return (
    <>
      <div hidden={view !== "launcher"}>
        <Launcher active={view === "launcher"} onOpen={onOpen} onLaunch={onLaunch} onChat={onChat} onEdit={onEdit} onClipboard={onClipboard} />
      </div>
      {view === "clipboard" && <ClipboardHistory key={opened.n} target={opened.target} standalone={opened.clipboard} onBack={() => setView("launcher")} />}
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
