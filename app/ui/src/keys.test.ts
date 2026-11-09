// Teclado del launcher: `pnpm test` (node --test, sin dependencias).
import { test } from "node:test";
import assert from "node:assert/strict";
import { COMMAND_ACTIONS, menuItems, MENU, hints, initial, menuKey, menuPick, menuSearch, navigate, onKey, opened, pickAction, typed, type MenuItem, type Row, type RowKind } from "./keys.ts";

const row = (id: string, args: Row["arguments"] = [], sources: string[] = []): Row => ({
  id,
  title: id,
  hotkey: null,
  provider: "p",
  model: "m",
  arguments: args,
  uses: [],
  sources,
  section: null,
  draft: null,
  kind: "command",
  enter: "Ejecutar",
});
/** Una fila fija o de Borrador: sin modelo, con la clase y la etiqueta de Enter que manda Rust. */
const fixedRow = (id: string, kind: RowKind, enter: string): Row => ({ ...row(id), model: "", provider: "", kind, enter });
const rows = [
  row("fix"),
  row("ask", [
    { name: "idioma", default: null },
    { name: "tono", default: "neutro" },
  ]),
  row("sel"),
];
const key = (key: string, mods: { meta?: boolean; ctrl?: boolean; shift?: boolean } = {}) => ({
  key,
  meta: !!mods.meta,
  ctrl: !!mods.ctrl,
  shift: !!mods.shift,
});

test("flechas y Ctrl+N/P mueven la selección sin salirse de la lista", () => {
  let s = initial;
  s = onKey(s, rows, key("ArrowDown")).state;
  s = onKey(s, rows, key("n", { ctrl: true })).state;
  s = onKey(s, rows, key("ArrowDown")).state;
  assert.equal(s.selected, 2);
  s = onKey(s, rows, key("p", { ctrl: true })).state;
  s = onKey(s, rows, key("ArrowUp")).state;
  s = onKey(s, rows, key("ArrowUp")).state;
  assert.equal(s.selected, 0);
});

test("Enter ejecuta; ⌘Enter ejecuta sin acción primaria", () => {
  assert.deepEqual(onKey(initial, rows, key("Enter")).effect, {
    type: "launch",
    id: "fix",
    arguments: {},
    source: null,
    review: false,
  });
  assert.deepEqual(onKey(initial, rows, key("Enter", { meta: true })).effect, {
    type: "launch",
    id: "fix",
    arguments: {},
    source: null,
    review: true,
  });
  // Abrir no lee nada: ninguna fila se deshabilita; un marcador vacío se avisa al ejecutar.
  assert.equal(onKey({ ...initial, selected: 2 }, rows, key("Enter")).effect?.type, "launch");
});

test("Tab salta entre los campos del comando resaltado y Enter lo ejecuta con sus valores", () => {
  let s: ReturnType<typeof onKey>["state"] = { ...initial, selected: 1 };
  s = onKey(s, rows, key("Tab")).state;
  assert.equal(s.field, 0);
  s = typed(s, "inglés");
  assert.equal(s.query, "");
  s = onKey(s, rows, key("Tab")).state;
  assert.equal(s.field, 1);
  s = typed(s, "formal");
  // Tab tras el último vuelve a la búsqueda; ⇧Tab retrocede.
  assert.equal(onKey(s, rows, key("Tab")).state.field, null);
  assert.equal(onKey(s, rows, key("Tab", { shift: true })).state.field, 0);
  assert.deepEqual(onKey(s, rows, key("Enter")).effect, {
    type: "launch",
    id: "ask",
    arguments: { idioma: "inglés", tono: "formal" },
    source: null,
    review: false,
  });
  // Un comando sin argumentos pasa al chat con la búsqueda como borrador.
  assert.equal(onKey(initial, rows, key("Tab")).state.field, null);
  assert.deepEqual(onKey(initial, rows, key("Tab")).effect, { type: "chat", text: "" });
  assert.deepEqual(onKey({ ...initial, query: "hola" }, rows, key("Tab")).effect, { type: "chat", text: "hola" });
  assert.equal(onKey(initial, rows, key("Tab", { shift: true })).effect, null);
});

test("un argumento vacío sin default bloquea Enter y marca el campo; con default no", () => {
  const blocked = onKey({ ...initial, selected: 1 }, rows, key("Enter"));
  assert.equal(blocked.effect, null);
  assert.deepEqual(blocked.state.marked, [0]);
  assert.equal(blocked.state.field, 0, "el foco va al campo que falta");
  // Escribir en el campo lo desmarca; el vacío con default no bloquea.
  const s = typed(blocked.state, "inglés");
  assert.deepEqual(s.marked, []);
  assert.deepEqual(onKey(s, rows, key("Enter")).effect, {
    type: "launch",
    id: "ask",
    arguments: { idioma: "inglés", tono: "" },
    source: null,
    review: false,
  });
});

test("cambiar de fila vacía los campos; el atajo del comando lo resalta con el foco en su campo", () => {
  let s = typed(onKey({ ...initial, selected: 1 }, rows, key("Tab")).state, "x");
  s = onKey(s, rows, key("ArrowDown")).state;
  assert.deepEqual([s.selected, s.field, s.values], [2, null, []]);
  assert.deepEqual(opened(rows, "ask"), { ...initial, selected: 1, field: 0 });
  assert.deepEqual(opened(rows, null), initial);
});

test("Esc sale del campo, luego borra la búsqueda y, vacía, cierra", () => {
  let s = typed(initial, "co");
  s = onKey({ ...s, field: 0, values: ["x"] }, rows, key("Escape")).state;
  assert.equal(s.field, null);
  assert.equal(s.query, "co");
  const cleared = onKey(s, rows, key("Escape"));
  assert.equal(cleared.state.query, "");
  assert.equal(cleared.effect, null);
  assert.deepEqual(onKey(cleared.state, rows, key("Escape")).effect, { type: "close" });
});

test("⌘, abre Ajustes y escribir reinicia la selección", () => {
  assert.deepEqual(onKey(initial, rows, key(",", { meta: true })).effect, { type: "settings" });
  assert.equal(typed({ ...initial, selected: 2 }, "t").selected, 0);
});

test("Enter sobre la fila «Importar comandos» importa en vez de ejecutar", () => {
  const withImport = [...rows, fixedRow("f-import", "import", "Importar")];
  const s = { ...initial, selected: 3 };
  assert.deepEqual(onKey(s, withImport, key("Enter")).effect, { type: "import" });
});

test("Enter sobre la fila «Zapdos Notes» abre Notes en vez de ejecutar", () => {
  const s = { ...initial, selected: 3 };
  assert.deepEqual(onKey(s, [...rows, fixedRow("f-notes", "notes", "Abrir Notes")], key("Enter")).effect, { type: "notes" });
  assert.equal(hints(s, [...rows, fixedRow("f-notes", "notes", "Abrir Notes")])[0].label, "Abrir Notes");
  assert.deepEqual(onKey(s, [...rows, fixedRow("f-clip", "clipboard", "Abrir historial")], key("Enter")).effect, { type: "clipboard" });
  assert.equal(hints(s, [...rows, fixedRow("f-clip", "clipboard", "Abrir historial")])[0].label, "Abrir historial");
});

test("Enter sobre la fila «Ajustes» abre Ajustes en vez de ejecutar", () => {
  const withSettings = [...rows, fixedRow("f-settings", "settings", "Abrir Ajustes")];
  const s = { ...initial, selected: 3 };
  assert.deepEqual(onKey(s, withSettings, key("Enter")).effect, { type: "settings" });
});

const create = fixedRow("f-create", "create", "Crear comando");

test("Enter sobre «Crear comando» abre el editor vacío", () => {
  assert.deepEqual(onKey({ ...initial, selected: 3 }, [...rows, create], key("Enter")).effect, {
    type: "edit",
    id: null,
  });
});

test("⌘K sobre un comando abre su menú y ⌘K lo cierra; sus teclas son del Popup", () => {
  const open = onKey({ ...initial, selected: 2 }, rows, key("k", { meta: true })).state;
  assert.deepEqual(open.menu, MENU);
  assert.equal(COMMAND_ACTIONS[0].label, "Ejecutar");
  // Con el menú abierto el launcher no atiende flechas, Enter, Esc ni letras (las lleva `Popup`).
  for (const k of ["ArrowDown", "Enter", "Escape", "a"]) assert.equal(onKey(open, rows, key(k)).handled, false, k);
  const closed = onKey(open, rows, key("k", { meta: true }));
  assert.equal(closed.state.menu, null);
  assert.equal(closed.state.selected, 2, "la fila sigue resaltada");
});

/** Elegir en el menú ⌘K de la fila `selected` la acción `id`, como lo hace el `Popup` al llamar a `onPick`. */
const pick = (selected: number, id: MenuItem["id"]) => {
  const s = { ...onKey({ ...initial, selected }, rows, key("k", { meta: true })).state };
  return pickAction(s, rows, id);
};

test("la búsqueda del menú ⌘K filtra las acciones; sin coincidencias no hay nada que elegir", () => {
  const search = (q: string) => menuItems(menuSearch(MENU, q).query, rows[2]);
  assert.deepEqual(search("dupl").map((a) => a.id), ["duplicate"]);
  assert.deepEqual(search("zzz"), []);
  assert.equal(menuKey(menuSearch(MENU, "zzz"), 0, "Enter")?.pick, null);
});

test("⌘K → Ejecutar sin acción y Ajustes, con sus atajos de siempre", () => {
  assert.deepEqual(pick(2, "review").effect, { type: "launch", id: "sel", arguments: {}, source: null, review: true });
  assert.deepEqual(pick(2, "settings").effect, { type: "settings" });
  // Un argumento obligatorio vacío se marca también desde el menú, que se cierra.
  const r = pick(1, "run");
  assert.equal(r.effect, null);
  assert.deepEqual(r.state.marked, [0]);
  assert.equal(r.state.menu, null);
});

test("⌘K → Editar y ⌘E abren el editor del comando resaltado; ⌘E solo sobre un comando", () => {
  const edit = { type: "edit", id: "sel" };
  assert.deepEqual(pick(2, "edit").effect, edit);
  assert.deepEqual(onKey({ ...initial, selected: 2 }, rows, key("e", { meta: true })).effect, edit);
  // Con el menú abierto también, y lo cierra.
  const inMenu = onKey({ ...initial, selected: 2, menu: MENU }, rows, key("e", { meta: true }));
  assert.deepEqual(inMenu.effect, edit);
  assert.equal(inMenu.state.menu, null);
  // Las filas fijas no se editan, ni con el foco en un argumento.
  assert.equal(onKey({ ...initial, selected: 3 }, [...rows, create], key("e", { meta: true })).effect, null);
  assert.equal(onKey({ ...initial, selected: 1, field: 0 }, rows, key("e", { meta: true })).effect, null);
  assert.deepEqual(COMMAND_ACTIONS.find((a) => a.id === "edit")?.keys, ["⌘", "E"]);
});

test("⌘K → Duplicar abre el editor con una copia del comando resaltado", () => {
  const r = pick(2, "duplicate");
  assert.deepEqual(r.effect, { type: "duplicate", id: "sel" });
  assert.equal(r.state.menu, null);
});

test("⌘K → Eliminar es un item con confirmación: se elimina al confirmar, no antes", () => {
  const item = menuItems("", rows[2]).find((a) => a.id === "delete")!;
  assert.equal(item.confirm?.yes, "Eliminar");
  assert.match(item.confirm!.text, /«sel»/);
  const at = menuItems("", rows[2]).indexOf(item);
  // Enter sobre él pregunta (menuKey), sin elegir; confirmar lo elige y entonces sale el efecto.
  const asked = menuKey({ ...MENU, at }, 7, "Enter", true)!;
  assert.deepEqual([asked.menu?.confirming, asked.pick], [true, null]);
  assert.deepEqual(menuKey(asked.menu!, 7, "Enter", true)!.pick, at);
  assert.equal(menuKey(asked.menu!, 7, "Escape", true)!.menu, null, "Esc cancela");
  assert.deepEqual(pick(2, "delete").effect, { type: "delete", id: "sel" });
});

test("⌘K no abre menú sobre una fila fija ni desde un campo de argumento", () => {
  assert.equal(onKey({ ...initial, selected: 3 }, [...rows, create], key("k", { meta: true })).state.menu, null);
  const arg = { ...initial, selected: 1, field: 0 };
  assert.equal(onKey(arg, rows, key("k", { meta: true })).state.menu, null);
});

test("⌘K → Exportar exporta ese comando y la fila «Exportar comandos», todos", () => {
  assert.deepEqual(pick(2, "export").effect, { type: "export", id: "sel" });
  const withExport = [...rows, fixedRow("f-export", "export", "Exportar")];
  assert.deepEqual(onKey({ ...initial, selected: 3 }, withExport, key("Enter")).effect, { type: "export", id: null });
});

test("el pie solo muestra las acciones que la fila resaltada admite", () => {
  const labels = (s: Parameters<typeof hints>[0], rs: Row[]) => hints(s, rs).map((h) => h.label);
  const settings = fixedRow("f-settings", "settings", "Abrir Ajustes");
  assert.deepEqual(labels(initial, [settings]), ["Abrir Ajustes"]);
  assert.deepEqual(labels(initial, rows), ["Ejecutar", "Acciones"]);
  // En un campo de argumento ⌘K no abre el menú.
  assert.deepEqual(labels({ ...initial, selected: 1, field: 0 }, rows), ["Ejecutar"]);
  assert.deepEqual(labels({ ...initial, menu: MENU }, rows), []);
  // Cada botón dispara una tecla que `onKey` atiende.
  for (const h of hints(initial, [settings])) assert.ok(onKey(initial, [settings], key(h.key, { meta: h.meta })).handled);
});

test("Tab recorre búsqueda → radios de fuente → argumentos; ←/→ y espacio cambian la fuente", () => {
  const withSource = [row("pick", [{ name: "tono", default: "neutro" }], ["selection", "clipboard"])];
  let s = initial;
  s = onKey(s, withSource, key("Tab")).state;
  assert.deepEqual([s.radio, s.field], [true, null]);
  // ←/→ y espacio rotan entre las fuentes; la primera es la predeterminada.
  assert.equal(s.source, 0);
  s = onKey(s, withSource, key("ArrowRight")).state;
  assert.equal(s.source, 1);
  s = onKey(s, withSource, key(" ")).state;
  assert.equal(s.source, 0);
  s = onKey(s, withSource, key("ArrowLeft")).state;
  assert.equal(s.source, 1);
  s = onKey(s, withSource, key("Tab")).state;
  assert.deepEqual([s.radio, s.field, s.source], [false, 0, 1]);
  s = onKey(s, withSource, key("Tab")).state;
  assert.deepEqual([s.radio, s.field], [false, null]);
  // ⇧Tab desde la búsqueda va al último argumento; Esc sale de los radios.
  assert.equal(onKey(s, withSource, key("Tab", { shift: true })).state.field, 0);
  const radio = onKey(initial, withSource, key("Tab")).state;
  assert.equal(onKey(radio, withSource, key("Escape")).state.radio, false);
  // Enter ejecuta con la fuente elegida.
  assert.deepEqual(onKey({ ...radio, source: 1 }, withSource, key("Enter")).effect, {
    type: "launch",
    id: "pick",
    arguments: { tono: "" },
    source: "clipboard",
    review: false,
  });
});

test("sin elegir se lanza con la primera fuente; ←/→ fuera de los radios no hacen nada", () => {
  const only = [row("pick", [], ["clipboard", "selection"])];
  assert.equal(onKey(initial, only, key("Enter")).effect?.type, "launch");
  assert.deepEqual(onKey(initial, only, key("Enter")).effect, {
    type: "launch",
    id: "pick",
    arguments: {},
    source: "clipboard",
    review: false,
  });
  assert.equal(onKey(initial, only, key("ArrowRight")).handled, false);
  // Un comando sin fuentes ni argumentos no tiene a dónde saltar: Tab abre el chat.
  assert.equal(onKey(initial, rows, key("Tab")).state.radio, false);
  assert.equal(onKey(initial, rows, key("Tab")).effect?.type, "chat");
  // Con campos, Tab sigue saltando y no abre el chat.
  assert.equal(onKey(initial, only, key("Tab")).effect, null);
  // Cambiar de fila reinicia la fuente.
  const two = [...only, row("other", [], ["selection", "clipboard"])];
  const moved = onKey({ ...initial, source: 1 }, two, key("ArrowDown")).state;
  assert.equal(moved.source, 0);
});

test("un Borrador: Enter lo abre en el editor y el pie dice «Abrir borrador»", () => {
  const draft = { ...fixedRow("borrador:fix", "draft", "Abrir borrador"), draft: { type: "command", id: "fix" } };
  const s = { ...initial, selected: 3 };
  const rs = [...rows, draft];
  assert.deepEqual(onKey(s, rs, key("Enter")).effect, { type: "draft", key: { type: "command", id: "fix" } });
  assert.deepEqual(hints(s, rs).map((h) => h.label)[0], "Abrir borrador");
});

test("⌘K sobre un Borrador ofrece Abrir y Descartar borrador; Descartar sale como efecto", () => {
  const draft = { ...fixedRow("borrador:fix", "draft", "Abrir borrador"), draft: { type: "command" as const, id: "fix" } };
  const rs = [...rows, draft];
  const s = { ...initial, selected: 3 };
  assert.deepEqual(hints(s, rs).map((h) => h.label), ["Abrir borrador", "Acciones"]);
  const open = onKey(s, rs, key("k", { meta: true })).state;
  assert.deepEqual(open.menu, MENU);
  assert.deepEqual(menuItems("", draft).map((a) => a.label), ["Abrir borrador", "Descartar borrador", "Ajustes"]);
  assert.deepEqual(menuItems("descart", draft).map((a) => a.id), ["discard"]);
  assert.deepEqual(pickAction(open, rs, "draft").effect, { type: "draft", key: draft.draft });
  const r = pickAction(open, rs, "discard");
  assert.deepEqual(r.effect, { type: "discard", key: draft.draft });
  assert.equal(r.state.menu, null, "el menú se cierra");
});

test("⌘K → Abrir o Descartar borrador sobre una fila que ya no es un Borrador no hace nada", () => {
  // El menú se abrió sobre un Borrador y las filas cambiaron antes de elegir.
  const open = { ...initial, selected: 2, menu: MENU };
  for (const action of ["draft", "discard"] as const) {
    const r = pickAction(open, rows, action);
    assert.equal(r.effect, null);
    assert.equal(r.state.menu, null, "el menú se cierra");
  }
  assert.equal(pickAction({ ...open, selected: 99 }, rows, "draft").effect, null, "ni fila");
});

test("navigate: ⌘Enter no es de la lista", () => {
  assert.equal(navigate(1, 3, "Enter", true), null);
  assert.deepEqual(navigate(1, 3, "Enter"), { at: 1, effect: "pick" });
});

test("navigate: ↑/↓ se detienen en los extremos, no dan la vuelta", () => {
  assert.deepEqual(navigate(0, 3, "ArrowUp"), { at: 0, effect: null });
  assert.deepEqual(navigate(2, 3, "ArrowDown"), { at: 2, effect: null });
  assert.deepEqual(navigate(0, 3, "ArrowDown"), { at: 1, effect: null });
  assert.deepEqual(navigate(2, 3, "ArrowUp"), { at: 1, effect: null });
});

test("navigate: Enter elige y Esc cierra, como efecto", () => {
  assert.deepEqual(navigate(1, 3, "Enter"), { at: 1, effect: "pick" });
  assert.deepEqual(navigate(1, 3, "Escape"), { at: 1, effect: "close" });
});

test("navigate: con la lista vacía las flechas y Enter no hacen nada, Esc cierra", () => {
  assert.deepEqual(navigate(0, 0, "ArrowDown"), { at: 0, effect: null });
  assert.deepEqual(navigate(0, 0, "ArrowUp"), { at: 0, effect: null });
  assert.deepEqual(navigate(0, 0, "Enter"), { at: 0, effect: null });
  assert.deepEqual(navigate(0, 0, "Escape"), { at: 0, effect: "close" });
});

test("navigate: otra tecla es del campo de búsqueda", () => {
  assert.equal(navigate(0, 3, "a"), null);
});

const at = (n: number, query = "") => ({ ...MENU, at: n, query });

test("menú: escribir en el filtro reinicia el resaltado", () => {
  assert.deepEqual(menuSearch(at(3), "dup"), at(0, "dup"));
});

test("menú: ↑/↓ mueven el resaltado sin salirse y las demás teclas son del filtro", () => {
  assert.deepEqual(menuKey(at(0), 3, "ArrowUp"), { menu: at(0), pick: null });
  assert.deepEqual(menuKey(at(1), 3, "ArrowDown"), { menu: at(2), pick: null });
  assert.deepEqual(menuKey(at(2), 3, "ArrowDown"), { menu: at(2), pick: null });
  assert.equal(menuKey(at(1), 3, "a"), null);
});

test("menú: Enter elige el resaltado y Esc cierra", () => {
  assert.deepEqual(menuKey(at(1, "x"), 3, "Enter"), { menu: at(1, "x"), pick: 1 });
  assert.deepEqual(menuKey(at(1), 3, "Escape"), { menu: null, pick: null });
});

test("menú: con la lista vacía Enter no elige ni cierra", () => {
  assert.deepEqual(menuKey(at(0, "zzz"), 0, "Enter"), { menu: at(0, "zzz"), pick: null });
});

test("menú: una opción con confirmación pregunta; Enter confirma y Esc cancela", () => {
  const asked = menuKey(at(2), 3, "Enter", true)!;
  assert.deepEqual(asked, { menu: { ...at(2), confirming: true }, pick: null });
  const m = asked.menu!;
  assert.deepEqual(menuKey(m, 3, "Enter", true), { menu: at(2), pick: 2 });
  assert.deepEqual(menuKey(m, 3, "Escape", true), { menu: null, pick: null }, "Esc cancela siempre");
  // Preguntando, ninguna otra tecla llega al filtro ni mueve el resaltado.
  assert.deepEqual(menuKey(m, 3, "ArrowUp", true), { menu: m, pick: null });
  assert.deepEqual(menuKey(m, 3, "a", true), { menu: m, pick: null });
});

test("menú: el clic elige igual que Enter, preguntando si hace falta", () => {
  assert.deepEqual(menuPick(at(0), 2, false), { menu: at(2), pick: 2 });
  assert.deepEqual(menuPick(at(0), 2, true), { menu: { ...at(2), confirming: true }, pick: null });
});

test("Enter se decide por la clase de la fila, no por su id, y el pie usa la etiqueta de la fila", () => {
  // Mismo id que un comando cualquiera: lo único que distingue a la fila es su clase.
  const as = (kind: RowKind, enter: string) => [fixedRow("fix", kind, enter)];
  assert.deepEqual(onKey(initial, as("clipboard", "Abrir historial"), key("Enter")).effect, { type: "clipboard" });
  assert.deepEqual(onKey(initial, as("notes", "Abrir Notes"), key("Enter")).effect, { type: "notes" });
  assert.equal(hints(initial, as("create", "Etiqueta de Rust"))[0].label, "Etiqueta de Rust");
  assert.equal(onKey(initial, [row("fix")], key("Enter")).effect?.type, "launch");
});
