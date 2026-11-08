# 01: Registro de modelos y esquema nuevo de comandos

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** este ticket prepara el código (prefactor) para los demás. Zapdos ofrece solo los modelos de su registro fijo, embebido en la app: Claude Opus 5.5, Sonnet 5.5 y Haiku 5.5. Cada modelo declara los esfuerzos de razonamiento que admite (`low`/`medium`/`high`) y si acepta temperatura; ninguno la acepta.

Un comando de `commands.toml` declara:
- `id`, `title` y `prompt` con marcadores `{selection}` y/o `{clipboard}`;
- `model` (opcional: sin él usa el modelo predeterminado) y `effort` (opcional);
- `output`, `hotkey` y `keywords`.

`[[provider]]`, `input`, `provider`, `temperature`, `system` y `{{input}}` dejan de existir. Un archivo con la sintaxis v1 da un error que dice qué cambiar, con su línea.

Al ejecutar un comando por su atajo, Zapdos lee solo lo que piden sus marcadores. Si un marcador queda vacío, avisa («No hay texto seleccionado» / «El clipboard no tiene texto») y no llama al proveedor.

El adapter de Anthropic envía `output_config.effort` solo cuando el comando lo fija y nunca envía `temperature`. El adapter compatible con OpenAI queda sin uso (ADR-0004).

El `commands.toml` que se crea en el primer arranque trae:
- `default_model = "claude-haiku-5-5"`;
- los comandos «Mejorar redacción», «Explicar de forma simple» y «Traducir al inglés», todos sobre `{selection}`.

Ver ADR-0003 y ADR-0004. Seams: `config` y el motor de invocación de core con puertos falsos.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [x] El registro lista los tres modelos con sus opciones. Un `model` o un `effort` que no admite el registro es un error de carga con su línea.
- [x] Un toml con `input`, `{{input}}` o `[[provider]]` da un error que nombra la sustitución.
- [x] Tests con puertos falsos:
  - un comando con `{clipboard}` no lee la selección;
  - uno con `{selection}` no toca el clipboard, salvo para el respaldo de la copia simulada;
  - un marcador vacío avisa y no hay llamada al proveedor.
- [x] Cuerpo de la petición a Anthropic: con `effort` lleva `output_config.effort`; sin él no lo lleva; nunca lleva `temperature`.
- [x] El archivo sembrado carga sin errores y trae los tres ejemplos y el modelo predeterminado. `seed` sigue sin pisar un archivo existente.
- [ ] Los ejemplos, la spike CLI, los e2e y la documentación usan el esquema nuevo. `e2e-fase1.sh` (Anthropic), `e2e-fase2.sh` y `e2e-icono.sh` siguen en verde.

## Comments

- 2026-11-07 (implementer): `cargo build`, `clippy -D warnings`, `fmt --check`, `cargo test` (116 ok), `pnpm build`, `pnpm test` (12 ok), bundle debug y firma «Zapdos Dev»: en verde. E2E: `e2e-icono.sh` 60 ✅ / 0 ❌; `e2e-fase2.sh` 17 ✅ / 0 ❌ (el launcher con escritura sigue ⏭️ manual, como antes). `e2e-fase1.sh anthropic`: 2 ❌ por TCC: el binario `zapdos-spike` en la ruta de esta worktree no tiene Accesibilidad (el log dice «falta el permiso de Accesibilidad»), así que la captura da `Empty(Selection)`. No es del código: la misma Invocación pasa en `e2e-fase2` con Zapdos.app. Hay que concederle el permiso y volver a ejecutarlo; por eso el último criterio sigue sin marcar. Desviaciones: (1) el registro es una `const` de Rust y no un toml embebido: mismo efecto y sin parser. (2) `{argument}` sin nombre se mapea al argumento único del launcher, que existía en la v1; el ticket 03 lo amplía a argumentos con nombre. (3) El launcher sigue leyendo selección y clipboard al abrir; el ticket 02 lo cambia. (4) Ganchos de depuración nuevos: `ZAPDOS_ANTHROPIC_URL` (base de la API) y `ZAPDOS_KEY_ACCOUNT` (account del llavero), para que los e2e de Ajustes nunca toquen la key real. (5) Ajustes muestra una sola fila de Anthropic hasta el ticket 04. (6) El ejemplo «Explicar de forma simple» usa `output = "copy"`.
