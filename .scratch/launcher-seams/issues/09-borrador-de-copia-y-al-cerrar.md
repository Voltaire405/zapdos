# 09: Borrador de la copia y al cerrar con un atajo

Parent: `.scratch/launcher-seams/spec.md`

**What to build:** se cierran dos huecos de los tickets 03 y 04 por los que se perdían cambios sin guardar.

- **Copia (Duplicar):** al dejar el editor de una copia con cambios, queda su propio Borrador, con una clave por copia. Así no pisa el Borrador del comando nuevo. Al guardarla se crea el comando y su Borrador desaparece. Enter sobre su fila la reabre como copia. Lo decidió el usuario, frente a la opción de perder los cambios de una copia.
- **Cerrar con un atajo:** si la ventana está visible con el editor con cambios, el atajo la cierra y deja el Borrador en ese momento, no en la siguiente pulsación.

**Blocked by:** 03, 04

**Status:** ready-for-agent

- [ ] Test: una copia modificada deja su Borrador, no toca el del comando nuevo, y guardarla lo descarta.
- [ ] Test: la fila del Borrador de una copia abre el editor de la copia con los cambios.
- [ ] Test de tabla: visible con el editor con cambios → cerrar y Borrador.
- [ ] Una copia sin cambios no deja Borrador.
- [ ] Suite liviano verde.
