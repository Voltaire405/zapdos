# 07: Las listas se detienen en los extremos

Parent: `.scratch/launcher-seams/spec.md`

**What to build:** en todas las listas, ↑ en el primer elemento y ↓ en el último no se mueven: el launcher, ⌘K del launcher y del chat, el historial, Notes y el menú de marcadores del editor. Hoy el launcher ya se detiene y los menús dan la vuelta. Lo resuelve una función pura de paso de navegación en `keys.ts`, que mueve el resaltado y deja Enter y Esc como efecto. La usan el reducer del launcher y todos los menús.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Tests sin React de la función: detenerse en ambos extremos, Enter y Esc como efecto y Enter con la lista vacía.
- [ ] Los tests actuales de `keys.test.ts` siguen verdes sin cambiar de comportamiento.
- [ ] Ningún menú da la vuelta.
- [ ] Suite liviano verde.
