# 04: Ajustes «IA» y acceso desde el launcher

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** la sección «Proveedores» de Ajustes pasa a llamarse «IA» y tiene:
- un campo para la key de Anthropic: pegarla con ⌘V, guardarla en el llavero, borrarla;
- el selector del modelo predeterminado, que escribe `default_model` en el toml.

Al guardar la key, Zapdos la comprueba con `GET /v1/models` y muestra «Key válida», «Key inválida (401)» o «No se pudo comprobar (sin red)»; en este último caso la guarda igual. La key nunca llega al WebView ni se muestra después de guardarla.

Se llega a Ajustes desde la fila «Ajustes» del launcher, con ⌘, mientras el launcher está abierto y desde el icono de estado. Si se ejecuta un comando sin key, el resultado dice «Configura tu key de Anthropic» y Enter abre Ajustes en «IA».

Se verifica de punta a punta que el atajo del launcher se cambia en Ajustes → Atajos y funciona al momento.

**Blocked by:** 01

**Status:** resolved

- [x] Validación de la key en el adapter Anthropic contra un servidor HTTP local: 200 → válida, 401 → inválida, sin conexión → no comprobada. La key no aparece en errores ni en el log.
- [x] `e2e-icono.sh`:
  - guardar la key por gancho de depuración no expone la key al WebView;
  - cambiar el modelo predeterminado actualiza el toml conservando sus comentarios;
  - la fila «Ajustes» y ⌘, abren Ajustes.
- [x] e2e: un comando sin key muestra el aviso, y Enter abre Ajustes en «IA».
- [x] e2e: cambiar el atajo del launcher por gancho y abrirlo con el nuevo atajo; el anterior deja de responder.

## Comments

- 2026-11-07 (implementer): `cargo build`, `clippy -D warnings`, `fmt --check`, `cargo test` (120 ok), `pnpm build`, `pnpm test` (13 ok), bundle debug y firma «Zapdos Dev»: en verde, también en cada commit intermedio (clippy). E2E con el candado compartido: `e2e-icono.sh` 72 ✅ / 0 ❌; `e2e-fase2.sh` 17 ✅ / 0 ❌ en `817c72f` (el launcher con escritura sigue ⏭️ manual, como antes; llama a la API real por diseño y este ticket no le añade casos). El merge de `spec/zapdos-comandos` no trae nada nuevo: sigue en `1c6ef91`. Desviaciones: (1) «Probar» desaparece: lo sustituye la comprobación al guardar. La key se comprueba antes de guardarla, y solo una inválida (401) no llega al llavero. Un timeout, un 5xx o un 429 dan «No se pudo comprobar (…)» y se guarda igual, como sin red. (2) Las teclas de System Events no llegan al campo del launcher. Por eso ⌘, y la fila «Ajustes» se prueban con un gancho de depuración nuevo, `--launcher-key=<tecla>`, que entra por el mismo manejador que el teclado. Enter sobre el aviso sin key sí se prueba con una tecla real de System Events, porque la vista de resultado escucha en `window`. El cambio de atajo también se prueba con teclas reales: antes del cambio ⌥Space abre el launcher; después, ⌃⌥J lo abre y ⌥Space ya no. `save_default_model` es `async`, porque rearmar los atajos necesita el hilo principal libre. (3) Sin key, la app usa un proveedor que falla con `NO_KEY` sin tocar la red. El aviso sale por el camino normal de `LlmFailed` en la vista de resultado y deja de ser una notificación. Así no hace falta tocar `pick_and_run` (zona del ticket 02). (4) La fila «Ajustes» se genera en `Picker::rows` con el fuzzy de core (`fixed_row_matches`) y va al final. (5) Pegar la key real con ⌘V en el panel queda como verificación manual (TESTING.md). (6) La worktree está en `zapdos/zapdos-t04`, no en `../zapdos-t04`. (7) Los ganchos `save_key:<key>` y `delete_key` ya no llevan account. Una orden desconocida solo registra su nombre, para no escribir una key en el log.

2026-11-07 (merge 944ca6a con el 02): cargo test 125, pnpm test 13, e2e-icono 72/72, e2e-fase2 27/27 (p95 7,6/5,3/5,7 ms).
