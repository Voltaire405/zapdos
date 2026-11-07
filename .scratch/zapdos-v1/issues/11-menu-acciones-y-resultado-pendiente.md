# 11: Menú de acciones (⌘K) y resultado pendiente

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** sobre la vista de resultado, ⌘K abre el menú de acciones:
- **Paste:** igual que Enter con `output = paste`;
- **Copy Response:** copia sin restaurar el clipboard anterior;
- **Retry:** repite la llamada con la misma entrada;
- **copiar la entrada.**

Si la ventana pierde el foco, se oculta, el stream sigue en segundo plano y el resultado queda pendiente. El atajo del launcher reabre la vista de resultado, en vivo si sigue el stream, tras un nuevo `capture()` para que Enter pegue en la app activa de ese momento. Esc sobre un resultado pendiente lo descarta y vuelve a la búsqueda. Un comando nuevo descarta el pendiente. Un atajo de comando durante un stream en vuelo se ignora con aviso.

**Blocked by:** 09

**Status:** resolved

- [ ] ⌘K lista las cuatro acciones, que se navegan con teclado y funcionan
- [ ] Clic fuera durante el stream → la ventana se oculta, el stream termina y el launcher reabre el resultado completo
- [ ] Reabrir un pendiente y pulsar Enter pega en la app activa en ese momento
- [ ] Un atajo de comando durante el stream muestra un aviso y no arranca otra Invocación
- [ ] Lanzar un comando con un pendiente terminado lo descarta
- [ ] Tests de la Invocación con fakes: pendiente que sobrevive a la ocultación, reemplazo por la siguiente Invocación, atajo ignorado en vuelo y Copy Response sin restauración

## Comments

2026-11-07: resuelto en spec/zapdos-v1. Verificado con `./scripts/e2e-fase2.sh` (17 ✅ + launcher escrito a mano) y `./scripts/e2e-icono.sh` (55/55 ✅), tras el panel no activante (ticket 17) y las keys de prueba por archivo (0273cb9, a1e7791).
