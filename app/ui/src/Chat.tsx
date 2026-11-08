import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
// Sin HTML crudo: el resultado del LLM no puede inyectar marcado en un WebView con IPC.
import Markdown from "react-markdown";
import { Glyph } from "./Glyph";
import { Popup } from "./Popup";
import { EMPTY, configure, effortLabel, options, pasteLabel, type ChatState, type Option, type PopupKind } from "./chatState";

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

/** Vista de chat: la conversación con el modelo, y también donde se ve el resultado de un
 * comando (su primer turno). Sigue montada tras el launcher para no perder eventos; `active`
 * dice si las teclas son suyas, `review` (⌘Enter en el launcher) quita la acción primaria y
 * `draft` precarga el campo (Tab con texto en la búsqueda). */
export function Chat({ active, review, draft }: { active: boolean; review: boolean; draft: { text: string; n: number } }) {
  const [chat, setChat] = useState<ChatState>(EMPTY);
  const [value, setValue] = useState("");
  // Menú emergente (⌘K, modelo o esfuerzo): su filtro y la opción resaltada.
  const [popup, setPopup] = useState<{ kind: PopupKind; query: string; at: number } | null>(null);
  const [sendError, setSendError] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const lastSpark = useRef(0);
  const list = useRef<HTMLDivElement>(null);
  const live = useRef({ chat, value, popup, active, review });
  live.current = { chat, value, popup, active, review };

  /** Abre un menú con la opción vigente resaltada (en ⌘K, la primera). */
  const open = (kind: PopupKind) => {
    const at = options(kind, live.current.chat, "", live.current.review).findIndex((o) => o.current);
    setPopup({ kind, query: "", at: Math.max(at, 0) });
  };
  /** Enter o clic sobre una opción del menú abierto. */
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

  // Al mostrarse: el chat vigente (o vacío, pasado el tiempo sin actividad).
  useEffect(() => {
    if (!active) return;
    setPopup(null);
    setSendError("");
    invoke<ChatState>("chat_state").then(setChat);
  }, [active]);
  // El foco vuelve al campo de mensaje al mostrarse y al cerrar un menú.
  useEffect(() => {
    if (active && !popup) input.current?.focus();
  }, [active, popup === null]);
  useEffect(() => setValue(draft.text), [draft]);

  // Al fondo mientras llega la respuesta.
  useEffect(() => {
    list.current?.scrollTo({ top: list.current.scrollHeight });
  }, [chat.messages.length, chat.partial, chat.error]);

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
      if (popup) {
        const items = options(popup.kind, chat, popup.query, review);
        const n = Math.max(items.length, 1);
        const arrow = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
        if (arrow) setPopup({ ...popup, at: (popup.at + arrow + n) % n });
        else if (e.key === "Enter" && items[popup.at]) select(popup.kind, items[popup.at]);
        else if (e.key === "Escape") setPopup(null);
        else return; // el resto es del campo de búsqueda del menú
        e.preventDefault();
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        const text = value.trim();
        const answered = chat.messages.at(-1)?.role === "assistant";
        if (chat.streaming) return;
        if (text) {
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
  const hint = value.trim()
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
      <div className="chat-list" ref={list}>
        {chat.messages.length === 0 && !error ? (
          <div className="chat-empty">
            <h1>Pregunta lo que quieras</h1>
            <p>La forma más rápida de preguntar a la IA, desde el launcher.</p>
          </div>
        ) : (
          chat.messages.map((m, i) =>
            m.role === "user" ? (
              <div key={i} className="chat-user">
                <span>{m.label ?? m.text}</span>
              </div>
            ) : (
              <div key={i} className="chat-answer">
                <Markdown>{m.text}</Markdown>
              </div>
            ),
          )
        )}
        {chat.streaming && (
          <div className="chat-answer streaming">{chat.partial ? <Markdown>{chat.partial}</Markdown> : <p className="thinking">Pensando…</p>}</div>
        )}
        {error && <p className="error">{error}</p>}
      </div>
      {popup && (
        <Popup
          label={TITLES[popup.kind] || "Acciones"}
          title={TITLES[popup.kind]}
          placeholder={PLACEHOLDERS[popup.kind]}
          items={items.map((o) => (o.current ? { ...o, hint: "Actual" } : o))}
          at={popup.at}
          query={popup.query}
          onHover={(at) => setPopup({ ...popup, at })}
          onPick={(o) => select(popup.kind, o)}
          onQuery={(query) => setPopup({ ...popup, query, at: 0 })}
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
          {/* Enviar es un botón dentro del campo; clic = Enter, por el mismo camino del teclado. */}
          {hint === "Enviar" ? (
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

const measure = document.createElement("canvas").getContext("2d");

/** Una chispa dorada del rayo en el cursor del campo, como al escribir en Zapdos Notes
 * (`.cm-spark`, que respeta «reducir movimiento»). */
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
