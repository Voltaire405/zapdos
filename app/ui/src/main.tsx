import { StrictMode, Suspense, lazy, useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Chat } from "./Chat";
import { ClipboardHistory } from "./ClipboardHistory";
import { Editor } from "./Editor";
import { Launcher } from "./Launcher";
import "./style.css";

// CodeMirror solo en la ventana de notas: el launcher arranca sin él (e2e-latencia).
const Settings = lazy(() => import("./Settings").then((m) => ({ default: m.Settings })));
const Notes = lazy(() => import("./Notes").then((m) => ({ default: m.Notes })));

// La vista `result` es el chat: ahí se ve también el resultado de un comando.
function Root() {
  const [view, setView] = useState<"launcher" | "editor" | "result" | "clipboard">("result");
  // `target`: donde pega el historial; `clipboard`: se abrió con su atajo. `n`: cada apertura lo
  // monta de cero, también cuando su atajo lo reabre sobre la misma vista.
  const [opened, setOpened] = useState<{ target: string | null; clipboard: boolean; n: number }>({ target: null, clipboard: false, n: 0 });
  // `id: null`: nuevo; `from`: copia de ese. `n` lo monta de cero en cada apertura.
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
    // Lanzado por su atajo y no desde el launcher, el comando tiene acción primaria.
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
  // Sus atajos locales le ganan en Rust a un global igual mientras la ventana tiene el foco.
  useEffect(() => void invoke("local_view", { view: view === "result" ? "chat" : view }), [view]);
  // `data-bg` elige la marca de agua en el CSS.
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
      <Suspense>
        <Settings />
      </Suspense>
    ) : location.hash.startsWith("#notes") ? (
      <Suspense>
        <Notes />
      </Suspense>
    ) : (
      <Root />
    )}
  </StrictMode>,
);
