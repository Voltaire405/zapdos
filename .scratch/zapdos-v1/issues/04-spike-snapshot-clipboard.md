# 04: Spike — snapshot del clipboard en todos los formatos

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** después de cada ejecución del spike, el clipboard del usuario queda idéntico al original aunque contuviera texto enriquecido, imágenes o tipos propietarios. El snapshot recorre todos los ítems y tipos del pasteboard. La restauración ocurre tras un retardo configurable (200–400 ms) posterior al pegado. La escritura temporal del pegado se marca como transitoria para que los gestores de historial (p. ej. Maccy) no la registren. La restauración está garantizada también ante errores (guard).

**Blocked by:** 02

**Status:** resolved

- [ ] Con una imagen o texto RTF copiado, tras ejecutar el spike el clipboard contiene exactamente los mismos ítems y tipos
- [ ] El retardo de restauración es configurable (flag o variable del spike)
- [ ] La escritura temporal lleva `org.nspasteboard.TransientType` y no aparece en Maccy
- [ ] Si una etapa falla tras el snapshot, el clipboard se restaura igualmente (test en `core` con fakes)

## Comments

Resuelto en ticket/04-snapshot-clipboard (9e60f1e), fusionado en be45df1. Verificado: tests del guard con fakes y test ignorado contra el pasteboard real (RTF, imagen, tipo propio, marca transitoria). Solo manual: Maccy y apps reales — gate 05. Sin probar: file promises (datos perezosos).
