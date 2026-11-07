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

## Fase 1 — spike con un comando de `commands.toml` (ticket 06)

El spike recibe la ruta de `commands.toml` y, opcionalmente, el id del comando (por defecto, el primero). Sin argumentos sigue en el modo de la Fase 0 (mayúsculas), que es el que usa `gate-fase0.sh`. Los proveedores con `requires_key = true` leen su key del llavero (ticket 07, ver abajo).

Ejemplo para Ollama local (`ollama pull llama3.2`):

```toml
[launcher]
hotkey = "Alt+Space"

[tray]
visible = true

[[provider]]
id = "ollama"
kind = "openai_compat"
base_url = "http://localhost:11434/v1"
requires_key = false

[[command]]
id = "corregir"
title = "Corregir ortografía"
input = ["selection", "clipboard"]   # {{input}} = la primera fuente no vacía
output = "paste"
provider = "ollama"
model = "llama3.2"
temperature = 0.2
system = "Corrige la ortografía y la gramática. Responde solo con el texto corregido."
prompt = "{{input}}"
```

```sh
cargo build && codesign --force --sign "Zapdos Dev" target/debug/zapdos-spike
target/debug/zapdos-spike commands.toml corregir
```

Selecciona texto en TextEdit y pulsa ⌃⌥U: los deltas salen en la terminal y, al terminar, la respuesta reemplaza la selección y el clipboard se restaura. La línea del log añade `fuente=` y `llm_ms=`. Sin selección ni texto en el clipboard el resultado es `NoInput` y no se llama al LLM. Un error de configuración se informa con su línea y el spike sale con código 2.

Verificación automática sin Ollama: `cargo test -p zapdos-core` incluye una Invocación de extremo a extremo contra un servidor OpenAI-compatible falso en `127.0.0.1` (fixtures SSE en `crates/zapdos-core/fixtures/`).

Manual (requiere Ollama): la Invocación real en TextEdit.

## Fase 1 — Anthropic y keys en el llavero (ticket 07)

Las keys viven en el llavero de macOS como generic password, service `zapdos`, account `<provider.id>`:

```sh
target/debug/zapdos-spike key anthropic   # pide la key sin eco y la guarda
# equivalente: security add-generic-password -U -s zapdos -a anthropic -w
```

Proveedor Anthropic en `commands.toml` (`base_url` incluye `/v1`, como en `openai_compat`):

```toml
[[provider]]
id = "anthropic"
kind = "anthropic"
base_url = "https://api.anthropic.com/v1"

[[command]]
id = "corregir"
title = "Corregir ortografía"
provider = "anthropic"
model = "claude-haiku-5-5"
system = "Corrige la ortografía y la gramática. Responde solo con el texto corregido."
prompt = "{{input}}"
```

Si el proveedor requiere key y no está en el llavero, el spike sale con código 2 y un mensaje que indica cómo guardarla, sin llamar a la red.

La primera lectura de la key por un binario nuevo (cada `cargo build` lo cambia) abre el diálogo del llavero de macOS: pulsa «Permitir siempre». Mientras el diálogo esté abierto, la llamada queda bloqueada.

Prueba real (manual, gasta tokens, nunca en CI): una petición corta a Anthropic (`claude-haiku-5-5`) y otra a OpenAI (`gpt-4o-mini`) a través de los adapters, con las keys del llavero:

```sh
cargo test -p zapdos-core --test e2e_real -- --ignored
```

Fixtures: `crates/zapdos-core/fixtures/anthropic.sse` es un stream real grabado con `curl` (id del mensaje saneado a `msg_01FIXTURE`); `anthropic-error.sse` está escrito a mano según la documentación, porque un error a mitad de stream no se puede provocar.
