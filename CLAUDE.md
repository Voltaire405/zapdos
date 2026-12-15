Comentarios, docs, textos de la UI y logs van en español; los identificadores del código, en inglés. Los mensajes de commit siguen Conventional Commits en inglés.

# Comandos

- Instalar la UI: `pnpm --dir app/ui install`
- Suite ligera (la de cada entrega; es toda la comprobación local, el usuario prueba la app y reporta lo que falle): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `pnpm --dir app/ui test`, `pnpm --dir app/ui build`
- Un test de Rust: `cargo test -p zapdos-core <filtro>`. Un archivo de la UI: `node --test app/ui/src/keys.test.ts`
- `cargo test -p zapdos-core --test e2e_real -- --ignored` llama a Anthropic con la key del llavero y gasta tokens; nunca en CI.
- Desarrollo con recarga en caliente: `make dev` (cierra antes el Zapdos instalado: es instancia única). `target/debug/zapdos --icono=launcher` abre el launcher en la instancia en marcha y `screencapture -x <png>` lo fotografía.
- `.app` firmado: `(cd app && ui/node_modules/.bin/tauri build --debug --bundles app)` y después `codesign --force --deep --sign "Zapdos Dev" target/debug/bundle/macos/Zapdos.app`. Sin la firma «Zapdos Dev» (`./scripts/setup-firma-macos.sh`, una vez) el permiso de Accesibilidad se pierde en cada recompilación.

# E2E

Solo si la complejidad del cambio lo amerita, y acotados a lo que ese cambio agrega (casos en `TESTING.md`); el caso escrito para comprobar el cambio puede borrarse después. Siempre bajo `/usr/bin/lockf -k /private/tmp/zapdos-e2e.lock <script>`, porque comparten app, bundle id y teclado. Verde = el script sale con 0 y `target/<e2e>/resultado.md` no tiene ❌.

# Convenciones

- Keys y HTTP viven solo en Rust: el WebView nunca los recibe ni los hace.
- Las variables de entorno de prueba (`ZAPDOS_CONFIG`, `ZAPDOS_ANTHROPIC_URL`…) y los ganchos `--icono=`, `--settings=`… solo existen en depuración: léelas con `zapdos_core::debug_env`, que en release devuelve `None`. Los logs nunca llevan textos del usuario ni keys.
- Antes de tocar un área, lee sus ADR en `docs/adr/` y avisa si el cambio contradice alguno. Usa el vocabulario de `GLOSSARY.md`.
- Antes de crear o cambiar una vista, menú, control o color de `app/ui`, lee `docs/agents/design-system.md`.

# Gotchas

- `tauri dev` no aplica el CSP de `app/src-tauri/tauri.conf.json`: un tipo de recurso nuevo (`data:`, `blob:`, fuentes) se comprueba en el bundle con `SKIP_BUILD=1 ./scripts/capturas.sh`.
- El llavero vuelve a pedir permiso tras cada recompilación de Rust (cambia el cdhash); elige «Always Allow».

# User stories

Las historias de usuario (HU) de `docs/historias/` son la fuente de la verdad de cómo debe comportarse el sistema: specs, tickets, código y tests responden a ellas, las citan y nunca las repiten. Solo cambian mediante la skill `elicitar-historias`, donde el usuario aprueba cada cambio; las demás skills la llaman cuando falta una HU o hay un HU gap. Ver `docs/agents/user-stories.md`.
