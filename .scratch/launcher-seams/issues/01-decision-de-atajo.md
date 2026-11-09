# 01: Una sola decisión para los atajos de la ventana

Parent: `.scratch/launcher-seams/spec.md`

**What to build:** este ticket prepara el código (prefactor) para el 03. El atajo del launcher y el del Historial del portapapeles deciden qué hacer con la ventana mediante una sola función pura. Recibe el atajo pulsado y el estado: ventana visible, Invocación viva con Resultado pendiente y editor abierto con o sin cambios. Devuelve la acción. Los dos atajos pasan a ser adapters finos sobre ella. Los atajos de comando siguen su camino.

El comportamiento visible no cambia:
- ventana visible → se cierra;
- atajo del launcher con Resultado pendiente → lo reabre;
- atajo del historial → abre el historial y reemplaza el pendiente, como cualquier Invocación nueva (el Chat sigue y se retoma con Tab);
- el bloqueo de hoy con el editor sin guardar se mantiene hasta el 03.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] Hay una función pura de decisión en el crate de la app, con tests de tabla (`cargo test -p zapdos`): visible → cerrar; launcher con pendiente → reabrir; historial con pendiente → historial; launcher sin pendiente → búsqueda.
- [x] El atajo del launcher y el del historial solo traducen el estado y ejecutan la acción devuelta.
- [x] El e2e `launcher` sigue igual que antes: los dos ❌ («Return con Ajustes abierto», «Sin selección avisa») ya fallaban en la base `spec/launcher-seams` con la misma salida; los demás casos, en verde.
- [x] Suite liviano verde.
