import { test } from "node:test";
import assert from "node:assert/strict";
import { Text } from "@codemirror/state";
import { actionOptions, exportNotePdf } from "./notesState.ts";
import { noteHtml } from "./notePdf.ts";

test("Zapdos Notes HU-01 (2, 4): ⌘K exporta la Nota completa sin editarla", async () => {
  const options = actionOptions({ pinned: false, back: false, forward: false, effects: false }, "pdf");
  assert.deepEqual(options.map(o => o.id), ["pdf"]);
  const doc = Text.of(["# Revisión", "", "Último cambio"]);
  const original = doc.toString();
  const message = await exportNotePdf(doc, async (text, title) => {
    assert.equal(text, original);
    assert.equal(title, "Revisión");
    return true;
  });
  assert.deepEqual(message, { ok: true, title: "PDF guardado" });
  assert.equal(doc.toString(), original);
});

test("Zapdos Notes HU-01 (5–7): vacío, cancelación y motivo del fallo", async () => {
  const doc = Text.of(["Nota"]);
  const save = async () => false;
  const empty = await exportNotePdf(Text.of([" ", "\t"]), save);
  assert.equal(empty?.ok, false);
  assert.equal(noteHtml("[a]: https://example.org"), "");
  assert.deepEqual(await exportNotePdf(doc, async () => null), empty);
  assert.equal(await exportNotePdf(doc, save), null);
  const error = await exportNotePdf(doc, () => Promise.reject("Sin espacio"));
  assert.deepEqual(error, { ok: false, title: "No se pudo exportar el PDF", detail: "Sin espacio" });
});

test("Zapdos Notes HU-01 (2, 3): tablas, enlaces largos, caracteres, código y notas al pie", () => {
  const header = Array.from({ length: 8 }, (_, i) => "EncabezadoLargo" + i);
  const url = "https://example.org/" + "x".repeat(200);
  const html = noteHtml([
    "# ✅ 😀 → 中文 日本語", "A &amp; B &copy; [web](" + url + ")[^1]", "[^1]: Fuente",
    "- [x] **Listo**\n- [ ] Pendiente", "```\nii    1\nMM    2\n```",
    [header.join("|"), Array(8).fill("---").join("|"), url + "|2|3|4|5|6|7|Final"].join("\n"),
  ].join("\n\n"));
  assert.match(html, /✅ 😀 → 中文 日本語/);
  assert.match(html, /A &#x26; B ©/);
  assert.match(html, /Notas al pie/);
  assert.match(html, /Fuente/);
  assert.match(html, /<pre><code>ii    1\nMM    2/);
  assert.match(html, /checked disabled> <strong>Listo/);
  assert.equal(html.match(/<th>/g)?.length, 8);
  assert.ok(html.includes(url));
  assert.match(html, /<td>Final<\/td>/);
});

test("Zapdos Notes HU-01 (3, 8): HTML básico, imágenes incluidas y alternativas externas", () => {
  const src = "data:image/png;base64,iVBORw0KGgo=";
  const html = noteHtml([
    "<b>Texto</b> ![gráfico](" + src + ") ![foto](https://example.org/foto.png) ![](https://example.org/otra.png)",
    '<img src="https://example.org/archivo" alt="Otro" onerror="alert(1)">',
    '<script>alert(1)</script><style>body{display:none}</style>',
    '<a href="javascript:alert(1)">Enlace</a>',
  ].join("\n\n"));
  assert.ok(html.includes('<img src="' + src + '"'));
  assert.match(html, /<b>Texto<\/b>/);
  assert.match(html, /foto https:\/\/example.org\/otra.png/);
  assert.match(html, /Otro/);
  assert.doesNotMatch(html, /alert|script|style|onerror|foto.png|archivo/);
});

test("Zapdos Notes HU-01 (2, 3): una tabla muy ancha conserva cada columna junto a su encabezado", () => {
  const row = (prefix: string) => Array.from({ length: 45 }, (_, i) => prefix + i).join("|");
  const html = noteHtml([row("Título"), Array(45).fill("---").join("|"), row("Valor")].join("\n"));
  assert.equal(html.match(/<th>/g)?.length, 45);
  assert.equal(html.match(/<td>/g)?.length, 45);
  assert.ok(html.split("</table>").some(part => part.includes("Título44") && part.includes("Valor44") && !part.includes("Valor0")));
});
