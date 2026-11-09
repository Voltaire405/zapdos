# 03: Los atajos dejan el editor como Borrador

Parent: `.scratch/launcher-seams/spec.md`

**What to build:** cualquier atajo sale del Editor de comandos: el del launcher, el del historial y el de un comando. Si había cambios sin guardar, primero los deja como Borrador; si no, solo cierra el editor. Después hace lo que haría con el editor cerrado:
- el atajo del launcher abre la búsqueda o reabre el Resultado pendiente;
- el del historial abre el historial;
- el de un comando lo ejecuta.

Desaparecen el aviso «Guarda o descarta los cambios del editor…», el bloqueo de los atajos de comando y el estado de «sin guardar» de la app. El editor deja de ser «pegajoso»: el atajo del launcher ya no vuelve a él.

**Blocked by:** 01, 02

**Status:** ready-for-agent

- [ ] La tabla de la decisión de atajo gana: editor con cambios → Borrador y vista del atajo; editor sin cambios → vista del atajo, sin Borrador.
- [ ] Con el editor abierto (con o sin cambios), el atajo del launcher abre la búsqueda y el del historial abre el historial.
- [ ] El atajo de un comando lo ejecuta aunque el editor tenga cambios, y los cambios quedan como Borrador.
- [ ] El aviso de «editor sin guardar» y su estado ya no existen en el código.
- [ ] El e2e `editor` cubre salir por un atajo con cambios y ver la fila «Borrador»; `TESTING.md` actualizado.
- [ ] Suite liviano verde.
