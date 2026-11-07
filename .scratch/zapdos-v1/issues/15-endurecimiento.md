# 15: Endurecimiento — caché de estrategia, recarga en caliente y logs

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** tres mejoras de robustez:
- **Caché de estrategia:** Zapdos recuerda en memoria, por bundle id, qué estrategia de lectura funciona en cada app y no repite el intento lento.
- **Recarga en caliente:** editar `commands.toml` aplica los cambios (comandos, atajos y proveedores) mediante un file watcher. Si el archivo nuevo es inválido, se sigue usando el último válido y el icono pasa a `attention`.
- **Logs rotativos:** sin el contenido de los textos ni las keys.

**Blocked by:** 09

**Status:** resolved

- [ ] La segunda invocación en VS Code usa directamente la copia simulada (visible en el log) y es más rápida que la primera
- [ ] Guardar `commands.toml` con un comando nuevo lo hace aparecer en el launcher sin reiniciar
- [ ] Guardarlo con un error mantiene la configuración anterior y muestra la línea en el menú
- [ ] Los logs rotan por tamaño y no contienen texto capturado, resultados ni keys
- [ ] Test de la caché con fakes: una estrategia fallida no se reintenta para el mismo bundle id

## Comments

2026-11-07: resuelto en spec/zapdos-v1. Verificado con `./scripts/e2e-fase2.sh` (17 ✅ + launcher escrito a mano) y `./scripts/e2e-icono.sh` (55/55 ✅), tras el panel no activante (ticket 17) y las keys de prueba por archivo (0273cb9, a1e7791).
