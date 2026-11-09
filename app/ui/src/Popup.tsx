import { Fragment, useEffect, useRef, type KeyboardEventHandler, type ReactNode, type Ref } from "react";
import { Glyph } from "./Glyph";
import { menuKey, menuPick, menuSearch, type Menu, type Step } from "./keys";

/** Una opción de un menú emergente. */
export type PopupItem = {
  id: string;
  label: string;
  icon?: string;
  /** Texto atenuado a la derecha (proveedor, «Actual»). */
  hint?: string;
  /** Glifos de las teclas del atajo. */
  keys?: string[];
  /** Los grupos se separan con una línea; `section` además los titula (Fijadas, Notas). */
  group?: number;
  section?: string;
  /** Segunda línea atenuada. */
  sub?: string;
  danger?: boolean;
  /** Elegirla pregunta antes: el texto de la pregunta y el de su botón («Eliminar»). */
  confirm?: { text: string; yes: string };
};

type ViewProps<T extends PopupItem> = {
  label: string;
  title?: ReactNode;
  className?: string;
  items: T[];
  at: number;
  query: string;
  placeholder: string;
  empty?: string;
  onHover: (i: number) => void;
  onPick: (item: T) => void;
  onQuery: (query: string) => void;
  /** Botones de la fila resaltada (fijar, borrar). */
  extra?: (item: T) => ReactNode;
  /** Para la vista que lleva el teclado en el propio campo (el launcher). */
  inputRef?: Ref<HTMLInputElement>;
  onKeyDown?: KeyboardEventHandler<HTMLInputElement>;
};

/** Lo dibujado del menú emergente, sin teclas: acrílico, opciones con icono y atajo, búsqueda
 * abajo. Para quien lleva el teclado por su cuenta (el launcher, con su propio reducer); el resto
 * de vistas usan `Popup`. */
export function PopupView<T extends PopupItem>(p: ViewProps<T>) {
  return (
    <div className={"popup" + (p.className ? " " + p.className : "")} role="dialog" aria-label={p.label}>
      {p.title && <div className="popup-title">{p.title}</div>}
      <ul role="listbox">
        {p.items.map((o, i) => {
          const prev = p.items[i - 1];
          const head = !!o.section && o.section !== prev?.section;
          const line = i > 0 && (head || o.group !== prev.group);
          return (
            <Fragment key={`${i}:${o.id}`}>
              {line && <li role="separator" />}
              {head && <li className="section">{o.section}</li>}
              <li
                role="option"
                aria-selected={i === p.at}
                className={(o.sub ? "two-line" : "") + (o.danger ? " danger" : "")}
                onMouseMove={() => i !== p.at && p.onHover(i)}
                onMouseDown={(e) => (e.preventDefault(), p.onPick(o))}
              >
                {o.icon && <Glyph name={o.icon} />}
                <span className="label">
                  {o.label}
                  {o.sub && <small>{o.sub}</small>}
                </span>
                {o.hint && <span className="hint">{o.hint}</span>}
                {p.extra?.(o)}
                {o.keys?.map((key) => (
                  <kbd key={key}>{key}</kbd>
                ))}
              </li>
            </Fragment>
          );
        })}
        {!p.items.length && <li className="empty">{p.empty ?? "Sin resultados"}</li>}
      </ul>
      <input
        ref={p.inputRef}
        autoFocus
        spellCheck={false}
        placeholder={p.placeholder}
        value={p.query}
        onChange={(e) => p.onQuery(e.target.value)}
        onKeyDown={p.onKeyDown}
      />
    </div>
  );
}

type Props<T extends PopupItem> = Omit<ViewProps<T>, "at" | "query" | "onHover" | "onQuery" | "inputRef" | "onKeyDown"> & {
  /** El estado del menú, de la vista; `null` en `onMenu` = cerrarlo. */
  menu: Menu;
  onMenu: (menu: Menu | null) => void;
};

/** El menú emergente: lleva solo sus teclas (↑/↓, Enter, Esc), el filtro y la confirmación con
 * el reducer `menuKey`. La vista le pasa las opciones y `onPick` (que, si no cambia de menú, lo
 * cierra). Escucha en la ventana, en captura: ninguna otra vista ve esas teclas mientras está abierto. */
export function Popup<T extends PopupItem>(p: Props<T>) {
  const live = useRef(p);
  live.current = p;
  const apply = (step: Step) => {
    const { items, onMenu, onPick } = live.current;
    if (step.pick !== null) onPick(items[step.pick]);
    else onMenu(step.menu);
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const { menu, items } = live.current;
      if (e.isComposing) return;
      const step = menuKey(menu, items.length, e.key, !!items[menu.at]?.confirm);
      if (!step) return; // el resto lo escribe el filtro
      e.preventDefault();
      e.stopImmediatePropagation();
      apply(step);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const ask = p.menu.confirming ? p.items[p.menu.at]?.confirm : undefined;
  if (ask) {
    const press = (key: string) => (e: { preventDefault: () => void }) => (e.preventDefault(), apply(menuKey(p.menu, p.items.length, key)!));
    return (
      <div className="launcher-confirm" role="alertdialog">
        <p>{ask.text}</p>
        <button type="button" onMouseDown={press("Enter")}>
          {ask.yes}
        </button>{" "}
        <button type="button" onMouseDown={press("Escape")}>
          Cancelar
        </button>
      </div>
    );
  }
  return (
    <PopupView
      {...p}
      at={p.menu.at}
      query={p.menu.query}
      onHover={(at) => p.onMenu({ ...p.menu, at })}
      onPick={(o) => apply(menuPick(p.menu, p.items.indexOf(o), !!o.confirm))}
      onQuery={(q) => p.onMenu(menuSearch(p.menu, q))}
    />
  );
}
