## Agent skills

### Issue tracker

Issues y specs viven como markdown local en `.scratch/<feature>/`. See `docs/agents/issue-tracker.md`.

### Triage labels

Vocabulario por defecto (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`), registrado como línea `Status:`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: un `GLOSSARY.md` + `docs/adr/` en la raíz. See `docs/agents/domain.md`.

### Diseño de la UI

Antes de crear o cambiar cualquier vista, menú, control o color de `app/ui`, lee `docs/agents/design-system.md` (estética Raycast en acrílico, componentes reutilizables y teclado).

### Pruebas

- **En cada entrega, el suite liviano:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `pnpm --dir app/ui test` y `pnpm --dir app/ui build`. Es toda la comprobación local; el usuario prueba la app y reporta lo que falle.
- **Los e2e (`scripts/e2e-*.sh`, controlan el sistema), a discreción:** solo si la complejidad del cambio lo amerita, y acotados a lo que ese cambio agrega (un grupo o un caso, lista en `TESTING.md`). Son desechables: el caso escrito para comprobar el cambio puede borrarse después. Siempre bajo el candado `/usr/bin/lockf -k /private/tmp/zapdos-e2e.lock <script>` (comparten app, bundle id y teclado). Verde = el script sale con 0 y `target/<e2e>/resultado.md` no tiene ❌.
