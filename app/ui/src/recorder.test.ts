// Grabador de atajos: `pnpm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { accelerator } from "./recorder.ts";

const ev = (code: string, m: { ctrl?: boolean; alt?: boolean; shift?: boolean; meta?: boolean } = {}) => ({
  code,
  ctrlKey: !!m.ctrl,
  altKey: !!m.alt,
  shiftKey: !!m.shift,
  metaKey: !!m.meta,
});

test("usa el código físico con los modificadores en orden ⌃⌥⇧⌘", () => {
  // Con ⌥ pulsado macOS cambia `key` («˚»), pero `code` sigue siendo KeyK.
  assert.equal(accelerator(ev("KeyK", { meta: true, alt: true, ctrl: true, shift: true })), "Ctrl+Alt+Shift+Cmd+K");
  assert.equal(accelerator(ev("Digit1", { meta: true })), "Cmd+1");
  assert.equal(accelerator(ev("Space", { alt: true })), "Alt+Space");
  assert.equal(accelerator(ev("F13")), "F13");
  assert.equal(accelerator(ev("ArrowUp", { ctrl: true })), "Ctrl+ArrowUp");
});

test("solo modificadores todavía no es un atajo", () => {
  for (const code of ["MetaLeft", "AltRight", "ControlLeft", "ShiftLeft", "CapsLock", "Fn"]) {
    assert.equal(accelerator(ev(code, { meta: true })), null, code);
  }
});
