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
