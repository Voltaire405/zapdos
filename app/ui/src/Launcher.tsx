import { Fragment, useEffect, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import comandos from "./assets/badges/comandos.png";
import ajustes from "./assets/badges/ajustes.png";
import notas from "./assets/badges/notas.png";
import portapapeles from "./assets/badges/portapapeles.png";
import { Glyph, glyphsUrl } from "./Glyph";
import { Popup } from "./Popup";
import ElectricLogo from "./ElectricLogo";
import emblem from "./assets/emblem.png";
import { Toast, useToast } from "./Toast";
import { menuItems, pickAction, SOURCE_LABEL, USES, hints, initial, onKey, opened, step, typed, type Choice, type Result, type Row, type RowKind, type State } from "./keys";

const BADGES: Partial<Record<RowKind, string>> = { settings: ajustes, notes: notas, clipboard: portapapeles };

const choose = (choice: Choice) => invoke("launch", { choice });

/** `--uses` y `--n` los lee el `::after` del nombre, en el CSS. */
const usesStyle = (uses: string[]) => {
  const icons = uses.flatMap((u) => USES[u].icons);
  return icons.length ? ({ "--uses": glyphsUrl(icons), "--n": icons.length } as CSSProperties) : undefined;
};

// Solo pedir iconos al entrar en la zona visible. La fila conserva el PNG mientras siga en la lista.
function ApplicationIcon({ id }: { id: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [src, setSrc] = useState<string | null>();
  useEffect(() => {
    let disposed = false;
    let url: string | undefined;
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting || disposed) return;
      observer.disconnect();
      invoke<ArrayBuffer>("application_icon", { id })
        .then((bytes) => {
          if (disposed) return;
          url = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
          setSrc(url);
        })
        .catch(() => {
          if (!disposed) setSrc(null);
        });
    });
    observer.observe(ref.current!);
    return () => {
      disposed = true;
      observer.disconnect();
      if (url) URL.revokeObjectURL(url);
    };
  }, [id]);

  if (src) return <img className="icon" src={src} alt="" />;
  return (
    <span className="icon" ref={ref}>
      {src === null && <Glyph name="application" />}
    </span>
  );
}

export function Launcher({
  active,
  onOpen,
  onLaunch,
  onChat,
  onEdit,
  onClipboard,
}: {
  /** Visible: el foco debe estar siempre en uno de sus campos. */
  active: boolean;
  /** `target`: el destino; `clipboard`: lo abrió el atajo del historial, que se muestra ya. */
  onOpen: (target: string | null, clipboard: boolean) => void;
  onLaunch: (review: boolean) => void;
  onChat: (text: string) => void;
  onEdit: (id: string | null, from?: string) => void;
  onClipboard: () => void;
}) {
  const [rows, setRows] = useState<Row[]>([]);
  const [state, setState] = useState<State>(initial);
  const [opens, setOpens] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const fields = useRef<(HTMLInputElement | null)[]>([]);
  const radios = useRef<(HTMLInputElement | null)[]>([]);
  const list = useRef<HTMLUListElement>(null);
  const root = useRef<HTMLElement>(null);
  const [tint] = useState(() => {
    const css = getComputedStyle(document.documentElement);
    return { core: css.getPropertyValue("--emblem-core").trim(), glow: css.getPropertyValue("--emblem-glow").trim() };
  });
  const { toast, show, clear } = useToast();
  // Solo el teclado arrastra la lista: con el ratón, la fila ya está a la vista.
  const follow = useRef(false);

  useEffect(() => {
    const unlisten = listen<{ rows: Row[]; highlight: string | null; clipboard: boolean; target: string | null; notice: { ok: boolean; title: string; detail: string | null } | null}>("launcher://open", (e) => {
      setRows(e.payload.rows);
      setState(opened(e.payload.rows, e.payload.highlight));
      onOpen(e.payload.target, e.payload.clipboard);
      setOpens((n) => n + 1);
      const n = e.payload.notice;
      n ? show(n.ok, n.title, n.detail ?? undefined) : clear();
    });
    return () => void unlisten.then((f) => f());
  }, [onOpen]);
  // Tras el render: viniendo de la vista de resultado, el campo aún estaba oculto y no
  // podía recibir el foco.
  const target = () =>
    state.menu !== null
      ? null // el menú ⌘K enfoca su propia búsqueda
      : state.radio
        ? radios.current[state.source]
        : state.field === null
          ? input.current
          : fields.current[state.field];
  const targetRef = useRef(target);
  targetRef.current = target;
  // `active`: al volver al launcher (Esc desde el editor o el chat) el foco seguía en la vista
  // que se ocultó, o en `body`, y el teclado no llegaba a nada.
  useEffect(() => {
    if (active) target()?.focus();
  }, [active, opens, state.field, state.radio, state.source, state.menu !== null]);

  // Cada apertura empieza arriba (la primera fila está resaltada): la lista conservaba el scroll
  // de la vez anterior y «Sugerencias» y la selección quedaban fuera de la vista.
  // Salvo si se abre con otra fila resaltada (el atajo de un comando con argumentos): esa a la vista.
  useEffect(() => {
    list.current?.scrollTo({ top: 0 });
    if (state.selected > 0) list.current?.querySelectorAll("li:not(.section)")[state.selected]?.scrollIntoView({ block: "nearest" });
  }, [opens]);

  // El `scroll-padding` del CSS deja la fila fuera del degradado.
  useEffect(() => {
    if (!follow.current) return;
    follow.current = false;
    // Los encabezados de sección (`li.section`) no son filas; la primera deja el encabezado a la vista.
    if (state.selected === 0) return list.current?.scrollTo({ top: 0 });
    list.current?.querySelectorAll("li:not(.section)")[state.selected]?.scrollIntoView({ block: "nearest" });
  }, [state.selected]);

  // Las filas dicen el modelo de cada comando.
  const query = useRef(state.query);
  query.current = state.query;
  useEffect(() => {
    if (!active) return;
    const unlisten = listen("models://changed", () => invoke<Row[]>("search", { query: query.current }).then(setRows));
    return () => void unlisten.then((f) => f());
  }, [active]);

  const change = (s: State) => {
    if (s.query !== state.query) invoke<Row[]>("search", { query: s.query }).then(setRows);
    setState(s);
  };

  const key = (k: string, meta = false) =>
    keyDownRef.current({ key: k, metaKey: meta, ctrlKey: false, preventDefault: () => {} } as KeyboardEvent);
  const keyDown = (e: KeyboardEvent) => {
    const r = onKey(state, rows, { key: e.key, meta: e.metaKey, ctrl: e.ctrlKey, shift: e.shiftKey });
    if (!r.handled) return;
    e.preventDefault();
    // Sin esto el mismo Enter llega al `keydown` de `window` de la vista de resultado, ya
    // activa y aún en `done` por el resultado anterior: encolaba un Primary que pegaba solo.
    e.stopPropagation?.();
    apply(r);
  };
  const apply = (r: Result) => {
    follow.current = r.state.selected !== state.selected;
    change(r.state);
    const fx = r.effect;
    // Rust cambia las filas (descartar, eliminar) y la resaltada se queda dentro de la lista.
    const reload = (rows: Row[]) => {
      setRows(rows);
      setState({ ...r.state, selected: step(r.state.selected, rows.length, 0) });
    };
    if (fx?.type === "launch") {
      onLaunch(fx.review);
      choose({ type: "run", id: fx.id, arguments: fx.arguments, source: fx.source });
    } else if (fx?.type === "chat") {
      onChat(fx.text);
      choose({ type: "chat" });
    } else if (fx?.type === "close") {
      invoke("close_launcher");
    } else if (fx?.type === "settings") {
      invoke("open_settings");
    } else if (fx?.type === "edit") {
      onEdit(fx.id);
    } else if (fx?.type === "draft") {
      // El editor retoma el Borrador por sí solo: «Editar», «Crear comando» y Duplicar lo cargan.
      const { key } = fx;
      onEdit(key.type === "command" ? key.id : null, key.type === "copy" ? key.from : undefined);
    } else if (fx?.type === "discard") {
      invoke<Row[]>("discard_draft", { key: fx.key, query: r.state.query }).then(reload);
    } else if (fx?.type === "duplicate") {
      onEdit(null, fx.id);
    } else if (fx?.type === "delete") {
      // Rust también rearma los atajos.
      const title = rows.find((row) => row.id === fx.id)?.title;
      invoke<Row[]>("delete_command", { id: fx.id, query: r.state.query }).then(
        (rows) => (reload(rows), show(true, "Comando eliminado", title)),
        (e) => show(false, "No se pudo eliminar el comando", e),
      );
    } else if (fx?.type === "import") {
      // Rust cierra el launcher y abre el panel de abrir archivo; no hay vista de resultado.
      choose({ type: "import" });
    } else if (fx?.type === "clipboard") {
      // Sin Rust: el launcher sigue eligiendo y el historial pega con `launch`.
      onClipboard();
    } else if (fx?.type === "application") {
      choose(fx);
    } else if (fx?.type === "notes") {
      // Como importar: Rust cierra el launcher y muestra la ventana de notas.
      choose({ type: "notes" });
    } else if (fx?.type === "export") {
      // Igual que importar, con el panel de guardar; `command` = el comando de ⌘K.
      choose({ type: "export", command: fx.id });
    }
  };

  // Red de seguridad: si con el launcher visible el foco cae fuera de él (clic en un hueco, la
  // ventana recupera el foco), la tecla lo devuelve al campo que toca y se atiende igual.
  useEffect(() => {
    if (!active) return;
    const refocus = () => {
      if (!root.current?.contains(document.activeElement)) targetRef.current()?.focus();
    };
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (root.current?.contains(document.activeElement)) return;
      targetRef.current()?.focus();
      // Una letra ya entra en el campo recién enfocado; las teclas de control las lleva `keyDown`.
      if (e.key.length > 1 || e.metaKey || e.ctrlKey) keyDownRef.current(e as unknown as KeyboardEvent);
    };
    window.addEventListener("focus", refocus);
    window.addEventListener("keydown", onKey, true);
    return () => (window.removeEventListener("focus", refocus), window.removeEventListener("keydown", onKey, true));
  }, [active]);

  const keyDownRef = useRef(keyDown);
  keyDownRef.current = keyDown;
  // Solo en depuración (e2e): `zapdos --launcher-key=<tecla>` entra por el mismo camino que el
  // teclado, porque las teclas de System Events no llegan al campo del panel.
  const activeRef = useRef(active);
  activeRef.current = active;
  const menuOpenRef = useRef(false);
  menuOpenRef.current = state.menu !== null;
  useEffect(() => {
    if (!import.meta.env.DEV && import.meta.env.TAURI_ENV_DEBUG !== "true") return;
    const unlisten = listen<string>("debug://launcher-key", ({ payload }) => {
      // Oculto (historial, editor), un Enter ejecutaría la fila resaltada.
      if (!activeRef.current) return;
      const meta = payload.startsWith("Meta+");
      const key = meta ? payload.slice(5) : payload;
      // Con el menú ⌘K abierto sus teclas son del `Popup`, que escucha en la ventana (⌘K es del reducer).
      if (menuOpenRef.current && !(meta && key === "k")) window.dispatchEvent(new KeyboardEvent("keydown", { key, metaKey: meta }));
      else keyDownRef.current({ key, metaKey: meta, ctrlKey: false, preventDefault: () => {} } as KeyboardEvent);
    });
    return () => void unlisten.then((f) => f());
  }, []);

  const args = rows[state.selected]?.arguments ?? [];
  const sources = rows[state.selected]?.sources ?? [];
  return (
    // Un clic en un hueco (sin campo ni botón) no quita el foco al campo.
    <main
      ref={root}
      onMouseDown={(e) => !(e.target as HTMLElement).closest("input, button, label") && e.preventDefault()}
      // Con el menú abierto el foco está en su búsqueda: ⌘K (que lo cierra) llega por aquí.
      onKeyDown={(e) => state.menu !== null && keyDown(e)}
    >
      <div className="query">
        <span className="app-icon" aria-hidden="true" />
        <input
          ref={input}
          className="search"
          autoFocus
          spellCheck={false}
          placeholder="Buscar comandos y aplicaciones…"
          value={state.query}
          onChange={(e) => change(typed({ ...state, field: null }, e.target.value))}
          onFocus={() => (state.field !== null || state.radio) && setState({ ...state, field: null, radio: false })}
          onKeyDown={keyDown}
        />
        {sources.length > 0 && (
          <div className="sources" role="radiogroup" aria-label="Fuente">
            {sources.map((id, i) => (
              <label
                key={id}
                onMouseDown={(e) => {
                  e.preventDefault();
                  setState({ ...state, source: i });
                }}
              >
                <input
                  type="radio"
                  name="source"
                  ref={(el) => void (radios.current[i] = el)}
                  checked={i === state.source}
                  onChange={() => {}}
                  onFocus={() => !state.radio && setState({ ...state, field: null, radio: true })}
                  onKeyDown={keyDown}
                />
                {SOURCE_LABEL[id] ?? id}
              </label>
            ))}
          </div>
        )}
        {args.map((a, i) => (
          <input
            key={`${rows[state.selected].id}:${a.name}`}
            ref={(el) => void (fields.current[i] = el)}
            className={state.marked.includes(i) ? "argument marked" : "argument"}
            aria-invalid={state.marked.includes(i)}
            spellCheck={false}
            placeholder={a.default ? `${a.name} (${a.default})` : a.name}
            value={state.values[i] ?? ""}
            onChange={(e) => change(typed({ ...state, field: i }, e.target.value))}
            onFocus={() => state.field !== i && setState({ ...state, field: i })}
            onKeyDown={keyDown}
          />
        ))}
        {/* Clic = Tab, que sin campos avanza al chat. */}
        {!args.length && !sources.length && (
          <button type="button" className="quick-ai" onMouseDown={(e) => (e.preventDefault(), key("Tab"))}>
            Quick AI
            <kbd>⇥</kbd>
          </button>
        )}
      </div>
      <ul className="rows" ref={list}>
        {rows.map((r, i) => (
          <Fragment key={r.id}>
            {r.section && (
              <li className="section" role="presentation">
                {r.section}
              </li>
            )}
          <li
            className={i === state.selected ? "selected" : ""}
            // Solo un movimiento real: al desplazarse la lista bajo un ratón quieto, el navegador
            // emite un `mousemove` sin desplazamiento que devolvía la selección a la fila del puntero.
            onMouseMove={(e) => (e.movementX || e.movementY) && i !== state.selected && setState({ ...state, selected: i })}
            // Clic = resaltar y Enter; sin robar el foco al campo de búsqueda.
            onMouseDown={(e) => {
              e.preventDefault();
              setState({ ...state, selected: i });
              setTimeout(() => key("Enter"));
            }}
          >
            {r.kind === "application" ? (
              <ApplicationIcon id={r.id} />
            ) : (
              <img className="icon" src={BADGES[r.kind] ?? comandos} alt="" />
            )}
            <span
              className="title"
              data-uses={r.uses.length ? r.uses.join(" ") : undefined}
              style={usesStyle(r.uses)}
            >
              {r.title}
            </span>
            {r.hotkey && <kbd>{r.hotkey}</kbd>}
            {r.kind === "application" && <span className="meta">Aplicación</span>}
            {r.kind === "draft" && <span className="meta">Borrador</span>}
            {r.model && (
              <span className="meta">
                {r.provider}/{r.model}
              </span>
            )}
          </li>
          </Fragment>
        ))}
      </ul>
      {state.menu !== null && (
        <Popup
          label="Acciones"
          title={rows[state.selected]?.title}
          placeholder="Buscar acciones…"
          items={menuItems(state.menu.query, rows[state.selected])}
          menu={state.menu}
          onMenu={(menu) => setState({ ...state, menu })}
          onPick={(a) => apply(pickAction(state, rows, a.id))}
        />
      )}
      {/* Clic = la misma tecla. */}
      <footer className="actions">
        <Toast toast={toast} />
        {hints(state, rows).length > 0 && (
          <div className="pill">
            {hints(state, rows).map((h, i) => (
              <button key={h.label} type="button" className={i === 0 ? "primary" : ""} onMouseDown={(e) => (e.preventDefault(), key(h.key, h.meta))}>
                {h.label}
                {h.keys.map((k) => (
                  <kbd key={k}>{k}</kbd>
                ))}
              </button>
            ))}
          </div>
        )}
      </footer>
      <ElectricLogo
        className="emblem"
        src={emblem}
        color={tint.core}
        glowColor={tint.glow}
        scale={0.65}
        strands={4}
        bend={0.6}
        crackle={1.5}
        arcs={1.35}
        speed={1.85}
        interactive
        intensity={0.09}
        glow={1}
        thickness={1.5}
        flicker={0.6}
        fill={0}
        cursorIntensity={0.75}
        cursorRadius={100}
      />
    </main>
  );
}
