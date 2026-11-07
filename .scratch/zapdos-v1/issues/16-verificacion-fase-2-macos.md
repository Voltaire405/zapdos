# 16: Verificación de la Fase 2 en macOS

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el usuario recorre en su Mac los criterios de aceptación de la app completa (§7.1.4 y §7.2.6 de la spec original, adaptados a ADR-0001) con un checklist en `TESTING.md`, y anota los resultados. Lo que falle se convierte en tickets de corrección.

**Blocked by:** 10, 11, 12, 13, 14, 15

**Status:** ready-for-human

- [ ] `TESTING.md` incluye el checklist de la Fase 2
- [ ] Atajo → 2–3 letras → Enter reemplaza correctamente en ≥ 95 % de 20 intentos por app (TextEdit, Chrome y VS Code)
- [ ] Latencias del launcher dentro del objetivo (p95 < 100 ms por AX y < 450 ms por copia simulada)
- [ ] La ventana aparece en el monitor del cursor y sobre apps en pantalla completa
- [ ] Nunca se pega en una ventana equivocada: si el foco no vuelve, se copia y se avisa
- [ ] Criterios del icono de estado: los cuatro estados, la pausa, la segunda instancia y el atajo actualizado en el menú
- [ ] Resultados anotados en `## Comments` de este ticket

## Comments

2026-11-07: verificación automatizada hecha.
- `./scripts/e2e-fase2.sh`: 17/17 ✅ (pegar, copiar, Esc, toggle 10/10, p95 hasta la ventana 13 ms por AX, ⌘K Copy Response, reabrir y pegar en otra app, atajo en vuelo ignorado, recarga en caliente, log sin textos).
- `./scripts/e2e-icono.sh`: 55/55 ✅ (cuatro estados, pausa, segunda instancia, atajo actualizado, Ajustes, keys sin llegar al WebView, timeouts sin reiniciar, grabador).
- A mano: launcher con el teclado real → «HOLA ZAPDOS» pegado.

Queda para el humano (visual o hardware):
- [ ] Icono en modo claro, oscuro y resaltado
- [ ] Ventana sobre una app en pantalla completa y en el monitor del cursor
- [ ] Copia simulada en Chrome/VS Code con el teclado real (p95 < 450 ms hasta la ventana)
- [ ] ⌘V en el campo de key de Ajustes y grabar un atajo con el teclado real

2026-11-07: revisión de código (`simplify` + `code-review`) aplicada y fusionada (3f96cde, db241f4): sin actuar sobre diálogos protegidos, sin ⌘C/⌘V con modificadores pulsados, rearme único de atajos, Ajustes oculto en vez de destruido, vocabulario del glosario, README con limitaciones. Verificado: `e2e-fase2.sh` 17/17, `e2e-icono.sh` 120/120, gate Fase 0 9/9, e2e Fase 1 3/3.
