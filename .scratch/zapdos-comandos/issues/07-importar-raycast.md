# 07: Importar comandos de Raycast

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** la fila «Importar comandos» del launcher abre el panel nativo de abrir archivo y lee un JSON de AI Commands de Raycast (un array de objetos). Cada objeto se convierte en un comando:
- `title` → nombre;
- `prompt` → prompt, con los marcadores de Raycast intactos;
- `model` → modelo del registro si es un Claude conocido; si no, el modelo predeterminado con aviso;
- `outputBehavior` → acción primaria: los valores que copian pasan a Copiar y el resto a Pegar.

`icon`, `creativity`, `highlightEdits`, `promptTemplateMentionFormat` y tags se ignoran. Los campos extra de Zapdos (esfuerzo, atajo) se respetan si vienen.

Si un nombre ya existe, se pregunta Reemplazar, Conservar ambos (sufijo « (2)») u Omitir, con «Aplicar a todos». La importación es atómica: un JSON inválido, o un objeto sin `title` o sin `prompt`, no importa nada y da un error claro. Al final se muestra un resumen: importados, reemplazados, omitidos y pasados al predeterminado. Los marcadores no admitidos se avisan.

**Blocked by:** 02

**Status:** ready-for-agent

- [x] Una función pura de `config` convierte `improve-writing.json` (el ejemplo del usuario, `google-gemini-3.8-flash`) en un comando con el modelo predeterminado, la acción Pegar y el aviso del modelo.
- [x] Tests del plan de conflictos: reemplazar, conservar ambos y omitir, cada uno con y sin «Aplicar a todos». La aplicación es atómica.
- [x] JSON inválido y objeto sin `title`: error claro y el toml no cambia.
- [x] e2e mediante gancho, con la ruta del archivo en lugar del panel: importar el ejemplo, ver el comando en el launcher y ejecutarlo.
- [x] Se fija la tabla de ids de modelo de Raycast para Claude a partir de un export real. Si aún no lo hay, queda anotado en Comments y los ids desconocidos pasan al predeterminado.

## Comments

- 2026-11-07 (implementer): `cargo build`, `clippy -D warnings`, `fmt --check`, `cargo test` (123 ok en core, 10 de `config::raycast`), `pnpm build`, `pnpm test` (16 ok), bundle debug y firma «Zapdos Dev»: en verde tras fusionar la punta 96f5667 (tickets 03 y 04). E2E: `e2e-fase2.sh` 36 ✅ / 0 ❌ (sigue ⏭️ manual escribir en el launcher), con 6 casos nuevos: importar el ejemplo (`importados=1 predeterminado=1 avisos=1`), ejecutarlo desde el launcher (pega por AX), omitir sin cambios en el toml, conservar ambos («Improve Writing (2)», id `improve-writing-2`), reemplazar, y JSON roto o sin `title` rechazados con el toml idéntico. `e2e-icono.sh` 72 ✅ / 0 ❌, tras un ajuste: el caso «Fila «Ajustes» abre Ajustes» bajaba una sola fila y ahora caía en «Importar comandos»; ahora pulsa ↓ hasta la última fila, así que aguanta más filas fijas. Cómo queda: `config::raycast` tiene `parse` (JSON → comandos, valida todo antes de escribir y nombra el objeto que falla), `plan` (conflictos por nombre; `ask` solo se llama ante un nombre repetido y «Aplicar a todos» deja de preguntar) y `apply` (toml_edit, todo por un único `ConfigHandle::edit`, que valida antes de escribir). La fila «Importar comandos» (`zapdos:importar`) abre `NSOpenPanel` limitado a `.json`; cada conflicto es un `NSAlert` con Reemplazar / Conservar ambos / Omitir y la casilla «Aplicar a todos» (el botón de supresión de AppKit), y el resumen otro `NSAlert`. Gancho de depuración: `--importar=<ruta>` con `--conflicto=<reemplazar|ambos|omitir>` (omitir por defecto), sin panel ni alertas; el log solo lleva las cuentas. Fixture: `crates/zapdos-core/fixtures/improve-writing.json`. Tabla de ids: `anthropic-claude-{opus,sonnet,haiku}-5-5` → los tres del registro, sacada de los tipos de `@raycast/api` 2.11.1 (`AI.Model`), no de un export de un comando de Claude; el export del usuario usa el mismo espacio de ids (`google-gemini-3.8-flash` = `AI.Model["Google_Gemini_3.8_Flash"]`). Solo coincidencias exactas: los alias antiguos (`anthropic-claude-sonnet-5`…) y los ajenos pasan al predeterminado con aviso. También se acepta un id del registro tal cual, para el JSON que exporte el ticket 08. Desviaciones: (1) `outputBehavior`: el manual de Raycast solo documenta `open-in-raycast` y `replace-selection`, ambos → Pegar; cualquier valor que contenga `copy` → Copiar, aunque no hay ninguno verificado. Por eso la acción Copiar no viaja por `outputBehavior` de Raycast; el ticket 08 debe decidir cómo exportarla. (2) Campos extra de Zapdos que se leen: `effort` y `hotkey` (nombres para el ticket 08). Un `effort` que el modelo no admite rechaza la importación entera, igual que un prompt con `{{…}}` de la v1, y el error nombra el comando. (3) Sin `model` admitido, el comando se escribe sin `model` y sigue al modelo predeterminado. Reemplazar conserva el id y la línea del id con su comentario; el resto de claves se sustituyen. (4) Los avisos de marcadores no admitidos usan `config::unsupported_markers` del ticket 03. (5) Antes de cada diálogo se llama a `activateIgnoringOtherApps`, para que el modal no quede detrás de la app al frente. Smoke conducido con el bundle (no está en los e2e): fila «Importar comandos» por `--launcher-key`, panel real (⌘⇧G y la ruta del fixture), alerta encima de todo con «Aplicar a todos» y los tres botones, «Conservar ambos» → «Improve Writing (2)» en el toml, y resumen con el aviso del modelo. Al cerrar, la app al frente vuelve a ser TextEdit. La prueba a mano con el teclado real queda en el ticket 09. (6) Ajusté el caso «Fila «Ajustes» abre Ajustes» de `e2e-icono.sh` (ticket 04): ahora baja hasta la última fila.

