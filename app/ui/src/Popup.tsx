import { Fragment, type KeyboardEventHandler, type ReactNode, type Ref } from "react";
import { Glyph } from "./Glyph";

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
};

type Props<T extends PopupItem> = {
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

/** El menú emergente del design system: acrílico, opciones con icono y atajo, búsqueda abajo.
 * Las teclas (↑/↓, Enter, Esc) las lleva la vista, que sabe qué hace cada opción. */
export function Popup<T extends PopupItem>(p: Props<T>) {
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
