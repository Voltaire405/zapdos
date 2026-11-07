// Grabador de atajos sin React: lo prueba `recorder.test.ts`.

type Pressed = { code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean };

/** El accelerator de `tauri-plugin-global-shortcut` («Ctrl+Alt+K») de una tecla pulsada, o
 * `null` si solo hay modificadores. Usa `code`: con ⌥, macOS cambia `key` («˚»). */
export function accelerator(e: Pressed): string | null {
  if (/^(Meta|Alt|Control|Shift|OS)(Left|Right)?$|^(CapsLock|Fn|FnLock)$/.test(e.code)) return null;
  const key = e.code.replace(/^(Key|Digit)(?=.$)/, "");
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Cmd"];
  return [...mods.filter(Boolean), key].join("+");
}
