# 17: La ventana de Zapdos no recibe el teclado

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** al pulsar el atajo de un comando o del launcher, la ventana de Zapdos aparece **y recibe el teclado** (escribir, Enter, Esc, ⌘K) sin depender de que macOS active la app. Hoy `app.show()` + `window.show()` + `set_focus()` no consiguen activarla: desde macOS 14 la activación es cooperativa y la app de origen (TextEdit) sigue al frente. La ventana se oculta enseguida por «pérdida de foco» y ningún flujo del e2e de la Fase 2 funciona.

Enfoque: la ventana se convierte en un `NSPanel` con `NSWindowStyleMaskNonactivatingPanel` que puede volverse ventana clave (`canBecomeKeyWindow = true`), nivel flotante, `collectionBehavior` con `canJoinAllSpaces` y `fullScreenAuxiliary`. Así recibe el teclado sin activar la app y, al ocultarse, el teclado vuelve solo a la app de origen. Mantiene la semántica de ADR-0001 («la ventana toma el foco» = recibe el teclado); actualiza el ADR con una línea sobre el mecanismo. Opciones: `tauri-nspanel` (comprobar compatibilidad con Tauri 2) u `objc2` directamente.

Detectado el 2026-11-07 al ejecutar `./scripts/e2e-fase2.sh`: todos los casos de UI fallan con «no apareció con foco (frente: com.apple.TextEdit)», aunque el log muestra que el atajo llega.

**Blocked by:** 09, 10, 11

**Status:** resolved

- [ ] Atajo de comando y atajo del launcher: la ventana aparece y es la ventana clave (verificable desde el log con un hook de depuración, sin teclado)
- [ ] La pérdida de foco real (clic fuera, ⌘Tab) sigue ocultando la ventana y conservando el resultado pendiente
- [ ] Al pegar, el teclado vuelve a la app de origen y ⌘V llega a ella
- [ ] La ventana aparece sobre apps en pantalla completa y en el Space actual
- [ ] `./scripts/e2e-fase2.sh` pasa entero, ejecutado desde la terminal del usuario (la comprobación «frente» del script se adapta: con un panel no activante la app al frente sigue siendo la de origen)

## Comments

2026-11-07: resuelto en spec/zapdos-v1. Verificado con `./scripts/e2e-fase2.sh` (17 ✅ + launcher escrito a mano) y `./scripts/e2e-icono.sh` (55/55 ✅), tras el panel no activante (ticket 17) y las keys de prueba por archivo (0273cb9, a1e7791).
