import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { MENU, type Menu } from "./keys";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
// Sin HTML crudo: el resultado del LLM no puede inyectar marcado en un WebView con IPC.
import Markdown from "react-markdown";
import { Glyph } from "./Glyph";
import { Popup } from "./Popup";
import { ElectricBorder } from "./ElectricBorder";
import { EMPTY, configure, effortLabel, options, pasteLabel, type ChatState, type Msg, type Option, type PopupKind } from "./chatState";

/** Copia con el mismo comando que los bloques de código de Notes: la copia del usuario entra al historial. */
function CodeBlock({ children }: { children?: ReactNode }) {
  const pre = useRef<HTMLPreElement>(null);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(false), 1500);
    return () => clearTimeout(t);
  }, [copied]);
  const copy = () => invoke("notes_copy", { text: pre.current?.textContent ?? "" }).then(() => setCopied(true), () => {});
  return (
    <div className="code-block">
      <pre ref={pre}>{children}</pre>
      <button type="button" className="icon-button code-copy" aria-label="Copiar código" title="Copiar código" onMouseDown={(e) => (e.preventDefault(), copy())}>
        <Glyph name={copied ? "check" : "copy"} />
      </button>
    </div>
  );
}
const MARKDOWN = { pre: CodeBlock };

const TITLES: Record<PopupKind, string> = {
  actions: "",
  model: "Cambiar modelo…",
  effort: "Cambiar esfuerzo de razonamiento…",
};
const PLACEHOLDERS: Record<PopupKind, string> = {
  actions: "Buscar acciones…",
  model: "Buscar modelos…",
  effort: "Buscar esfuerzos…",
};

/** Sigue montada tras el launcher para no perder eventos. `review` (⌘Enter en el launcher) quita
 * la acción primaria; `draft` precarga el campo (Tab con texto en la búsqueda). */
export function Chat({ active, review, draft }: { active: boolean; review: boolean; draft: { text: string; n: number } }) {
  const [chat, setChat] = useState<ChatState>(EMPTY);
  const [value, setValue] = useState("");
  const hasDraft = value.length > 0;
  useEffect(() => { void invoke("update_dirty", { dirty: hasDraft }); }, [hasDraft]);
  const [popup, setPopup] = useState<(Menu & { kind: PopupKind }) | null>(null);
  const [sendError, setSendError] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const lastSpark = useRef(0);
  const [electric] = useState(() => getComputedStyle(document.documentElement).getPropertyValue("--electric").trim());
  const list = useRef<HTMLDivElement>(null);
  const live = useRef({ chat, value, popup, active, review });
  live.current = { chat, value, popup, active, review };

  const open = (kind: PopupKind) => {
    const at = options(kind, live.current.chat, "", live.current.review).findIndex((o) => o.current);
    setPopup({ ...MENU, kind, at: Math.max(at, 0) });
  };
  const select = (kind: PopupKind, o: Option) => {
    if (kind === "actions" && (o.id === "model" || o.id === "effort")) return open(o.id);
    setPopup(null);
    if (kind === "actions") {
      invoke("menu", { action: o.id });
      return;
    }
    const { model, effort } = configure(kind, live.current.chat, o.id);
    invoke("chat_configure", { model, effort }).catch((err) => setSendError(String(err)));
  };
  const handlers = useRef({ open, select });
  handlers.current = { open, select };

  useEffect(() => {
    const unlisten = [
      listen<ChatState>("chat://state", (e) => (setChat(e.payload), setSendError(""))),
      listen<string>("invocation://delta", (e) => setChat((c) => ({ ...c, partial: c.partial + e.payload }))),
    ];
    return () => unlisten.forEach((p) => p.then((f) => f()));
  }, []);

  // Rust lo vacía pasado un tiempo sin actividad: se pide al mostrarse.
  useEffect(() => {
    if (!active) return;
    setPopup(null);
    setSendError("");
    invoke<ChatState>("chat_state").then(setChat);
  }, [active]);
  useEffect(() => {
    if (active && !popup) input.current?.focus();
  }, [active, popup === null]);
  useEffect(() => setValue(draft.text), [draft]);

  // Cada pregunta arranca arriba, como la primera. Al terminar la respuesta el scroll no se toca.
  const turn = useRef<HTMLDivElement>(null);
  const raising = useRef(false);
  const turnToTop = (ms = 0) => {
    const el = list.current;
    if (!el || !turn.current) return;
    const from = el.scrollTop;
    const to = from + turn.current.getBoundingClientRect().top - el.getBoundingClientRect().top - parseFloat(getComputedStyle(el).paddingTop);
    // `instant` en cada paso: el `scroll-behavior: smooth` del CSS animaría cada uno por su cuenta.
    if (!ms || matchMedia("(prefers-reduced-motion: reduce)").matches) return el.scrollTo({ top: to, behavior: "instant" });
    const start = performance.now();
    raising.current = true;
    const step = (now: number) => {
      const t = Math.min((now - start) / ms, 1);
      el.scrollTo({ top: from + (to - from) * (1 - (1 - t) ** 3), behavior: "instant" });
      if (t < 1) requestAnimationFrame(step);
      else raising.current = false;
    };
    requestAnimationFrame(step);
  };
  // La lista sigue el final de la respuesta mientras se genera; subir con la rueda suelta el
  // seguimiento y volver al final lo retoma.
  const following = useRef(true);
  const sent = chat.messages.at(-1)?.role === "user";
  useLayoutEffect(() => {
    if (!sent) return;
    following.current = true;
    turnToTop(500);
  }, [chat.messages.length]);
  useLayoutEffect(() => void (active && turnToTop()), [active]);
  useLayoutEffect(() => {
    const el = list.current;
    // Durante la subida animada del turno, seguir el final pelearía con cada paso de la animación.
    if (el && chat.streaming && following.current && !raising.current) el.scrollTo({ top: el.scrollHeight, behavior: "instant" });
  }, [chat.partial]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const { chat, value, popup, active, review } = live.current;
      const { open, select } = handlers.current;
      if (!active || e.isComposing) return;
      const k = e.key.toLowerCase();
      // Los atajos valen también con un menú abierto: cambian de menú.
      if (e.metaKey && !e.shiftKey && k === "k") {
        e.preventDefault();
        if (popup?.kind === "actions") setPopup(null);
        else open("actions");
        return;
      }
      if (e.metaKey && e.shiftKey && (k === "m" || k === "u")) {
        e.preventDefault();
        const kind = k === "m" ? "model" : "effort";
        if (options(kind, chat, "").length > 1) open(kind);
        return;
      }
      if (e.metaKey && !e.shiftKey && k === "n") {
        e.preventDefault();
        setPopup(null);
        invoke("menu", { action: "new_chat" });
        return;
      }
      if (e.metaKey && !e.shiftKey && k === "r") {
        e.preventDefault();
        // Un comando con ⌘R global abre el chat con la tecla aún pulsada: su repetición no reintenta.
        if (e.repeat || !chat.messages.length) return;
        setPopup(null);
        invoke("menu", { action: "retry" });
        return;
      }
      if (popup) return; // sus teclas son del `Popup`
      if (e.key === "Enter") {
        e.preventDefault();
        const text = value.trim();
        const answered = chat.messages.at(-1)?.role === "assistant";
        // Lo escrito se conserva: el siguiente Enter lo envía.
        if (chat.streaming) invoke("stop");
        else if (text) {
          setValue("");
          setSendError("");
          invoke("chat_send", { text }).catch((err) => setSendError(String(err)));
        } else if (chat.error?.no_key) {
          invoke("open_settings", { section: "ia" });
        } else if (answered && !review) {
          // Nunca se pega a medias: solo con la respuesta completa.
          invoke("primary");
        }
      } else if (e.key === "Escape") {
        e.preventDefault();
        invoke("cancel");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const answered = chat.messages.at(-1)?.role === "assistant";
  const hint = chat.streaming
    ? "Detener"
    : value.trim()
    ? "Enviar"
    : chat.error?.no_key
      ? "Abrir Ajustes"
      : answered && !review && !chat.streaming
        ? chat.copy
          ? "Copiar respuesta"
          : pasteLabel(chat)
        : "";
  const error = sendError || chat.error?.message;
  const effort = effortLabel(chat);
  const items = popup ? options(popup.kind, chat, popup.query, review) : [];
  const lastTurn = Math.max(chat.messages.map((m) => m.role).lastIndexOf("user"), 0);

  return (
    <main className="chat">
      <div className="chat-head">
        <button type="button" className="icon-button" aria-label="Volver" onMouseDown={(e) => (e.preventDefault(), invoke("cancel"))}>
          ‹
        </button>
        <div>
          <div className="chat-title">{chat.title}</div>
          <div className="chat-model">
            <button type="button" title="Cambiar modelo ⇧⌘M" onMouseDown={(e) => (e.preventDefault(), open("model"))}>
              {chat.model}
            </button>
            {effort && (
              <button type="button" className="effort" title="Cambiar esfuerzo de razonamiento ⇧⌘U" onMouseDown={(e) => (e.preventDefault(), open("effort"))}>
                {effort}
              </button>
            )}
          </div>
        </div>
      </div>
      <div
        className="chat-list"
        ref={list}
        onWheel={(e) => {
          if (e.deltaY < 0 && e.currentTarget.scrollTop > 0) following.current = false;
        }}
        onScroll={(e) => {
          const el = e.currentTarget;
          if (el.scrollHeight - el.scrollTop - el.clientHeight < 4) following.current = true;
        }}
      >
        {chat.messages.length === 0 && !error ? (
          <div className="chat-empty">
            <h1>Pregunta lo que quieras</h1>
            <p>La forma más rápida de preguntar a la IA, desde el launcher.</p>
          </div>
        ) : (
          <>
            {chat.messages.slice(0, lastTurn).map(message)}
            <div className="chat-turn" ref={turn}>
              {chat.messages.slice(lastTurn).map((m, i) => message(m, lastTurn + i))}
              {chat.stopped && <p className="chat-stopped">Respuesta cancelada.</p>}
              {chat.streaming && (
                <div className="chat-answer streaming">{chat.partial ? <Markdown components={MARKDOWN}>{chat.partial}</Markdown> : <p className="thinking">Pensando…</p>}</div>
              )}
              {error && <p className="error">{error}</p>}
            </div>
          </>
        )}
      </div>
      {popup && (
        <Popup
          label={TITLES[popup.kind] || "Acciones"}
          title={TITLES[popup.kind]}
          placeholder={PLACEHOLDERS[popup.kind]}
          items={items.map((o) => (o.current ? { ...o, hint: "Actual" } : o))}
          menu={popup}
          onMenu={(m) => setPopup(m && { ...popup, ...m })}
          onPick={(o) => select(popup.kind, o)}
        />
      )}
      <div className="chat-bar">
        <button
          type="button"
          className="round"
          aria-label="Nuevo chat"
          title="Nuevo chat ⌘N"
          disabled={!chat.messages.length}
          onMouseDown={(e) => (e.preventDefault(), invoke("menu", { action: "new_chat" }))}
        >
          +
        </button>
        <ElectricBorder className="chat-field" color={electric} borderRadius={20} active={active && chat.streaming}>
          <label className="chat-input">
            <input
              ref={input}
              spellCheck={false}
              placeholder={chat.streaming ? "Generando…" : "Pregunta lo que quieras…"}
              value={value}
              onChange={(e) => {
                setValue(e.target.value);
                const now = performance.now();
                if ((e.nativeEvent as InputEvent).inputType?.startsWith("insert") && now - lastSpark.current > 40) {
                  lastSpark.current = now;
                  spark(e.target);
                }
              }}
            />
            {/* Clic = Enter, por el mismo camino del teclado. */}
            {hint === "Detener" ? (
              <button
                type="button"
                className="round chat-send"
                aria-label="Detener"
                title="Detener ↵"
                onMouseDown={(e) => (e.preventDefault(), window.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" })))}
              >
                <Glyph name="stop" />
              </button>
            ) : hint === "Enviar" ? (
              <button
                type="button"
                className="round chat-send"
                aria-label="Enviar"
                title="Enviar ↵"
                onMouseDown={(e) => (e.preventDefault(), window.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" })))}
              >
                <Glyph name="arrow-up" />
              </button>
            ) : hint && (
              <button type="button" className="chat-hint" onMouseDown={(e) => (e.preventDefault(), window.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" })))}>
                {hint}
                <kbd>↵</kbd>
              </button>
            )}
          </label>
        </ElectricBorder>
        <button
          type="button"
          className="round"
          aria-label="Acciones"
          title="Acciones ⌘K"
          onMouseDown={(e) => (e.preventDefault(), popup?.kind === "actions" ? setPopup(null) : open("actions"))}
        >
          ⌘
        </button>
      </div>
    </main>
  );
}

function message(m: Msg, i: number) {
  return m.role === "user" ? (
    <div key={i} className="chat-user">
      <span>{m.label ?? m.text}</span>
    </div>
  ) : (
    <div key={i} className="chat-answer">
      <Markdown components={MARKDOWN}>{m.text}</Markdown>
    </div>
  );
}

const measure = document.createElement("canvas").getContext("2d");

/** Reusa `.cm-spark` de Notes, que ya respeta «reducir movimiento». */
function spark(input: HTMLInputElement) {
  const box = input.parentElement;
  if (!box || !measure) return;
  measure.font = getComputedStyle(input).font;
  const caret = measure.measureText(input.value.slice(0, input.selectionStart ?? input.value.length)).width;
  const angle = -Math.PI / 2 + (Math.random() - 0.5);
  const dist = 10 + Math.random() * 8;
  const el = document.createElement("span");
  el.className = "cm-spark";
  el.style.left = `${input.offsetLeft + Math.min(caret - input.scrollLeft, input.clientWidth)}px`;
  el.style.top = `${input.offsetTop + input.offsetHeight / 2}px`;
  el.style.setProperty("--dx", `${Math.cos(angle) * dist}px`);
  el.style.setProperty("--dy", `${Math.sin(angle) * dist}px`);
  el.addEventListener("animationend", () => el.remove());
  box.appendChild(el);
}
