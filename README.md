# Zapdos

Utilidad residente de escritorio que ejecuta comandos de IA sobre el texto capturado de la app activa y deja el resultado listo para pegarlo donde estaba el usuario. Los comandos se definen en `commands.toml`. Vocabulario en [`GLOSSARY.md`](GLOSSARY.md), decisiones en [`docs/adr/`](docs/adr/).

## Requisitos

macOS, Rust (edición 2024; probado con 1.96) y `pnpm` (la UI de `app/ui` es React + Vite).

## Firma (una vez por Mac)

macOS asocia el permiso de Accesibilidad a la firma del binario. Firmar cada compilación con la misma identidad, un certificado auto-firmado llamado **«Zapdos Dev»**, hace que el permiso sobreviva a las recompilaciones. No se notariza.

```sh
./scripts/setup-firma-macos.sh     # idempotente; solo pide tu contraseña del Mac
security find-identity -v -p codesigning   # debe incluir "Zapdos Dev"
```

## Compilar

`cargo build` a secas compila la app en modo desarrollo (carga `devUrl`). El `.app` con la UI embebida sale del CLI de Tauri; fírmalo tras cada compilación:

```sh
pnpm --dir app/ui install
(cd app && ui/node_modules/.bin/tauri build --debug --bundles app)
codesign --force --deep --sign "Zapdos Dev" target/debug/bundle/macos/Zapdos.app
```

### Build de producción

Es el mismo comando sin `--debug`; el `.app` sale en `target/release/` y se firma igual:

```sh
pnpm --dir app/ui install
(cd app && ui/node_modules/.bin/tauri build --bundles app)
codesign --force --deep --sign "Zapdos Dev" target/release/bundle/macos/Zapdos.app
```

Diferencias con la build `--debug` (las de la tabla son solo de depuración y se quitan en release):

| | `--debug` (e2e, desarrollo) | Producción |
| --- | --- | --- |
| Ruta del `.app` | `target/debug/bundle/macos/` | `target/release/bundle/macos/` |
| Ganchos de línea de comandos (`--icono=`, `--settings=`, `--hotkey=`, `--editor=`, `--launcher-key=`…) | activos | ignorados |
| Variables de entorno de prueba (`ZAPDOS_CONFIG`, `ZAPDOS_TEST_KEYS_DIR`, `ZAPDOS_KEY_ACCOUNT`…) | se leen | se ignoran: `commands.toml` siempre en `~/Library/Application Support/com.voltaire405.zapdos/` y la key en el Llavero real |
| Eventos `debug://` de la UI y trazas `zapdos: …` en stderr | activos | ausentes |
| Compilación | sin optimizar | optimizada (`cargo build --release` por debajo) y más lenta de compilar |

## Probar

Lo mismo que corre el CI, más la UI:

```sh
cargo clippy --all-targets -- -D warnings
cargo test
pnpm --dir app/ui test
pnpm --dir app/ui build   # tsc --noEmit + vite build
```

Los E2E y las pruebas manuales están en [`TESTING.md`](TESTING.md).

## Ejecutar

`commands.toml` se lee de `~/Library/Application Support/com.voltaire405.zapdos/commands.toml`. En depuración, `ZAPDOS_CONFIG` da otra ruta:

```sh
open --env ZAPDOS_CONFIG=$PWD/commands.toml target/debug/bundle/macos/Zapdos.app
```

Permisos, una sola vez:

- **Accesibilidad:** System Settings → Privacy & Security → Accessibility → activa «Zapdos». `codesign` puede preguntar si usa la clave: elige **Always Allow**.
- **Llavero:** la key de Anthropic vive en él (service `zapdos`, account `anthropic`) y se guarda desde Ajustes. Cada compilación cambia el cdhash del binario, así que la primera lectura de cada key vuelve a mostrar el diálogo: elige **Always Allow**.

## Limitaciones

- **Solo macOS en esta entrega.** El código de Windows (área de notificación, UIA, SendInput) queda para una fase posterior; en otros sistemas el binario solo avisa y termina.
- **El icono puede quedar oculto bajo el notch.** Con la barra de menús llena, macOS esconde sin avisar los iconos que no caben. Libera espacio o abre Zapdos con el atajo del launcher.
- **Escribir en el launcher no se puede automatizar con System Events.** Las pruebas sin teclado usan los ganchos de depuración (`--icono=`, `--settings=`, `--hotkey=`).
