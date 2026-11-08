## Agent skills

### Issue tracker

Issues y specs viven como markdown local en `.scratch/<feature>/`. See `docs/agents/issue-tracker.md`.

### Triage labels

Vocabulario por defecto (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`), registrado como línea `Status:`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: un `GLOSSARY.md` + `docs/adr/` en la raíz. See `docs/agents/domain.md`.

### Pruebas

Cada nivel, en su momento; los e2e siempre bajo el candado `/usr/bin/lockf -k /private/tmp/zapdos-e2e.lock <script>` (comparten app, bundle id y teclado):

- **Tras cada commit:** `cargo test`, `pnpm --dir app/ui test` y `pnpm --dir app/ui build`.
- **Al cerrar un ticket:** una vez, `./scripts/e2e-fase2.sh <grupo…>` con los grupos que toca (lista en `TESTING.md` y en la cabecera del script).
- **Antes de fusionar a la rama de integración:** una vez, la suite completa: `./scripts/e2e-fase2.sh` y `./scripts/e2e-icono.sh`.
- **Al tocar la apertura del launcher o el panel:** además, `./scripts/e2e-latencia.sh`.

Verde = el script sale con 0 y `target/<e2e>/resultado.md` no tiene ❌.
