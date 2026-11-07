# 12: Icono de estado completo (macOS)

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el icono de la barra de menús (template image de 18 pt) refleja los estados `idle`, `running`, `paused` y `attention`, con prioridad `attention > running > paused > idle`. El tooltip muestra el atajo real, el comando en curso o el motivo de la alerta. El menú contiene:
- abrir el launcher (con el atajo);
- comandos recientes (hasta 5), que siguen la secuencia de captura;
- avisos de atención y «Cancelar: {comando}» mientras hay uno en vuelo;
- pausar atajos, recargar configuración y abrir `commands.toml` (con `tauri-plugin-opener`);
- Ajustes e iniciar con la sesión (`tauri-plugin-autostart`, desactivado por defecto);
- Acerca de;
- Salir: cancela el stream, restaura el clipboard pendiente y desregistra los atajos.

El menú se actualiza en lugar de recrear el icono. `[tray] visible = false` lo oculta, salvo en estado `attention`.

**Blocked by:** 09

**Status:** resolved

- [ ] El icono aparece en ≤ 1 s y se ve bien en modo claro, oscuro y resaltado
- [ ] Cada estado muestra su icono (cambia el dibujo, no solo el color) y su tooltip
- [ ] «Pausar atajos» desactiva y restaura todos los atajos al instante
- [ ] Un comando reciente lanzado desde el menú pega en la app que estaba activa
- [ ] Salir con un stream en vuelo deja el clipboard intacto
- [ ] Un error en `commands.toml` pone el icono en `attention` con «Error en commands.toml (línea N)» y sigue usando la última configuración válida
- [ ] El atajo mostrado en el menú y el tooltip se actualiza al cambiarlo

## Comments

2026-11-07: resuelto en spec/zapdos-v1. Verificado con `./scripts/e2e-fase2.sh` (17 ✅ + launcher escrito a mano) y `./scripts/e2e-icono.sh` (55/55 ✅), tras el panel no activante (ticket 17) y las keys de prueba por archivo (0273cb9, a1e7791).
