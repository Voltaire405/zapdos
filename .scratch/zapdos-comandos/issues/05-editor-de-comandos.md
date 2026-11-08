# 05: Editor de comandos — crear y editar

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** la fila «Crear comando» del launcher y ⌘K → Editar sobre un comando abren el editor de comandos en la misma ventana. El editor tiene:
- nombre y prompt;
- modelo: los del registro más «Predeterminado (Claude Haiku 5.5)»;
- esfuerzo de razonamiento: Predeterminado, Bajo, Medio o Alto, según lo que admita el modelo;
- acción primaria: Pegar o Copiar;
- atajo, con el grabador de Ajustes y aviso de conflicto.

En el prompt, escribir `{` o pulsar el botón del campo abre el menú Selected Text / Clipboard Text / Argument. Argument pide un nombre.

⌘Enter guarda y vuelve al launcher; Esc o la flecha atrás vuelven, pidiendo confirmación si hay cambios sin guardar. No se puede guardar sin nombre o sin prompt. Guardar escribe el toml preservando comentarios, con recarga y rearme de atajos inmediatos. Si el toml en disco es inválido, el editor no lo sobrescribe y muestra la línea del error.

Este ticket crea el menú ⌘K sobre comandos del launcher, con Editar.

**Blocked by:** 02

**Status:** ready-for-agent

- [x] `config` crea y actualiza comandos con `toml_edit`: los comentarios y el orden se conservan; el id se genera a partir del nombre sin colisiones.
- [x] Guardar un comando con un modelo o un esfuerzo no admitido es imposible desde la UI y se rechaza en core.
- [x] e2e mediante gancho: crear un comando, verlo en el launcher, ejecutarlo; editarlo y ver el cambio; su atajo funciona sin reiniciar.
- [x] Con un toml inválido en disco, guardar desde el editor falla con la línea del error y el archivo no cambia.
- [x] La escritura en el editor con el teclado real y el menú `{` quedan en el checklist manual (ticket 09).

## Comments

- 2026-11-07 (implementer): fusionada la punta `f2ba38a` de `spec/zapdos-comandos` (tickets 03, 04 y 07). `cargo build`, `clippy -D warnings`, `fmt --check`, `cargo test` (127 ok en core), `pnpm build`, `pnpm test` (23 ok), bundle debug y firma «Zapdos Dev»: en verde. E2E con el candado: `e2e-fase2.sh` 42 ✅ / 0 ❌ (sigue ⏭️ manual escribir en el launcher), con 6 casos nuevos: crear y verlo en el launcher, ejecutarlo, ⌘K → Editar y Esc, el atajo del launcher vuelve al editor tras ocultarse el panel, editarlo (copiar y atajo ⌃⌥G sin reiniciar) y guardar con el toml inválido (falla con su línea y el archivo no cambia); `e2e-icono.sh` 72 ✅ / 0 ❌; su caso «Fila «Ajustes» abre Ajustes» pulsa ↓ hasta la última fila, porque «Crear comando» va antes de «Ajustes». Cómo queda: core expone `Draft`, `create_command` y `update_command` (toml_edit; el id sale del título sin tildes, con `-2`, `-3`… si choca, y no cambia al renombrar); `ConfigHandle::edit` valida antes el archivo en disco, así que ninguna escritura de la app pisa un toml inválido. La app añade `editor_state`, `save_command` (valida el atajo con las reglas del grabador, escribe, `applied` y reabre el launcher), `check_hotkey`, `leave_launcher` y `open_launcher`. El menú ⌘K vive en `keys.ts` como `COMMAND_ACTIONS`: 06 y 08 añaden una entrada y su efecto. Desviaciones: (1) la fila «Crear comando» usa el id reservado `zapdos:crear`, como «Ajustes» del ticket 04. (2) Modelo, esfuerzo y acción primaria son botones y no `<select>`: el desplegable nativo podría quitarle el foco al panel. (3) La confirmación de cambios sin guardar y el nombre del argumento son UI propia, no `confirm()`/`prompt()`. (4) Esc en el menú `{` abierto con la tecla deja la llave escrita, para poder escribir llaves literales. (5) El grabador de Ajustes pasa a ser el componente `HotkeyRecorder`, compartido con el editor; la ventana main suelta el grabador al perder el foco. (6) Gancho de depuración nuevo `--editor=<new|id>:<json>`, el mismo camino que ⌘Enter, y en depuración el log lista los ids de las filas del launcher (`launcher filas=`) y el editor abierto (`editor id=`), sin títulos ni prompts. (7) Un atajo de comando pulsado con el editor abierto lo sustituye por la vista de resultado y el borrador se pierde, como con el launcher. (8) El gancho `--editor` espera 300 ms tras soltar el launcher, en lugar del tiempo de escribir, para que su Invocación termine antes de reabrirlo. (9) El checklist manual (escribir en el editor y el menú `{`) va en `TESTING.md`, que es donde lo pide el ticket 09; ese ticket ya lo tenía en sus criterios.
