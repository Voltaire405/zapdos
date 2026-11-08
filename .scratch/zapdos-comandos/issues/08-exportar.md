# 08: Exportar comandos

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** la fila «Exportar comandos» del launcher guarda todos los comandos, y ⌘K → Exportar sobre un comando guarda solo ese. Las dos abren el panel nativo de guardar, con el nombre sugerido `zapdos-commands.json` o el nombre del comando.

El JSON tiene la forma de Raycast (`title`, `prompt`, `model`, `outputBehavior`, `creativity: "none"`) más campos de Zapdos que Raycast ignora: esfuerzo y atajo. Así, exportar e importar en Zapdos conserva el comando completo.

**Blocked by:** 05, 07

**Status:** ready-for-agent

- [x] Viaje de ida y vuelta en `config`: exportar y luego importar da comandos iguales (nombre, prompt, modelo, esfuerzo, acción, atajo).
- [x] El JSON exportado de un comando sin campos de Zapdos es importable por el importador del ticket 07 como si viniera de Raycast.
- [x] e2e mediante gancho, con la ruta del archivo en lugar del panel: exportar todos y exportar uno; los archivos existen y se pueden leer.

## Comments

- 2026-11-07 (implementer): `cargo build`, `clippy --all-targets -D warnings`, `fmt --check`, `cargo test` (130 ok en core, 3 nuevos en `config::raycast`), `pnpm build`, `pnpm test` (1 nuevo en `keys.test.ts`, que busca «Exportar» por su etiqueta), bundle debug y firma «Zapdos Dev»: en verde. La punta de `spec/zapdos-comandos` sigue en 8c6ddf5 (base de la rama): no hubo nada que fusionar. E2E con candado: `e2e-fase2.sh` 44 ✅ / 0 ❌, con dos casos nuevos: «Exportar todos» (7 comandos, el JSON se lee y trae todos los títulos) y «Exportar uno» (`--comando=copiar`: un solo objeto con `"output": "copy"`). `e2e-icono.sh` 72 ✅ / 0 ❌. Cómo queda: `config::raycast::export(config, id)` devuelve el nombre sugerido (`zapdos-commands.json` o `<nombre>.json`) y el JSON (`title`, `prompt`, `model`, `outputBehavior`, `creativity: "none"`, y de Zapdos `output`, `effort` y `hotkey`). La fila fija «Exportar comandos» (`zapdos:exportar`, tras «Importar comandos») y ⌘K → Exportar (segunda acción de `COMMAND_ACTIONS`) llegan a Rust por `launch` con `arguments.command` = el id de ⌘K; abren `NSSavePanel` limitado a `.json` (`dialogs::save_json`). Gancho de depuración: `--exportar=<ruta>` y opcional `--comando=<id>`, sin panel ni alertas; el log solo lleva `exportación comandos=N`. Decisiones: (1) `outputBehavior`: Pegar → `replace-selection`, Copiar → `open-in-raycast`; el campo de Zapdos `output` (`paste`|`copy`) manda al importar y un valor distinto rechaza la importación con el nombre del comando. Sin `output`, un comando que copia vuelve como Pegar (lo que Raycast documenta). (2) `model`: el id de Raycast del registro (`models::to_raycast`); un comando sin modelo propio omite `model`, así al importarlo sigue al predeterminado de quien importa en vez de quedar fijado al del exportador, y la importación no da aviso. Desviaciones: `keywords` y `strip_code_fence` no se exportan (no están en el ticket ni en Raycast). En el test de ⌘K del ticket 05, el límite «no se sale del menú» pasa a probarse con ↑ en la primera acción, porque ↓ ya llega a Exportar; el ticket 06 toca el mismo `COMMAND_ACTIONS` y ese test: al integrar, conservar todas las acciones y revisar el límite con la longitud final. Para Exportar reutilicé `on_main` y `show` de `import.rs` (ahora `pub(super)`). Smoke con el bundle (no está en los e2e): la fila por `--launcher=zapdos:exportar` y ⌘K → ↓ → Enter por `--launcher-key` abren el panel real; Esc lo cierra y el log da `exportación cancelada` las dos veces. Guardar desde el panel con el teclado real queda para el ticket 09.
