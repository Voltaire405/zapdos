# 05: Gate de la Fase 0 en macOS

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el usuario ejecuta la matriz manual de la Fase 0 en su Mac, siguiendo un `TESTING.md` que deja el agente, y registra los resultados. Si el gate falla, se abren tickets de corrección antes de pasar a la Fase 1.

**Blocked by:** 01, 03, 04

**Status:** ready-for-human

- [ ] Existe `TESTING.md` con el checklist: TextEdit, Chrome (textarea y contenteditable), VS Code, Slack o Discord, Terminal (solo lectura; documentar el pegado) y Pages o Word
- [ ] Lectura y reemplazo correctos en cada app de la matriz
- [ ] p95 de captura < 150 ms por AX y < 400 ms por copia simulada, medido con el log del spike
- [ ] Clipboard idéntico tras 20 ejecuciones seguidas, con texto enriquecido e imágenes
- [ ] El beep de la copia sin selección está documentado
- [ ] Resultados anotados en `## Comments` de este ticket
