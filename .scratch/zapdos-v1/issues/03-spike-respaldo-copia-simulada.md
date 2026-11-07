# 03: Spike — respaldo por copia simulada

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el spike también funciona en apps donde AX no devuelve la selección (Chrome, VS Code, Slack o Discord, terminales). Cuando la estrategia de lectura por accesibilidad falla o devuelve vacío, se simula ⌘C y la copia se detecta por el `change_token` del clipboard, no por su contenido. El log indica qué estrategia se usó.

**Blocked by:** 02

**Status:** resolved

- [ ] Con texto seleccionado en Chrome (textarea y contenteditable) y en VS Code, el atajo lo pasa a mayúsculas
- [ ] La copia simulada espera a que se suelten los modificadores y hace polling de `change_token` cada ~10 ms con timeout de ~300 ms
- [ ] Si el token no cambia, se registra «sin selección» y no se pega nada
- [ ] El log registra la estrategia `copia_simulada` y su latencia
- [ ] La cadena de estrategias tiene tests en `core` con fakes: AX con texto → no copia; AX vacío → copia simulada; ninguna → sin selección

## Comments

Resuelto en ticket/03-copia-simulada (2dd7e25), fusionado en cec0ccd. Verificado: tests de la cadena de estrategias con fakes. Solo manual: Chrome (textarea/contenteditable) y VS Code — gate 05.
