# 02: Launcher instantáneo con captura al ejecutar

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** el atajo del launcher muestra la ventana y le da el teclado sin esperar a ninguna captura. Solo consulta el destino; no lee la selección ni el clipboard, y no simula ⌘C.

Al elegir un comando, Zapdos lee lo que piden sus marcadores:
- primero por accesibilidad;
- si falla, oculta la ventana, devuelve el teclado al destino, hace la copia simulada con snapshot y restauración del clipboard, y muestra la vista de resultado.

En lugar de la vista previa de la entrada, el launcher muestra qué leerá el comando resaltado («Usa: selección», «Usa: clipboard»). Abrir y cerrar con Esc no tiene ningún efecto sobre el clipboard ni sobre el destino.

Se mantienen la caché de estrategia, las protecciones (destino protegido, secure input, modificadores pulsados) y el reabrir de un resultado pendiente.

**Blocked by:** 01

**Status:** resolved

- [x] `visible_ms` p95 < 200 ms en 20 aperturas medidas por `e2e-fase2.sh`, desde el atajo hasta la ventana visible y clave, con TextEdit, Chrome y VS Code al frente.
- [x] Abrir y cerrar con Esc deja el clipboard idéntico (huella) y no publica ningún evento de teclado.
- [ ] Elegir un comando con `{selection}` en TextEdit (por accesibilidad) y en Chrome (por copia simulada) pega el resultado en el destino y restaura el clipboard.
- [x] Un comando con `{selection}` y sin texto seleccionado avisa y no llama al proveedor.
- [x] Test con puertos falsos: abrir no llama a ningún lector, y ejecutar llama solo a los lectores que piden los marcadores.
- [x] `e2e-fase2.sh` y `e2e-icono.sh` en verde.

## Comments

- 2026-11-07 (implementer): `cargo build`, `clippy -D warnings`, `fmt --check`, `cargo test` (121 ok), `pnpm build`, `pnpm test` (12 ok), bundle debug y firma «Zapdos Dev»: en verde. Criterios: 5/6; el 3 queda abierto (ver la desviación 2). E2E: `e2e-fase2.sh` 27 ✅ / 0 ❌ (sigue ⏭️ manual escribir en el launcher); `e2e-icono.sh` 60 ✅ / 0 ❌. `visible_ms` p95 de 20 aperturas visibles y clave: TextEdit 5,7 ms, Chrome 5,2 ms, VS Code 5,8 ms (antes 430–700 ms). Abrir y cerrar con Esc 5 veces: huella del clipboard idéntica y 0 eventos de teclado. Al ejecutar: TextEdit por AX, VS Code por copia simulada (captura 31–38 ms, el clipboard restaurado), y sin selección `Empty(Selection)` sin `llm_ms`. Cómo queda: el launcher abre con `Launch::begin(&[])` (solo destino y protecciones) y `Launch::read` lee los marcadores del comando elegido antes de leer la key; antes del ⌘C oculta el panel y espera a que deje de ser clave, también cuando la caché salta AX. Las filas ya no se deshabilitan: un marcador vacío avisa al ejecutar. La franja dice «Usa: selección, clipboard», como la spec, y queda vacía si el comando solo usa el argumento o nada. Desviaciones: (1) la worktree está en `zapdos/zapdos-t02`, no en `zapdos-t02` junto al repo. (2) En esta Mac Chrome expone la selección por AX (sondeado: textarea y contenteditable), así que pega por AX y el criterio 3 no se cumple tal como está escrito. La copia simulada se verifica en VS Code, que no la expone: oculta el panel, pega y restaura el clipboard. Decidir si vale VS Code o probar Chrome en una Mac sin cliente AX activo. (3) Elegir la fila en el e2e va por el gancho de depuración `--launcher=<id|close>`, que usa el mismo canal que Enter, porque System Events no escribe en el panel. Esc sí se prueba con la tecla real. (4) Gancho de depuración nuevo: `post_cmd` registra «evento de teclado simulado» (sin texto) para contar teclas. (5) Arreglado un bug previo de foco: tras un resultado, el campo del launcher no recibía el foco al abrir (Esc no cerraba) y, oculto, se quedaba las teclas de la vista de resultado (⌘K ↓ elegía Paste).

2026-11-07 (merge): criterio 3 aceptado con VS Code como ruta de copia simulada; en esta Mac Chrome entrega la selección por accesibilidad.
