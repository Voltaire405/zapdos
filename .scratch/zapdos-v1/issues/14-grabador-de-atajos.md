# 14: Grabador de atajos

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** en Ajustes, el usuario cambia el atajo del launcher y el de cada comando con un campo «pulsa la combinación» que muestra ⌥ ⌘ ⇧ ⌃. El grabador:
- exige un modificador (salvo F13–F24);
- rechaza los atajos reservados (⌘Q, ⌘Tab, …);
- detecta duplicados en línea.

El atajo nuevo se aplica al instante. Si su registro falla, se revierte al anterior con el motivo («en uso por otra aplicación»). Elegir ⌘Space muestra la guía para desactivar Spotlight, con un botón a los ajustes de Teclado. El cambio se escribe en `commands.toml` preservando comentarios y formato. Si en el primer arranque el atajo por defecto falla, Ajustes se abre con el grabador enfocado.

**Blocked by:** 10, 12

**Status:** resolved

- [ ] Cambiar el atajo del launcher surte efecto sin reiniciar
- [ ] Un atajo inválido, reservado o en uso revierte al anterior con un mensaje
- [ ] Con Spotlight activo, ⌘Space muestra la guía; con Spotlight desactivado, ⌘Space abre el launcher
- [ ] `commands.toml` conserva comentarios y formato tras guardar un atajo (test desde string)
- [ ] Un atajo en conflicto pone el icono en `attention` («Atajo X en uso por otra app»)

## Comments

2026-11-07: resuelto en spec/zapdos-v1. Verificado con `./scripts/e2e-fase2.sh` (17 ✅ + launcher escrito a mano) y `./scripts/e2e-icono.sh` (55/55 ✅), tras el panel no activante (ticket 17) y las keys de prueba por archivo (0273cb9, a1e7791).
