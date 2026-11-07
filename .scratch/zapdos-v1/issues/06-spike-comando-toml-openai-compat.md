# 06: Spike ejecuta un comando de `commands.toml` con `openai_compat`

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el usuario define un comando en `commands.toml` con un proveedor compatible con OpenAI (p. ej. Ollama local con `requires_key = false`). Al pulsar el atajo del spike sobre una selección, la entrada se resuelve según las fuentes del comando, se renderiza la plantilla, se llama al LLM con streaming (los deltas se ven en la terminal) y al terminar se pega el resultado. Aquí nace la **Invocación** en `core`: captura → prompt → LLM → acción, conducida solo por puertos.

**Blocked by:** 05

**Status:** ready-for-agent

- [x] `commands.toml` se carga y se valida con errores legibles que indican la línea (proveedores, comandos, `[launcher]`, `[tray]`)
- [x] `{{input}}` resuelve a la primera fuente no vacía y `{{selection}}`, `{{clipboard}}` y `{{argument}}` son explícitas; sin entrada se avisa y no se llama al LLM
- [x] El adapter `openai_compat` hace `POST {base_url}/chat/completions` con `stream: true` y parsea el SSE hasta `[DONE]` sin asumir campos opcionales
- [ ] Con Ollama, el spike reemplaza una selección de TextEdit por la respuesta del modelo
- [x] Tests: config desde string (válida e inválida), render de plantillas, parseo SSE desde fixtures grabados y la Invocación con fakes (selección vacía → clipboard; sin entrada → no se llama al LLM). Fixtures SSE escritos a mano según el formato documentado de Ollama/OpenAI; regrabar `ollama.sse` con `curl -N` contra Ollama real
