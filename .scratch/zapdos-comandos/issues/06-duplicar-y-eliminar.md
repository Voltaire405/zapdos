# 06: Duplicar y eliminar desde ⌘K

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** el menú ⌘K sobre un comando del launcher suma dos acciones:
- **Duplicar:** abre el editor con una copia llamada «<nombre> (copia)», sin atajo.
- **Eliminar:** pide confirmación. Al confirmar, el comando desaparece del launcher y del toml, y su atajo deja de estar registrado.

Los comandos de ejemplo borrados no reaparecen.

**Blocked by:** 05

**Status:** ready-for-agent

- [x] `config` duplica y borra comandos preservando comentarios. Borrar el último comando deja un toml válido.
- [x] e2e mediante gancho: al duplicar, el comando aparece con el nombre correcto y sin atajo; tras eliminar, su atajo no hace nada y el comando no está en el launcher.
- [x] Reiniciar Zapdos tras borrar un comando de ejemplo no lo recrea.

- [x] Un atajo de comando pulsado con el editor abierto y cambios sin guardar no descarta el borrador (hallazgo del ticket 05): se ignora con aviso, como un atajo en vuelo.

## Comments

- 2026-11-07 (implementer): fusionada la punta `539f561` de `spec/zapdos-comandos` (ticket 08); el conflicto en `COMMAND_ACTIONS` queda en el orden de la spec: Editar, Duplicar, Exportar, Eliminar. `cargo build`, `clippy -D warnings`, `fmt --check`, `cargo test` (133 ok en core), `pnpm build`, `pnpm test` (26 ok), bundle debug y firma «Zapdos Dev»: en verde. E2E con el candado: `e2e-fase2.sh` 48 ✅ / 0 ❌ (sigue ⏭️ manual escribir en el launcher), con 5 casos nuevos: atajo con el editor sin guardar (⌃⌥U se ignora con aviso y ⌘Enter guarda después el borrador intacto), Duplicar («Mayúsculas cambiado (copia)», sin atajo, con sus `keywords`, en el launcher), Eliminar (fuera del launcher y del toml) y su atajo ⌃⌥U sin Invocación; `e2e-icono.sh` 72 ✅ / 0 ❌. Cómo queda: core expone `duplicate_command` (copia la tabla del original, con lo que el editor no edita y sus comentarios, le aplica el borrador y la añade al final con id nuevo) y `delete_command` (quita la tabla y los comentarios de encima; borrar el último deja un toml válido). Ambos por `ConfigHandle::edit` y `applied`, así que `rearm_shortcuts` suelta el atajo. Desviaciones: (1) Duplicar no escribe nada hasta ⌘Enter: abre el editor («Duplicar comando») con «<nombre> (copia)» sin atajo, y Esc no deja copia. Al guardar va por `duplicate_command` (`save_command` recibe `from`), no por `create_command`, para no perder `keywords` ni `strip_code_fence`. (2) La confirmación de Eliminar es un recuadro dentro del launcher (↵ Eliminar, Esc Cancelar, o sus botones), con el estado `confirm` en `keys.ts`. Tras borrar, el launcher sigue abierto con las filas nuevas (`delete_command` devuelve las de la búsqueda). (3) Borrador: el editor avisa con `editor_dirty` y, mientras `EDITING` y haya cambios, el atajo de un comando (y un reciente del menú) se ignora con la notificación «Guarda o descarta los cambios del editor antes de usar un atajo». Sin cambios, el atajo sigue sustituyendo al editor como antes. (4) Ganchos de depuración nuevos: `--editor-key=<tecla>` y `--editor-set=<json>` (el mismo camino que el teclado y los campos del editor), y el log de depuración marca `editor id=nuevo copia=<id>`. (5) El gancho `--editor` reabre el launcher cuando guardar falla, igual que ← en la UI. Antes dejaba `EDITING` en pie sin editor visible, y el atajo del launcher ya no abría el launcher. (6) El criterio de no resembrar se cubre con un test de core (`seed` tras borrar un ejemplo), sin reiniciar la app en el e2e: `seed` solo escribe si el archivo no existe.
