# 10: Launcher

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el usuario abre el launcher con el atajo global (por defecto ⌥Space, configurable en `[launcher]`, con override `hotkey_macos`) y elige cualquier comando. La captura ocurre antes de mostrar la ventana. Lo que ofrece la vista de búsqueda:
- búsqueda difusa por título, id y `keywords`, ordenada por coincidencia y por uso reciente; con la búsqueda vacía, los recientes van primero;
- filas con icono, título, atajo y proveedor/modelo;
- una franja de contexto con la vista previa de la entrada y su origen;
- los comandos que solo admiten selección aparecen deshabilitados cuando no hay texto.

Enter ejecuta y la misma ventana pasa a la vista de resultado. Tab abre el campo de argumento. ⌘Enter ejecuta sin acción primaria. El atajo del launcher funciona como toggle.

**Blocked by:** 09

**Status:** resolved

- [ ] Atajo → 2–3 letras → Enter reemplaza la selección en TextEdit, Chrome y VS Code
- [ ] p95 < 100 ms hasta la ventana visible con lectura por AX y < 450 ms con copia simulada
- [ ] Teclado completo: ↑/↓, Ctrl+P/N, Enter, Tab (argumento), ⌘Enter, ⌘, (Ajustes) y Esc (borra la búsqueda y, si está vacía, cierra)
- [ ] La franja muestra «Selección · {app}», «Clipboard» o «Sin texto»
- [ ] Un comando `input = ["argument"]` acepta el texto escrito tras Tab
- [ ] El uso reciente persiste en un archivo local y ordena los resultados
- [ ] Pulsar el atajo con la ventana visible la oculta

## Comments

2026-11-07: resuelto en spec/zapdos-v1. Verificado con `./scripts/e2e-fase2.sh` (17 ✅ + launcher escrito a mano) y `./scripts/e2e-icono.sh` (55/55 ✅), tras el panel no activante (ticket 17) y las keys de prueba por archivo (0273cb9, a1e7791).
