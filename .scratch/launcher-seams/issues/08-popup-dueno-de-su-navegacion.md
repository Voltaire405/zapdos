# 08: Popup dueño de su navegación

Parent: `.scratch/launcher-seams/spec.md`

**What to build:** un reducer de menú puro, encima del paso de navegación, lleva el elemento resaltado, el filtro y el paso de confirmar (p. ej. eliminar). `Popup` lo usa y maneja sus propias teclas. Cada vista (⌘K del launcher y del chat, historial, Notes, marcadores) solo le pasa los items y `onPick`. Para el usuario, Enter, Esc, la búsqueda y la confirmación funcionan igual en todos los menús, y Esc cancela siempre la confirmación. El tipo de tecla deja de estar duplicado entre `keys.ts` y el estado del historial.

**Blocked by:** 07

**Status:** ready-for-agent

- [ ] Tests del reducer: el filtro reinicia el resaltado, confirmar y cancelar con Esc, Enter con la lista vacía.
- [ ] Ninguna vista reescribe ↑/↓/Enter/Esc para su menú.
- [ ] Un solo tipo de tecla.
- [ ] Suite liviano verde.
