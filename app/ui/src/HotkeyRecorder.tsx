import { useState, type KeyboardEvent, type Ref } from "react";
import { invoke } from "@tauri-apps/api/core";
import { accelerator } from "./recorder";

/** Graba al hacer clic, no al enfocar. `record` suelta los atajos globales mientras graba, para
 * que la combinación llegue aquí. */
export function Recorder({
  label,
  onHotkey,
  ref,
}: {
  label: string | null;
  onHotkey: (hotkey: string) => Promise<unknown>;
  ref?: Ref<HTMLButtonElement>;
}) {
  const [recording, setRecording] = useState(false);
  const start = () => {
    setRecording(true);
    invoke("record", { on: true });
  };
  const stop = () => {
    if (recording) invoke("record", { on: false });
    setRecording(false);
  };
  const keyDown = (e: KeyboardEvent) => {
    if (!recording) return;
    // `preventDefault`: el Esc que cancela no cierra también la ventana o el editor.
    e.preventDefault();
    const plain = !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey;
    if (e.key === "Escape" && plain) return stop();
    const hotkey = accelerator(e);
    if (!hotkey) return;
    onHotkey(hotkey).finally(stop);
  };
  return (
    <button
      ref={ref}
      type="button"
      className={"recorder" + (recording ? " recording" : "")}
      onClick={start}
      onBlur={stop}
      onKeyDown={keyDown}
    >
      {recording ? "Pulsa la combinación…" : label ?? "Sin atajo"}
    </button>
  );
}
