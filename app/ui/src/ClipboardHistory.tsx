import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Dropdown } from "./Dropdown";
import { Glyph } from "./Glyph";
import { Popup } from "./Popup";
import { Toast, useToast } from "./Toast";
import { CLIPBOARD_ROW } from "./keys";
import { FILTERS, KIND, actions, info, menuItems, section, selectedIndex, shortcut, visible, type ActionId, type Entry, type Filter } from "./clipboardState";

/** El historial del portapapeles, dentro del launcher: lista a la izquierda, la entrada a la
 * derecha. Enter pega en `target` (el destino del launcher), ⌘K abre sus acciones y Esc vuelve
 * al launcher (`onBack`) o, si lo abrió su atajo (`standalone`), oculta la ventana. */
export function ClipboardHistory({ target, standalone, onBack }: { target: string | null; standalone: boolean; onBack: () => void }) {
  const [entries, setEntries] = useState<Entry[]>([]);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  // Por id: fijar o una copia nueva mueven la entrada y el resaltado va con ella.
  const [selected, setSelected] = useState<{ id: string | null; index: number }>({ id: null, index: 0 });
  const [menu, setMenu] = useState<{ at: number; query: string } | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [error, setError] = useState("");
  const [image, setImage] = useState<string>();
  const { toast, show } = useToast();
  const search = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const follow = useRef(false);

  const reload = useCallback(
    () =>
      invoke<Entry[]>("clipboard_list")
        .then(setEntries)
        .catch((e) => setError(String(e))),
    [],
  );
  useEffect(() => {
    reload();
    const unlisten = listen("clipboard://changed", reload);
    return () => void unlisten.then((f) => f());
  }, [reload]);

  const shown = visible(entries, query, filter);
  const at = selectedIndex(shown, selected.id, selected.index);
  const select = (i: number) => setSelected({ id: shown[i]?.id ?? null, index: i });
  const reset = () => setSelected({ id: null, index: 0 });
  const entry = shown[at];
  const all = actions(entry, target);
  const items = menu ? menuItems(all, menu.query) : [];
  const now = new Date();

  // La imagen de la entrada resaltada, en un `blob:` que se suelta al cambiar.
  useEffect(() => {
    if (entry?.kind !== "image") return setImage(undefined);
    let url: string | undefined;
    invoke<ArrayBuffer>("clipboard_image", { id: entry.id })
      .then((bytes) => setImage((url = URL.createObjectURL(new Blob([bytes], { type: "image/png" })))))
      .catch(() => setImage(undefined));
    return () => void (url && URL.revokeObjectURL(url));
  }, [entry?.id, entry?.kind]);

  useEffect(() => {
    if (!follow.current) return;
    follow.current = false;
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  }, [at]);

  const run = (id: ActionId) => {
    if (!entry) return;
    setMenu(null);
    // El resultado de cada acción que deja la ventana abierta, en la píldora del pie.
    const done = (p: Promise<unknown>, ok: string, fail: string) =>
      p.then(reload).then(
        () => show(true, ok, entry.title),
        (e) => show(false, fail, e),
      );
    if (id === "paste" || id === "copy" || id === "plain") {
      // Rust oculta la ventana, devuelve el foco al destino y pega (o solo copia).
      invoke("launch", { id: CLIPBOARD_ROW, arguments: { entry: entry.id, action: id } });
    } else if (id === "quicklook" || id === "finder") {
      invoke("clipboard_open", { id: entry.id, quickLook: id === "quicklook" }).catch((e) =>
        show(false, id === "quicklook" ? "No se pudo abrir Vista rápida" : "No se pudo mostrar en Finder", e),
      );
    } else if (id === "pin") {
      const pinned = !entry.pinned;
      done(invoke("clipboard_pin", { id: entry.id, pinned }), pinned ? "Entrada fijada" : "Entrada desfijada", "No se pudo fijar la entrada");
    } else if (id === "delete") {
      // La siguiente ocupa su sitio.
      setSelected({ id: null, index: at });
      done(invoke("clipboard_delete", { id: entry.id }), "Entrada eliminada", "No se pudo eliminar la entrada");
    }
    else if (id === "deleteAll") setConfirm(true);
  };
  const back = () => (standalone ? invoke("close_launcher") : onBack());

  const keyDown = (e: KeyboardEvent) => {
    // El desplegable de tipos ya atendió su tecla.
    if (e.defaultPrevented) return;
    const k = { key: e.key, meta: e.metaKey, ctrl: e.ctrlKey, shift: e.shiftKey };
    const handled = () => e.preventDefault();
    if (confirm) {
      if (e.key === "Enter") {
        setConfirm(false);
        invoke("clipboard_delete_all").then(
          () => (reload(), show(true, "Historial vaciado", "Las fijadas se conservan")),
          (err) => show(false, "No se pudo vaciar el historial", err),
        );
      } else if (e.key === "Escape") setConfirm(false);
      return handled();
    }
    if (e.metaKey && e.key === "k") return handled(), setMenu(menu ? null : { at: 0, query: "" });
    if (menu) {
      const n = Math.max(items.length, 1);
      if (e.key === "ArrowDown") setMenu({ ...menu, at: (menu.at + 1) % n });
      else if (e.key === "ArrowUp") setMenu({ ...menu, at: (menu.at + n - 1) % n });
      else if (e.key === "Enter" && items[menu.at]) run(items[menu.at].id);
      else if (e.key === "Escape") setMenu(null);
      else return; // lo escribe la búsqueda del menú
      return handled();
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      follow.current = true;
      select(Math.max(0, Math.min(at + (e.key === "ArrowDown" ? 1 : -1), shown.length - 1)));
      return handled();
    }
    if (e.key === "Escape") return handled(), query ? (setQuery(""), reset()) : back();
    const id = shortcut(k, all);
    if (id) return handled(), run(id);
  };
  const keyDownRef = useRef(keyDown);
  keyDownRef.current = keyDown;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => keyDownRef.current(e);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  useEffect(() => void (!menu && search.current?.focus()), [menu]);
  // Solo en depuración (e2e): `zapdos --launcher-key=<tecla>` llega aquí como del teclado.
  useEffect(() => {
    if (!import.meta.env.DEV && import.meta.env.TAURI_ENV_DEBUG !== "true") return;
    const unlisten = listen<string>("debug://launcher-key", ({ payload }) => {
      const mods = payload.split("+");
      const key = mods.pop() || "+";
      const has = (m: string) => mods.includes(m);
      window.dispatchEvent(new KeyboardEvent("keydown", { key, metaKey: has("Meta"), shiftKey: has("Shift"), ctrlKey: has("Control") }));
    });
    return () => void unlisten.then((f) => f());
  }, []);

  const press = (key: string, meta = false) => window.dispatchEvent(new KeyboardEvent("keydown", { key, metaKey: meta }));
  const enter = all[0];
  return (
    // Un clic en un hueco no quita el foco a la búsqueda.
    <main className="clipboard" onMouseDown={(e) => !(e.target as HTMLElement).closest("input, button") && e.preventDefault()}>
      <div className="query">
        <button type="button" className="icon-button" aria-label="Volver" title="Volver Esc" onClick={back}>
          ‹
        </button>
        <input
          ref={search}
          className="search"
          autoFocus
          spellCheck={false}
          placeholder="Escribe para filtrar entradas…"
          value={query}
          onChange={(e) => (setQuery(e.target.value), reset())}
        />
        <Dropdown
          label="Tipo de entrada"
          options={FILTERS}
          value={filter}
          onChange={(f) => (setFilter(f), reset(), search.current?.focus())}
        />
      </div>
      <div className="clipboard-body">
        <ul className="rows" ref={list} role="listbox" aria-label="Historial del portapapeles">
          {shown.map((e, i) => {
            const head = section(e, now);
            return (
              <li key={e.id} className="clipboard-item" role="presentation">
                {(i === 0 || section(shown[i - 1], now) !== head) && <div className="clipboard-section">{head}</div>}
                <div
                  role="option"
                  aria-selected={i === at}
                  className={i === at ? "row selected" : "row"}
                  onMouseMove={() => i !== at && select(i)}
                  onMouseDown={(ev) => (ev.preventDefault(), select(i))}
                  onDoubleClick={() => run("paste")}
                >
                  <Glyph name={KIND[e.kind].icon} />
                  <span className="title">{e.title}</span>
                  {e.pinned && <Glyph name="pin" />}
                </div>
              </li>
            );
          })}
          {!shown.length && <li className="clipboard-empty">{error || (entries.length ? "Sin resultados" : "Aún no hay copias")}</li>}
        </ul>
        <section className="clipboard-detail">
          {entry && (
            <>
              <div className="clipboard-preview">
                {entry.kind === "image" ? image && <img src={image} alt={entry.title} /> : <pre>{entry.text}</pre>}
              </div>
              <h2>Información</h2>
              <dl>
                {info(entry, now).map(([label, value]) => (
                  <div key={label}>
                    <dt>{label}</dt>
                    <dd>{value}</dd>
                  </div>
                ))}
              </dl>
            </>
          )}
        </section>
      </div>
      {menu && (
        <Popup
          label="Acciones"
          title={entry?.title}
          placeholder="Buscar acciones…"
          items={items}
          at={menu.at}
          query={menu.query}
          onHover={(i) => setMenu({ ...menu, at: i })}
          onPick={(a) => run(a.id)}
          onQuery={(q) => setMenu({ at: 0, query: q })}
        />
      )}
      {confirm && (
        <div className="launcher-confirm" role="alertdialog">
          <p>¿Eliminar todas las entradas? Las fijadas se conservan. No se puede deshacer.</p>
          <button type="button" onMouseDown={(e) => (e.preventDefault(), press("Enter"))}>
            Eliminar
          </button>{" "}
          <button type="button" onMouseDown={(e) => (e.preventDefault(), press("Escape"))}>
            Cancelar
          </button>
        </div>
      )}
      <footer className="actions">
        <Toast toast={toast} />
        {entry && !menu && !confirm && (
          <div className="pill">
            <button type="button" className="primary" onMouseDown={(e) => (e.preventDefault(), run(enter.id))}>
              {enter.label}
              <kbd>↵</kbd>
            </button>
            <button type="button" onMouseDown={(e) => (e.preventDefault(), press("k", true))}>
              Acciones
              <kbd>⌘</kbd>
              <kbd>K</kbd>
            </button>
          </div>
        )}
      </footer>
    </main>
  );
}
