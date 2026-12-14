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

## Instalar y actualizar en este Mac

Sal de la versión instalada desde el icono de estado y ejecuta desde la raíz del proyecto

```sh
make install
open /Applications/Zapdos.app
```

El instalador prepara la UI, compila en modo de producción y verifica la firma «Zapdos Dev» antes de reemplazar la aplicación. Si falla el traslado de la nueva versión, intenta restaurar la anterior. Requiere acceso de escritura a `/Applications`. No borra otras copias ni toca los datos del usuario. Si el inicio automático ya estaba configurado con el LaunchAgent de Zapdos, actualiza su ruta.

La versión de producción abierta desde otra carpeta redirige a la instalación oficial o, si falta, muestra instrucciones. Sin canal configurado, repite `make install` con el código nuevo para actualizar. La firma es local y el instalador no publica binarios.

## Actualizaciones

Las versiones publicadas con `make release` y las instaladas con `make install REPO=PROPIETARIO/REPOSITORIO` incorporan el canal de actualizaciones y la clave pública del proyecto. Consulta [la preparación del canal](docs/infrastructure/releases.md) antes de la primera instalación. Las compilaciones de depuración y `make install` sin repositorio no comprueban versiones.

En **Ajustes → Acerca de** puedes buscar actualizaciones, desactivar la comprobación automática o elegir la descarga manual. El icono de estado ofrece la acción disponible. Por defecto, Zapdos comprueba la versión a los 30 segundos de abrirse y cada seis horas. Si hay un error, vuelve a intentarlo en 15 minutos.

La descarga se verifica en Rust y permanece en memoria hasta su instalación. Al salir antes de instalar, se volverá a descargar en una comprobación posterior. El reinicio automático espera cinco minutos sin actividad en Zapdos y todas sus ventanas ocultas. Incluso al pulsar «Actualizar y reiniciar», una Invocación viva, un Resultado pendiente, un Chat vigente o cambios sin guardar aplazan el reinicio.

## Distribución

Usa `make release-check` para ensayar el empaquetado en este Mac. Consulta [la guía de publicación](docs/infrastructure/releases.md) para configurar la firma de actualizaciones y publicar con `make release`.

## Desarrollo

```sh
pnpm --dir app/ui install
make dev
```

Con recarga en caliente, Zapdos Dev usa `com.voltaire405.zapdos.dev`, otra carpeta en Application Support y la cuenta `anthropic-dev` del llavero. Puede convivir con la instalación. El launcher empieza con ⌃⌥Espacio y Zapdos Notes con ⌃⌥⌘N. Si ya asignaste alguno de esos atajos en producción, cambia el de desarrollo desde Ajustes.

### Compilar para pruebas

El paquete de depuración de los E2E conserva la identidad de producción. Cierra antes la versión instalada. Para generar el paquete con la UI embebida y firmarlo

```sh
(cd app && ui/node_modules/.bin/tauri build --debug --bundles app)
codesign --force --deep --sign "Zapdos Dev" target/debug/bundle/macos/Zapdos.app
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

Comprobaciones de Rust y de la UI

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
pnpm --dir app/ui test
pnpm --dir app/ui build   # tsc --noEmit + vite build
```

Para probar el actualizador en una carpeta temporal, ejecuta `make release-check`. Consulta la [guía de distribución](docs/infrastructure/releases.md).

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

## Licencia

Zapdos se distribuye bajo la [licencia MIT](LICENSE). © 2026 Micromegasoft.
