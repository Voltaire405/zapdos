# 07: Adapter Anthropic y keys en el llavero

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el usuario usa comandos con `kind = "anthropic"`. La API key se guarda y se lee del Keychain (crate `keyring`). El spike ofrece un subcomando para guardarla. Ninguna key aparece en logs, en el TOML ni en la salida.

**Blocked by:** 06

**Status:** resolved

- [x] El adapter hace `POST /v1/messages` con `stream: true`, `x-api-key` y `anthropic-version`, y envía `system` como campo de nivel superior
- [x] Parsea `content_block_delta` → texto, `message_stop` → fin y `error` → error mapeado
- [x] Con una key válida en el llavero, el spike reemplaza una selección con la respuesta de un modelo Claude (manual, TESTING.md; el adapter ya respondió contra la API real)
- [x] Un proveedor que requiere key y no la tiene falla con un mensaje claro, sin llamar a la red
- [x] Tests de parseo con fixtures SSE grabados de Anthropic (texto, fin y error)

## Comments

2026-11-07: e2e real con `./scripts/e2e-fase1.sh anthropic` (claude-haiku-5-5): TextEdit «hola zapdos» → «HOLA ZAPDOS», llm 851 ms, clipboard idéntico. Defecto corregido: anthropic exigía base_url (60be3ac). `temperature` está obsoleto en claude-haiku-5-5 (la API devuelve 400).
