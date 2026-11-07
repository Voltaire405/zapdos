# 18: Tema grafito translúcido y logo como icono de estado

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** Zapdos se ve como Raycast y hace juego con su logo (`app/src-tauri/icons/icon.png`: rayo dorado sobre un marco grafito).

- **Material:** el launcher, la vista de resultado y Ajustes son translúcidos con efecto acrílico de macOS (vibrancy, material oscuro tipo HUD), con esquinas redondeadas y sin barra de título. El contenido se ve sobre el desenfoque del escritorio.
- **Paleta:** oscuro grafito por defecto y único tema por ahora (decisión del 2026-11-07). Fondo grafito semitransparente, texto claro, acento dorado tomado del rayo del logo para la fila seleccionada, el foco, los atajos y los estados activos. Los colores van en variables CSS para poder añadir un tema claro sin rehacer nada.
- **Icono de estado:** el logo completo, rayo y marco como una sola unidad, es el icono de la barra de menús en color, no como template image. Esto sustituye a las template images monocromas de la spec (§7.2.2) por decisión del usuario. Los cuatro estados se distinguen sobre el logo: `idle` es el logo tal cual; `running` lleva un indicador (punto o anillo dorado); `paused` va atenuado o con una barra diagonal; `attention` lleva un punto de alerta. Tamaño de 18 pt (@1x 18 px, @2x 36 px). Se generan con el script existente (`scripts/iconos-estado.py`) a partir del logo.

**Blocked by:** 17 (panel no activante), simplify de la rama de integración

**Status:** resolved

- [x] Launcher, vista de resultado y Ajustes translúcidos con vibrancy oscura; el panel no activante (ticket 17) sigue recibiendo el teclado (`key=true` en el log)
- [x] Sin barra de título ni botones de cerrar/minimizar/zoom en ninguna ventana, como Raycast; Ajustes se cierra con Esc o ⌘W (petición del usuario, 2026-11-07)
- [x] Paleta grafito + acento dorado en variables CSS, aplicada a las tres vistas, con contraste de texto AA
- [x] Icono de estado = logo en color en los cuatro estados, distinguibles a 18 pt, en modo claro y oscuro de la barra de menús
- [x] `./scripts/e2e-fase2.sh` y `./scripts/e2e-icono.sh` siguen en verde
- [x] Captura de pantalla de cada vista guardada para revisión (`screencapture` desde script)

## Comments

2026-11-07: resuelto (merge 4c8ba06). vibrancy `hudWindow`, sin barra de título ni botones, acento `#f4bc35`, logo en color en los 4 estados (lámina en `target/capturas/iconos-estado.png` de zapdos-t18). `e2e-fase2.sh` 17/17, `e2e-icono.sh` 55/55, `--panel` key=true. Pendiente: ejecutar `scripts/capturas.sh` tras reiniciar la terminal con el permiso de Grabación de pantalla.

2026-11-07 (usuario): la barra de menús usa solo el rayo interno, monocromo y como template image (el logo completo sigue siendo el icono de la app). Ajustes añade «General» con «Mostrar en la barra de menús» e «Iniciar con la sesión». Se implementa junto a los arreglos de la revisión de código (rama fix/code-review).

2026-11-07: capturas generadas con `scripts/capturas.sh` (target/capturas/). Rayo monocromo como template en la barra de menús y sección «General» en Ajustes fusionados en db241f4. Las capturas reales de «idle» y «running» coinciden porque el script captura antes del cambio de estado; el cambio lo verifica `e2e-icono.sh`.
