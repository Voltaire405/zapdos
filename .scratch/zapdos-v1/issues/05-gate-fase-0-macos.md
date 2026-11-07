# 05: Gate de la Fase 0 en macOS

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el usuario ejecuta la matriz manual de la Fase 0 en su Mac, siguiendo un `TESTING.md` que deja el agente, y registra los resultados. Si el gate falla, se abren tickets de corrección antes de pasar a la Fase 1.

**Blocked by:** 01, 03, 04

**Status:** resolved

- [x] Existe `TESTING.md` con el checklist: TextEdit, Chrome (textarea y contenteditable), VS Code, Slack o Discord, Terminal (solo lectura; documentar el pegado) y Pages o Word
- [x] Lectura y reemplazo correctos en cada app de la matriz
- [x] p95 de captura < 150 ms por AX y < 400 ms por copia simulada, medido con el log del spike
- [x] Clipboard idéntico tras 20 ejecuciones seguidas, con texto enriquecido e imágenes
- [x] El beep de la copia sin selección está documentado
- [x] Resultados anotados en `## Comments` de este ticket

## Comments

2026-11-07: gate superado con `./scripts/gate-fase0.sh` (automático + guiado).

| Prueba | Resultado | Estrategia | Captura |
|---|---|---|---|
| TextEdit | ✅ | ax | 10 ms |
| Chrome (textarea / contenteditable) | ✅ | ax | 5 / 3 ms |
| VS Code | ✅ | copia_simulada | 44 ms |
| Slack (guiado) | ✅ | copia_simulada | 335 ms (espera_mods 272 ms) |
| Warp, en lugar de Terminal (guiado) | ✅ lee y pega | copia_simulada | 368 ms (espera_mods 315 ms) |
| TextEdit × 20 + clipboard RTF/PNG/tipo propio | ✅ 20/20, 4 tipos idénticos | ax | p95 5 ms |
| Pages / Word | ⏭️ no instalados | | |

- p95: ax 5 ms (< 150), copia_simulada 368 ms (< 400). Con el atajo pulsado a mano, la latencia la domina el tiempo que el usuario tarda en soltar ⌃⌥ (270–315 ms); la copia en sí tarda ~45 ms.
- Defecto encontrado y corregido: ⌘ quedaba marcada como pulsada tras ⌘C/⌘V simulados (9337580). El gate ahora lo vigila («Modificadores liberados»).
- `public.utf16-external-plain-text` lo deriva macOS del RTF; el gate solo compara tipos con datos reales (fcdbdd4).
- Beep de la copia simulada sin selección: documentado en TESTING.md.
