import { useState, type KeyboardEvent } from "react";
import { navigate } from "./keys";
import { Glyph } from "./Glyph";

export type DropdownOption<T> = { value: T; label: string; icon?: string };

/** Desplegable al estilo Raycast: botón en píldora y lista acrílica. Propio y no `<select>`: el
 * desplegable nativo podría quitarle el foco al panel. ↑/↓/Espacio abren, Enter elige, Esc cierra
 * (sin llegar al editor, que volvería al launcher). */
export function Dropdown<T>({ options, value, onChange, label }: { options: DropdownOption<T>[]; value: T; onChange: (v: T) => void; label: string }) {
  const [open, setOpen] = useState<number | null>(null);
  const at = Math.max(
    options.findIndex((o) => o.value === value),
    0,
  );
  const current = options[at];
  const choose = (i: number) => (onChange(options[i].value), setOpen(null));
  const keyDown = (e: KeyboardEvent) => {
    const n = options.length;
    if (open === null) {
      if (["ArrowDown", "ArrowUp", " "].includes(e.key) || (e.key === "Enter" && !e.metaKey)) (e.preventDefault(), setOpen(at));
      return;
    }
    const nav = e.key === "Enter" && e.metaKey ? null : navigate(open, n, e.key);
    if (!nav) return;
    if (nav.effect === "pick") choose(open);
    else if (nav.effect === "close") setOpen(null);
    else setOpen(nav.at);
    e.preventDefault();
  };
  return (
    <div className="dropdown">
      <button
        type="button"
        className="control"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open !== null}
        onClick={() => setOpen(open === null ? at : null)}
        onKeyDown={keyDown}
        onBlur={() => setOpen(null)}
      >
        {current?.icon && <Glyph name={current.icon} />}
        <span className="label">{current?.label}</span>
        <Glyph name="chevron" />
      </button>
      {open !== null && (
        <ul className="popup dropdown-list" role="listbox" aria-label={label}>
          {options.map((o, i) => (
            <li
              key={o.label}
              role="option"
              aria-selected={i === open}
              onMouseMove={() => i !== open && setOpen(i)}
              onMouseDown={(e) => (e.preventDefault(), choose(i))}
            >
              {o.icon && <Glyph name={o.icon} />}
              <span className="label">{o.label}</span>
              {o.value === value && <Glyph name="check" />}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
