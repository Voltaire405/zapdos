# 02: Spike — atajo → captura por accesibilidad → MAYÚSCULAS → pegar (macOS)

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el primer tracer bullet. El usuario selecciona texto en TextEdit, pulsa el atajo del spike y la selección se reemplaza por su versión en mayúsculas. Incluye:
- el workspace de Cargo (`zapdos-core`, `zapdos-platform`, `zapdos-spike`);
- los puertos en `core` (ADR-0002) y sus adapters mínimos para macOS: destino, lectura de la selección por AX, pegado con ⌘V simulado y texto del clipboard;
- un log por ejecución con la app, la estrategia de lectura, las latencias por etapa y el éxito o fallo;
- CI en `macos-latest` con `cargo clippy -D warnings` y `cargo test`.

**Blocked by:** None (can start immediately). Para probarlo sin perder el permiso en cada compilación conviene tener el 01; mientras tanto vale la firma ad-hoc.

**Status:** resolved

- [ ] El spike queda residente, registra un atajo global con `global-hotkey` y comprueba el permiso de Accesibilidad al arrancar (si falta, lo pide y avisa)
- [ ] Con texto seleccionado en TextEdit, el atajo reemplaza la selección por la misma en mayúsculas
- [ ] Antes del ⌘V simulado se espera a que se suelten los modificadores (timeout ~500 ms) y el evento lleva flags explícitas
- [ ] Cada ejecución registra la app (bundle id), la estrategia `ax`, las latencias de captura y pegado, y el resultado
- [ ] `core` compila sin dependencias de SO ni de Tauri; los adapters de macOS van detrás de `#[cfg(target_os = "macos")]`
- [ ] CI en verde en `macos-latest`

## Comments

Resuelto en ticket/02-spike-captura-ax (9afe35a, f296e3a), fusionado en be45df1 vía d61913b. Verificado: build, clippy -D warnings, tests de core con fakes, el spike arranca. Solo manual: ⌃⌥U en TextEdit y CI en GitHub (no hay remoto).
