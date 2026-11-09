import { Fragment, useEffect, useRef, type ReactNode } from "react";
import { Glyph } from "./Glyph";
import { menuKey, menuPick, menuSearch, type Menu, type Step } from "./keys";

export type PopupItem = {
  id: string;
  label: string;
  icon?: string;
  hint?: string;
  keys?: string[];
  group?: number;
  section?: string;
  sub?: string;
  danger?: boolean;
  confirm?: { text: string; yes: string };
};

type Props<T extends PopupItem> = {
  label: string;
  title?: ReactNode;
  className?: string;
  items: T[];
  placeholder: string;
  empty?: string;
  extra?: (item: T) => ReactNode;
  menu: Menu;
  /** `null`: cerrarlo. */
  onMenu: (menu: Menu | null) => void;
  onPick: (item: T) => void;
};

/** `onPick` debe cerrarlo si no cambia de menú. Escucha en la ventana, en captura: ninguna otra
 * vista ve esas teclas mientras está abierto. */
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
                aria-selected={i === p.menu.at}
                className={(o.sub ? "two-line" : "") + (o.danger ? " danger" : "")}
                onMouseMove={() => i !== p.menu.at && p.onMenu({ ...p.menu, at: i })}
                onMouseDown={(e) => (e.preventDefault(), apply(menuPick(p.menu, i, !!o.confirm)))}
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
        autoFocus
        spellCheck={false}
        placeholder={p.placeholder}
        value={p.menu.query}
        onChange={(e) => p.onMenu(menuSearch(p.menu, e.target.value))}
      />
    </div>
  );
}
