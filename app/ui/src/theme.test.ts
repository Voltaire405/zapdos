// Contraste AA (4,5:1) del tema con «Aumentar contraste» de macOS (los tokens de `:root`) sobre el
// peor fondo: el tinte grafito de `--panel` sobre un fondo de escritorio blanco (el vidrio de macOS
// detrás solo puede oscurecerlo más). El vidrio por defecto (`prefers-contrast: no-preference`) no exige AA.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("./style.css", import.meta.url), "utf8");
const root = css.match(/:root\s*{([^}]*)}/)![1];
const token = (name: string) => root.match(new RegExp(`--${name}:\\s*([^;]+);`))![1].trim();

type Rgba = [number, number, number, number];
const parse = (c: string): Rgba => {
  const hex = c.match(/^#([0-9a-f]{6})$/i);
  if (hex) return [0, 2, 4].map((i) => parseInt(hex[1].slice(i, i + 2), 16)).concat(1) as Rgba;
  const [r, g, b, a = "1"] = c.match(/^rgb\(([^)]*)\)$/)![1].split(/[\s/]+/);
  return [+r, +g, +b, +a];
};
const over = ([r, g, b, a]: Rgba, [R, G, B]: Rgba): Rgba => [
  r * a + R * (1 - a),
  g * a + G * (1 - a),
  b * a + B * (1 - a),
  1,
];
const lum = ([r, g, b]: Rgba) => {
  const ch = (v: number) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b);
};
const contrast = (a: Rgba, b: Rgba) => {
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

const white: Rgba = [255, 255, 255, 1];
const panel = over(parse(token("panel")), white);
const selected = over(parse(token("selected")), panel);

for (const fg of ["fg", "muted", "accent"]) {
  test(`--${fg} sobre el panel cumple AA sobre un fondo blanco`, () => {
    const c = contrast(parse(token(fg)), panel);
    assert.ok(c >= 4.5, `${c.toFixed(2)}:1`);
  });
}

// El degradado del panel (vidrio de Siri) arranca en --panel-top: tiene que ser más oscuro que
// --panel para que las pruebas sobre --panel sigan midiendo el peor caso.
test("--panel-top es más oscuro que --panel sobre un fondo blanco", () => {
  assert.ok(lum(over(parse(token("panel-top")), white)) < lum(panel));
});

// El vidrio sin AA solo puede aclarar el panel fuera de «Aumentar contraste»; en `:root` iría a todos.
test("el vidrio por defecto vive en el bloque prefers-contrast: no-preference", () => {
  assert.match(css, /@media \(prefers-contrast: no-preference\)\s*{\s*:root\s*{[^}]*--panel:/);
  assert.equal(css.match(/--panel:/g)!.length, 2, "--panel solo en :root y en el bloque del vidrio");
});

// Lo decorativo de la cabecera del launcher (placeholder, icono, Quick AI) es más tenue a propósito:
// 3:1 (WCAG 1.4.11), no AA.
test("--faint sobre el panel cumple 3:1 sobre un fondo blanco", () => {
  const c = contrast(over(parse(token("faint")), panel), panel);
  assert.ok(c >= 3, `${c.toFixed(2)}:1`);
});

test("--fg sobre la fila seleccionada cumple AA", () => {
  const c = contrast(parse(token("fg")), selected);
  assert.ok(c >= 4.5, `${c.toFixed(2)}:1`);
});

// Botones de Ajustes: sobre la tarjeta y el panel (peor caso: escritorio blanco).
const card = over(parse(token("card")), panel);
for (const bg of ["btn", "btn-hover", "btn-primary", "btn-primary-hover", "btn-danger", "btn-danger-hover"]) {
  test(`--fg sobre --${bg} cumple AA`, () => {
    const c = contrast(parse(token("fg")), over(parse(token(bg)), card));
    assert.ok(c >= 4.5, `${c.toFixed(2)}:1`);
  });
}

// Menús emergentes: acrílico claro sobre el panel (peor caso: escritorio blanco).
const acrylic = over(parse(token("acrylic")), panel);
for (const fg of ["fg", "muted"]) {
  test(`--${fg} sobre el acrílico de los menús cumple AA`, () => {
    const c = contrast(parse(token(fg)), acrylic);
    assert.ok(c >= 4.5, `${c.toFixed(2)}:1`);
  });
}
test("--fg sobre la opción resaltada del acrílico cumple AA", () => {
  const c = contrast(parse(token("fg")), over(parse(token("acrylic-selected")), acrylic));
  assert.ok(c >= 4.5, `${c.toFixed(2)}:1`);
});

// Toast: el punto es decorativo y pide 3:1, no AA.
for (const tint of ["toast-ok", "toast-fail"]) {
  for (const fg of ["fg", "toast-detail"]) {
    test(`--${fg} sobre --${tint} de la píldora de resultado cumple AA`, () => {
      const c = contrast(parse(token(fg)), over(parse(token(tint)), acrylic));
      assert.ok(c >= 4.5, `${c.toFixed(2)}:1`);
    });
  }
}
for (const dot of ["ok", "fail"]) {
  test(`el punto --${dot} de la píldora de resultado cumple 3:1`, () => {
    const c = contrast(parse(token(dot)), acrylic);
    assert.ok(c >= 3, `${c.toFixed(2)}:1`);
  });
}

// Botones del chat: la parte más clara del relieve, ya con hover, es el peor caso.
test("--fg sobre los botones en relieve del chat cumple AA", () => {
  const c = contrast(parse(token("fg")), over(parse(token("relief-shine")), panel));
  assert.ok(c >= 4.5, `${c.toFixed(2)}:1`);
});

// Peor caso: escritorio blanco. Sin --chip debajo: con él, --muted ya baja de AA.
for (const stop of ["synth-pink", "synth-violet", "synth-cyan"]) {
  for (const fg of ["fg", "muted"]) {
    test(`--${fg} sobre --${stop} del campo del chat cumple AA`, () => {
      const face = over(parse(token("relief-face")), over(parse(token("chat-input-base")), panel));
      const c = contrast(parse(token(fg)), over(parse(token(stop)), face));
      assert.ok(c >= 4.5, `${c.toFixed(2)}:1`);
    });
  }
}

// El `.popup` genérico (más abajo en el CSS) fija `bottom`, `width` y un `max-height` en %; sin
// ganarle en especificidad, la lista de un desplegable medía 0 de alto y no se veía.
test("la lista del desplegable gana al .popup genérico en especificidad", () => {
  const rule = css.match(/\.popup\.dropdown-list\s*{([^}]*)}/);
  assert.ok(rule, "falta `.popup.dropdown-list`");
  assert.match(rule[1], /max-height:\s*none/);
  assert.match(rule[1], /width:\s*auto/);
});

test("el contraste se mide de verdad: blanco sobre blanco no pasa", () => {
  assert.ok(contrast(white, white) < 1.01);
});

// Peor caso: escritorio blanco. El texto normal de las notas ya se mide como --fg sobre el panel.
const code = over(parse(token("code-bg")), panel);
for (const fg of ["link", "syn-keyword", "syn-string", "syn-number", "syn-comment", "syn-type", "syn-function", "syn-property", "muted"]) {
  test(`--${fg} sobre un bloque de código de Notes cumple AA`, () => {
    const c = contrast(parse(token(fg)), code);
    assert.ok(c >= 4.5, `${c.toFixed(2)}:1`);
  });
}
test("--fg sobre la selección y las coincidencias de Notes cumple AA", () => {
  for (const bg of ["text-selection", "match", "match-selected"]) {
    // Sobre el panel (texto normal), que es más claro que el bloque de código.
    const c = contrast(parse(token("fg")), over(parse(token(bg)), panel));
    assert.ok(c >= 4.5, `${bg}: ${c.toFixed(2)}:1`);
  }
});

// Rayo del launcher y corriente del chat: decorativos (3:1), y su destello no puede bajar --fg de AA.
for (const stroke of ["lightning-core", "lightning-glow", "electric"]) {
  test(`--${stroke} cumple 3:1 sobre el panel`, () => {
    const c = contrast(parse(token(stroke)), panel);
    assert.ok(c >= 3, `${c.toFixed(2)}:1`);
  });
}
test("--fg sobre el destello del rayo cumple AA", () => {
  const [r, g, b] = parse(token("lightning-glow"));
  const c = contrast(parse(token("fg")), over([r, g, b, 0.16], panel));
  assert.ok(c >= 4.5, `${c.toFixed(2)}:1`);
});
