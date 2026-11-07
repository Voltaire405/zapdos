# Pruebas manuales y guiadas

## Fase 0 — gate del spike en macOS (ticket 05)

Requisitos: la firma «Zapdos Dev» (`./scripts/setup-firma-macos.sh`), el permiso de Accesibilidad concedido al spike y, para la terminal que ejecuta el script, el permiso de Accesibilidad y de Automatización (System Events, TextEdit, Chrome, VS Code).

```sh
./scripts/gate-fase0.sh                 # todo
./scripts/gate-fase0.sh textedit chrome # solo algunos casos
RUNS=50 ./scripts/gate-fase0.sh clipboard
```

El script compila, firma y lanza el spike con `launchd`, conduce cada app con `osascript`, y escribe el resumen en `target/gate/resultado.md` y el log del spike en `target/gate/spike.log`.

| Caso | Cómo se prueba |
|---|---|
| TextEdit | Automático: lee el documento por AppleScript |
| Chrome (textarea, contenteditable) | Automático: HTML local, lectura con ⌘A ⌘C |
| VS Code | Automático: archivo temporal, se guarda y se lee del disco |
| Slack | Guiado: escribes y seleccionas texto en el cuadro de mensaje **sin enviarlo** y pulsas ⌃⌥U |
| Terminal | Guiado: solo lectura; el script te pide documentar qué pasa al pegar |
| Pages / Word | No instalados: se marcan como omitidos |
| Clipboard | Automático: RTF + PNG + tipo propio, huella sha256 por tipo antes y después de `RUNS` ejecuciones |
| Latencias | p95 de `captura_ms` por estrategia (objetivo: `ax` < 150 ms, `copia_simulada` < 400 ms) |

Comportamientos conocidos:

- La copia simulada sin selección puede emitir el «beep» del sistema en algunas apps. Es aceptable en v1.
- La prueba de clipboard sobrescribe el contenido actual del clipboard con datos de prueba.
