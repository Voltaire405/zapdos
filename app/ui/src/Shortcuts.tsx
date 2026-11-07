/** Sección «Atajos» de Ajustes. Hueco para el grabador de atajos (ticket 14), que sustituye
 *  este componente; `open(app, Some("atajos"))` en Rust abre Ajustes en esta sección. */
export function Shortcuts() {
  return <p className="meta">Los atajos se editan en commands.toml.</p>;
}
