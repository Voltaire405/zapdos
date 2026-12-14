# Pruebas manuales y guiadas

## Actualizaciones en macOS

`make release-check` incluye una prueba aislada del actualizador. Para repetir solo la descarga, verificación e instalación en una carpeta temporal después de instalar la UI

```sh
/usr/bin/lockf -k /private/tmp/zapdos-e2e.lock cargo test -p zapdos --test updates -- --ignored
```

El servidor escucha en la interfaz local. La prueba usa el plugin real con una clave desechable. Rechaza versiones manipuladas, paquetes alterados y versiones anteriores. No abre la aplicación instalada ni usa el llavero.

Para comprobar el reinicio con un canal real, instala una versión anterior que ya incluya el canal y publica una posterior como describe la [guía de distribución](docs/releases.md).

1. Desactiva la instalación automática en Ajustes → Acerca de y busca una actualización desde el icono de estado. Debe ofrecer descargarla.
2. Descárgala y deja un Resultado pendiente. Intenta reiniciar desde el menú y comprueba que puedes recuperar el resultado.
3. Tras descartar el resultado y terminar el Chat, activa la instalación automática y oculta las ventanas. Pasados cinco minutos sin actividad, comprueba la nueva versión, la presencia de un único icono, los atajos y el acceso al llavero y a Accesibilidad.
4. Comprueba que no se ofrecen versiones anteriores. Una compilación sin canal debe indicarlo en Ajustes sin hacer peticiones.

## Desarrollo con recarga en caliente

Para iterar sobre la UI sin recompilar: cierra el Zapdos instalado (instancia única) y arranca

```sh
make dev   # = cd app && ui/node_modules/.bin/tauri dev
```

Levanta Vite en `localhost:5173` y la app de depuración (`target/debug/zapdos`) cargando la UI desde él.

- **`app/ui` (React, CSS):** se aplica en caliente en ~2 s, sin recargar la ventana: el launcher sigue abierto con su estado. Si un componente no admite recarga en caliente, Vite recarga la página.
- **Rust (`app/src-tauri`, `crates/`):** `tauri dev` recompila y reinicia la app.
- **`tauri.conf.json`:** `tauri dev` lo detecta, recompila y reinicia solo.

**El CSP no se aplica en desarrollo:** la UI la sirve Vite, y un recurso que el `csp` de `tauri.conf.json` bloquea (como las imágenes `data:` sin `img-src … data:`) se ve en `tauri dev` y falla en el `.app`. Un cambio que añade un tipo de recurso se comprueba en el bundle (`capturas.sh`).

Para ver un cambio sin teclado, con la instancia de desarrollo en marcha: `target/debug/zapdos --icono=launcher` abre el launcher (y `--icono=settings`, Ajustes) y `screencapture -x <png>` lo fotografía. `pgrep -xl zapdos` muestra si ya hay una instancia de desarrollo; si la hay, edita y mira, sin compilar ni relanzar.

El permiso de Accesibilidad y la key del llavero valen para la instancia de desarrollo; el llavero vuelve a preguntar tras cada recompilación de Rust, no al recargar la UI.

## Historial del portapapeles

`cargo test -p zapdos-core clipboard` cubre la clasificación (texto, enlace, correo, imagen, archivo), lo que se salta (tipos secretos o temporales), la deduplicación, la caducidad (7 días, 500, salvo fijadas) y el formato en disco; `pnpm --dir app/ui test` (`clipboardState.test.ts`), el filtro, las secciones, la información y que cada atajo anunciado tenga su acción. Pegar una entrada (o su texto plano) lo cubre `cargo test -p zapdos-core paste`, el mismo módulo que pega el resultado de una Invocación: se queda en el clipboard, sin marca transitoria en el texto plano, protegido sin tocar nada y, si la ventana no suelta el teclado o siguen pulsados los modificadores, solo copia.

En la app (instancia de desarrollo; usa la carpeta `clipboard/` real, así que guarda antes tu clipboard con `pbpaste`), con `--launcher-key` (que llega a la vista visible):

1. `printf 'hola' | pbcopy`: el log dice `portapapeles entrada=… tipo=Text`, sin el texto.
2. `--icono=launcher`, `ArrowDown` hasta `zapdos:portapapeles` (orden en `launcher filas=`) y `Enter`: la vista del historial.
3. Con TextEdit como destino, `Enter` pega la entrada y queda en el clipboard sin entrada nueva; `Meta+Enter` solo copia; `Shift+Enter` pega el texto plano y sube la misma entrada; `Meta+y` abre Quick Look (`pgrep qlmanage`); `Meta+.` fija; `Control+Shift+X` + `Enter` borra todo menos las fijadas.

Manual: copiar en 1Password (no debe aparecer), copiar archivos en Finder (tipo Archivo con su ruta), una imagen TIFF (Vista previa) y la imagen en el bundle (`capturas.sh`), porque `tauri dev` no aplica el `img-src … blob:` del CSP.

## Fase 0 — gate del spike en macOS (ticket 05)

Requisitos: la firma «Zapdos Dev» (`./scripts/setup-firma-macos.sh`), el permiso de Accesibilidad concedido al spike y, para la terminal que ejecuta el script, el permiso de Accesibilidad y de Automatización (System Events, TextEdit, Script Editor, Chrome, VS Code).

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

El spike recibe la ruta de `commands.toml` y, opcionalmente, el id del comando (por defecto, el primero). Sin argumentos sigue en el modo de la Fase 0 (mayúsculas), que es el que usa `gate-fase0.sh`. Lee la key de Anthropic del llavero (ticket 07, ver abajo).

Esquema de `commands.toml` (ADR-0003 y ADR-0004). Los modelos salen del registro de modelos (`claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-5-5`), todos servidos por Anthropic:

```toml
default_model = "claude-haiku-5-5"   # opcional; sin él, Haiku 5.5

[launcher]
hotkey = "Alt+Space"

[tray]
visible = true

[[command]]
id = "corregir"
title = "Corregir ortografía"
model = "claude-sonnet-5-5"   # opcional; sin él, el modelo predeterminado
effort = "low"                # opcional: low, medium o high; sin él no se envía
output = "paste"
prompt = """Corrige la ortografía y la gramática. Responde solo con el texto corregido.

{selection}"""
```

El prompt usa marcadores: `{selection}` (la selección del destino), `{clipboard}` (el texto del clipboard; si lo copiado es una imagen, va adjunta al prompt, reducida a 2576 px de lado largo y 3,75 MP, en JPEG o PNG según cuál pese menos, y sigue en los turnos siguientes) y `{argument name="…"}` (lo que se escribe en el campo con ese nombre del launcher; admite `default="…"` como en Raycast; `{argument}` sin nombre se llama «argumento»). Un argumento vacío sin `default` impide ejecutar. Un comando con argumentos lanzado por su atajo abre el launcher con él resaltado y el foco en su primer campo. Otros marcadores entre llaves (`{snippet}`, `{browser-tab}`) quedan como texto literal. Al ejecutar el comando por su atajo solo se lee lo que piden sus marcadores; si uno queda vacío, el launcher se reabre con una píldora roja («No se pudo ejecutar X» y el motivo: «No hay texto seleccionado» / «El clipboard no tiene texto ni imagen») y no se llama al proveedor. Un prompt sin marcadores se envía tal cual. La sintaxis v1 (`[[provider]]`, `input`, `provider`, `temperature`, `system`, `{{input}}`) da un error con su línea que dice qué cambiar. Nunca se envía `temperature`: los modelos del registro la rechazan.

```sh
cargo build && codesign --force --sign "Zapdos Dev" target/debug/zapdos-spike
target/debug/zapdos-spike commands.toml corregir
```

Selecciona texto en TextEdit y pulsa ⌃⌥U: los deltas salen en la terminal y, al terminar, la respuesta reemplaza la selección y el clipboard se restaura. La línea del log añade `marcadores=` y `llm_ms=`. Con un marcador vacío el resultado es `Empty(<marcador>)` y no se llama al LLM. Un error de configuración se informa con su línea y el spike sale con código 2.

Verificación automática sin red: `cargo test -p zapdos-core` incluye una Invocación de extremo a extremo contra un servidor Anthropic falso en `127.0.0.1` (fixtures SSE en `crates/zapdos-core/fixtures/`), con y sin `effort`. El adapter compatible con OpenAI sigue en el código, sin uso (ADR-0004).

## Fase 1 — Anthropic y keys en el llavero (ticket 07)

Las keys viven en el llavero de macOS como generic password, service `zapdos`, account `anthropic`:

```sh
target/debug/zapdos-spike key anthropic   # pide la key sin eco y la guarda
# equivalente: security add-generic-password -U -s zapdos -a anthropic -w
```

Si la key no está en el llavero, el spike sale con código 2 y un mensaje que indica cómo guardarla, sin llamar a la red.

La primera lectura de la key por un binario nuevo (cada `cargo build` lo cambia) abre el diálogo del llavero de macOS: pulsa «Permitir siempre». Mientras el diálogo esté abierto, la llamada queda bloqueada.

Prueba real (manual, gasta tokens, nunca en CI): una petición corta a Anthropic (`claude-haiku-5-5`, `effort = "low"`) a través del adapter, con la key del llavero:

```sh
cargo test -p zapdos-core --test e2e_real -- --ignored
```

Fixtures: `crates/zapdos-core/fixtures/anthropic.sse` es un stream real grabado con `curl` (id del mensaje saneado a `msg_01FIXTURE`); `anthropic-error.sse` está escrito a mano según la documentación, porque un error a mitad de stream no se puede provocar.

## Fase 1 — Invocación robusta (ticket 08)

Con el spike en modo comando (`target/debug/zapdos-spike commands.toml <id>`):

- **Cancelar:** pulsa ⌃⌥U otra vez mientras salen los deltas. El log muestra `cancelando…` y `resultado=Cancelled`; no se pega nada y el clipboard queda como estaba. La Invocación corre en un hilo aparte para que el atajo siga llegando. El stream se corta al recibir el siguiente trozo (como mucho, el timeout de inactividad).
- **Errores:** el resultado es `LlmFailed("…")` con un mensaje corto y el código: `key inválida (401)`, `rate limit (429)`, `proveedor caído (5xx)`, `tiempo agotado`, `sin conexión` u `HTTP <código>` en otro caso. Un evento de error dentro del stream muestra solo su `type` (`error del proveedor: api_error`). El cuerpo de la respuesta nunca llega al mensaje ni al log: el 401 de OpenAI repite parte de la key. Para ver `sin conexión`, desconecta la red y pulsa ⌃⌥U.
- **Post-proceso:** el resultado se pega sin espacios sobrantes. Con `strip_code_fence = true` en el comando, se quita un bloque ```` ``` ```` que envuelva toda la respuesta.

Timeouts: 10 s de conexión y 60 s de inactividad del stream (`llm::Timeouts`, configurables en Ajustes y en `llm::connect`). En reqwest blocking, el `timeout` del cliente vale para cada lectura, así que actúa como timeout de inactividad, no total.

Verificación automática (`cargo test -p zapdos-core`): mensajes por estado HTTP, conexión rechazada, timeout de inactividad (no total), cancelación del adapter contra un servidor falso en `127.0.0.1`, y en la Invocación con fakes: cancelación sin pegar, restauración del clipboard ante cualquier fallo, trim y `strip_code_fence`.

Manual: la cancelación con el atajo y el pegado desde el hilo aparte (los puertos de macOS fuera del hilo principal) en TextEdit con Ollama.

## Fase 2 — app Tauri: atajo de comando y vista de resultado (ticket 09)

Compilar la app (debug) y firmarla. `cargo build` a secas compila la app en modo desarrollo (carga `devUrl`); el `.app` con la UI embebida sale del CLI de Tauri:

```sh
pnpm --dir app/ui install
(cd app && ui/node_modules/.bin/tauri build --debug --bundles app)
codesign --force --deep --sign "Zapdos Dev" target/debug/bundle/macos/Zapdos.app
```

`commands.toml` se lee de `~/Library/Application Support/com.voltaire405.zapdos/commands.toml` (el `app_config_dir` de Tauri). Para pruebas, la variable `ZAPDOS_CONFIG` da otra ruta (solo en builds de depuración; la release lee siempre `app_config_dir`). Los atajos van en cada `[[command]]` (`hotkey = "Ctrl+Alt+U"`, sintaxis de `tauri-plugin-global-shortcut`); un atajo inválido se informa en el log y se omite.

```sh
open --env ZAPDOS_CONFIG=$PWD/commands.toml --stdout /tmp/zapdos.log --stderr /tmp/zapdos.log \
  target/debug/bundle/macos/Zapdos.app
```

E2E automático contra Anthropic (`claude-haiku-5-5`, sin `temperature`), conduciendo TextEdit:

```sh
./scripts/e2e-fase2.sh                     # todos los grupos
./scripts/e2e-fase2.sh importar exportar   # solo esos grupos
```

Grupos (se ejecutan en el orden del script, y cada uno funciona solo; un nombre desconocido aborta): `panel`, `arranque`, `pegar` (atajo de comando y vista de resultado), `launcher`, `argumentos`, `importar`, `exportar`, `editor` (crear, editar, duplicar, eliminar) y `recarga`. `panel` y `recarga` no necesitan key ni Accesibilidad; `--panel` y `--recarga` siguen valiendo. El script sale con código distinto de 0 si alguna fila tiene ❌.

Comprueba: activación Accessory (sin Dock ni ⌘Tab), instancia única, atajo → vista de resultado con foco → Return pega y el clipboard queda idéntico, `output = "copy"` → Return copia sin tocar el documento, y Esc durante el stream no pega nada y deja el clipboard idéntico. Ticket 11: ⌘K → Copiar respuesta copia sin tocar el documento; clic fuera durante el stream oculta la ventana, un atajo de comando en vuelo se ignora y el atajo del launcher reabre el resultado, que Return pega en Script Editor (la app activa al reabrir, con Automatización concedida); un comando con un resultado pendiente lo descarta. Resumen en `target/e2e2/resultado.md` y log de la app en `target/e2e2/app.log`.

«Con foco» significa que el panel es la ventana clave (ticket 17): la app al frente sigue siendo la de origen, y el script lo lee de la línea de depuración `zapdos: ventana key=true app_activa=false` del log. Sin teclas ni key (sirve desde una shell de agente): `./scripts/e2e-fase2.sh panel` abre y cierra el launcher con el hook `--icono=launcher` y comprueba `key=true`, que no se oculta por pérdida de foco y que TextEdit sigue al frente; después abre Ajustes (`--icono=settings`) y comprueba `zapdos: ajustes key=true`; la cierra como Esc/⌘W (`--settings=close`, que solo la oculta) y al reabrirla sigue siendo clave sin crear otra ventana.

Atajos locales frente a globales, también sin teclas: `./scripts/e2e-fase2.sh cede` añade en caliente un comando con ⌘E global (⌘E es local del launcher), abre el launcher y comprueba en el log que el global cede (`atajo Cmd+E de cede cede a la vista con foco`) y que vuelve a registrarse al ocultarse (`atajo Cmd+E → cede`). La tabla de atajos locales de cada vista es `local` en `app/src-tauri/src/hotkey.rs`.

Latencia de apertura del launcher (ticket 02), aparte porque abre el launcher 20 veces:

```sh
./scripts/e2e-latencia.sh            # SKIP_BUILD=1 reutiliza el .app compilado
```

Con TextEdit al frente, ⌃⌥K 20 veces: p95 de `launcher visible_ms` < 200 ms con la ventana visible y clave en las 20, y la misma tecla la cierra (toggle). Abrir el launcher no lee nada del destino, así que basta una app (p95 medidos el 2026-11-08: 5,7/5,2/5,8 ms con TextEdit/Chrome/VS Code). Córrelo al tocar la apertura del launcher o el panel. Resumen en `target/e2e-latencia/resultado.md`.

Pasos manuales, una sola vez:

- **Accesibilidad para Zapdos.app:** System Settings → Privacy & Security → Accessibility → activa «Zapdos». El script lo detecta y lo pide. Con la firma «Zapdos Dev» sobrevive a las recompilaciones.
- **Llavero:** la primera lectura de la key por Zapdos abre el diálogo del llavero: pulsa **Always Allow**.
- **Notificaciones:** la primera notificación («Resultado copiado al portapapeles») puede pedir permiso.

Manual (sin script): la vista sobre una app en pantalla completa y en el tercio superior del monitor del cursor, Chrome como destino y el aviso cuando el destino no recupera el foco (cubierto con fakes en `cargo test -p zapdos-core`). Del menú ⌘K, Retry y copiar la entrada solo están cubiertos con fakes.

## Fase 2 — icono de estado (ticket 12)

E2E automático, sin red ni teclado ni permisos:

```sh
./scripts/e2e-icono.sh            # SKIP_BUILD=1 reutiliza el .app compilado
```

En depuración, cada cambio del icono escribe en el log `zapdos: icono estado=… visible=… tooltip=«…» menu=…`, y `Zapdos.app/Contents/MacOS/zapdos --icono=<id>` pulsa un ítem del menú en la instancia en marcha (`pause`, `reload`, `recent:<id>`, `cancel`, `quit`…). El script comprueba: los iconos de estado (el rayo como template image, 18/36 px, un dibujo por estado), el icono en ≤ 1 s, el atajo real en tooltip y menú, pausar y reanudar los atajos, `attention` con «Error en commands.toml (línea N)» sin perder los atajos válidos, `[tray] visible = false` salvo en `attention`, un comando lanzado desde el menú (`running` → `idle` y en recientes), «Iniciar con la sesión» (crea y borra el LaunchAgent), los interruptores de Ajustes → General (`--settings=visible:<0|1>` escribe `[tray] visible` y respeta `attention`; `--settings=autostart:<0|1>` queda sincronizado con el menú) y Salir. Resumen en `target/e2e-icono/resultado.md`.

Los iconos se regeneran con `python3 scripts/iconos-estado.py` (Pillow), que también deja la lámina de revisión `target/capturas/iconos-estado.png` (los cuatro estados sobre una barra clara y otra oscura).

## Tema grafito (ticket 18)

`./scripts/capturas.sh` (SKIP_BUILD=1 reutiliza el .app) guarda en `target/capturas/` el launcher sobre un fondo claro y otro oscuro, la vista de resultado (proveedor local falso), Ajustes y el icono de estado en sus cuatro estados. Necesita permiso de Grabación de pantalla para la terminal y Accesibilidad para System Events. El contraste AA de la paleta lo comprueba `pnpm test` (`theme.test.ts`); `iconos-estado.py` termina comprobando tamaños, que son monocromos (template) y un dibujo por estado.

Manual (sin script):

- El icono en modo claro, oscuro y resaltado (menú abierto).
- Un reciente lanzado desde el menú pega en la app activa (requiere Accesibilidad y una key).
- Salir con un stream en vuelo deja el clipboard intacto: lanza `largo` de `e2e-fase2.sh`, pulsa Salir durante el stream y compara el clipboard.
- «Acerca de» y «Abrir commands.toml».

No corras este e2e a la vez que otro (`e2e-fase2.sh`, `e2e-latencia.sh`): comparten bundle id, instancia única y `pkill -x zapdos`. Con varios agentes, cada e2e va bajo `/usr/bin/lockf -k /private/tmp/zapdos-e2e.lock`.

## Fase 3 — endurecimiento: caché de estrategia, recarga en caliente y logs (ticket 15)

```sh
./scripts/e2e-fase2.sh recarga   # sin key, Accesibilidad ni teclas
```

Con la app en marcha, añade un `[[command]]` con atajo a `commands.toml` (aparece `atajo … → nuevo` y `configuración cargada` en ≤ 1 s), lo rompe (`commands.toml, línea N: …; se mantiene la configuración anterior`, evento `config://invalid` para el icono) y lo restaura. Después comprueba que el log rotativo `~/Library/Logs/com.voltaire405.zapdos/zapdos.log` existe y no contiene keys ni los textos del e2e. El e2e completo (`./scripts/e2e-fase2.sh`) también lo ejecuta, tras pegar y copiar, así que ahí se busca además el texto real capturado. El log rota a `zapdos.log.1` al pasar de 1 MiB (test en `zapdos-core`).

Caché de estrategia: cubierta con fakes (`cargo test -p zapdos-core estrategia`). Manual: selecciona texto en VS Code y lanza un comando dos veces; la segunda línea `app=com.microsoft.VSCode` no tiene etapa `ax:` y termina en `cache=copia_simulada`, con `captura_ms` menor.

## Fase 2 — Ajustes: IA, tiempos y permiso (tickets 13 y 04)

Ajustes se abre con ⌘, en el launcher, con su fila «Ajustes» o con «Ajustes…» en el menú del icono. Secciones: permiso de Accesibilidad, IA (key de Anthropic y modelo predeterminado), atajos (ticket 14), `commands.toml` con «Abrir en editor» y tiempos (restauración del clipboard, timeout de conexión y de inactividad). Los tiempos se guardan en `settings.json`, junto a `commands.toml`, y se aplican desde la siguiente Invocación, sin reiniciar. «Guardar» comprueba la key con `GET /v1/models` (no gasta tokens): «Key válida» la guarda, «Key inválida (401)» no, y «No se pudo comprobar (…)» (sin red, timeout, 5xx) la guarda igual. El modelo predeterminado se escribe en `default_model` de `commands.toml` conservando comentarios. Un comando sin key muestra «Configura tu key de Anthropic» y Enter abre Ajustes en IA.

El WebView manda la key para guardarla, pero solo recibe si existe (`has_key`), y saber si existe no lee el valor, así que no abre el diálogo del llavero.

Lo comprueba `./scripts/e2e-icono.sh`, que funciona desde el shell del agente:

- **Key:** con `ZAPDOS_KEY_ACCOUNT=e2e-fake` (la key real nunca se lee ni se pisa) y `ZAPDOS_ANTHROPIC_URL` apuntando a un servidor local, guarda keys FALSAS con `zapdos --settings=save_key:<key>`: la inválida (401) no llega al llavero, la válida sí, y sin servidor se guarda igual («sin red»). `--settings=delete_key` la borra. Los payloads que pide el WebView (`ajustes payload=…` en el log de depuración) pasan de `has_key:false` a `has_key:true` y ni ellos, ni los logs, ni el toml contienen la key. La entrada se borra al terminar.
- **Tiempos:** con un idle de 1 s guardado en caliente, guardar una key contra un servidor lento da «No se pudo comprobar (tiempo agotado)» en ~1 s.
- **Modelo:** `--settings=default_model:<id>` cambia solo el valor de `default_model` (conserva su comentario) y rechaza un id fuera del registro sin escribir.
- **Sin key:** un comando sin key muestra el aviso en la vista de resultado y Return (System Events) abre Ajustes en `sección=ia`.
- **Launcher:** ⌘, y ↓ + Return sobre la fila «Ajustes» abren Ajustes; tras cambiar el atajo del launcher a ⌃⌥J, ⌃⌥J lo abre y ⌥Space ya no.
- **Permiso:** en depuración, `ZAPDOS_AX_FILE` sustituye a `AXIsProcessTrusted` (`1` concedido, `0` revocado). Con `0`, el icono pasa a `attention` en ≤ 5 s (sondeo cada 2 s), y al arrancar con `0` se abre Ajustes en la sección Permisos. El botón abre *Privacidad y seguridad → Accesibilidad*.

Manual (sin script):

- Revocar de verdad el permiso de Zapdos en Ajustes del Sistema con la app abierta: el icono pasa a `attention` en ≤ 5 s.
- Pegar la key real con ⌘V en IA y guardarla: «Key válida».
- ⌘, y ↓/Return sobre la fila «Ajustes» con el teclado real (el e2e usa `--launcher-key`).
- Un retardo de restauración editado se nota en la siguiente Invocación.

## Fase 2 — grabador de atajos (ticket 14)

Va dentro de `./scripts/e2e-icono.sh` (sin teclado, red ni permisos). En depuración, `zapdos --hotkey=<launcher|id>:<atajo>` guarda un atajo en la instancia en marcha por el mismo camino que el grabador, y `ZAPDOS_SYMBOLIC_HOTKEYS=<json>` sustituye los atajos del sistema (`com.apple.symbolichotkeys`) por un fixture: el script nunca toca los ajustes reales. Comprueba: el atajo nuevo se aplica al instante y se registra una sola vez (el watcher no lo repite), `commands.toml` conserva comentarios (también el de línea), sin modificador / ⌘Q / duplicado se rechazan sin escribir, ⌃⌥Space ocupado por el sistema revierte con el motivo y pone el icono en `attention` («Atajo ⌃⌥Space en uso por otra app»), ⌘Space con Spotlight activo pide la guía y sin Spotlight se registra, y un arranque con el atajo del launcher en conflicto abre Ajustes en «Atajos» con el grabador del launcher enfocado.

Las reglas y la edición del TOML tienen tests (`cargo test -p zapdos hotkey`, `cargo test -p zapdos-core config`), y la traducción de teclas `pnpm --dir app/ui test`.

Limitación: macOS deja registrar un atajo que ya usa otra app (`RegisterEventHotKey` no falla), así que «en uso por otra aplicación» solo se detecta para los atajos del sistema conocidos (Spotlight y cambio de fuente de entrada) o si el registro devuelve error.

Manual (sin script):

- Ajustes («Ajustes…» del menú o ⌘, en el launcher) → clic en un atajo → pulsar la combinación: se ve con ⌃⌥⇧⌘ y el atajo nuevo funciona sin reiniciar.
- Con Spotlight activo, «Usar ⌘Space» muestra la guía y «Abrir ajustes de Teclado» abre System Settings → Keyboard. Tras desactivar Spotlight, «Usar ⌘Space» lo guarda y ⌘Space abre el launcher.
- Pulsar ⌘Q mientras graba: comprobar que no cierra Zapdos (el menú por defecto de Tauri podría atraparlo antes que el WebView).

Qué hace cada atajo del launcher y del historial según la ventana, el Resultado pendiente y el editor lo decide una función pura con test de tabla: `cargo test -p zapdos shortcut`.

Lo que el usuario elige en el launcher viaja como `zapdos_core::launcher::Choice` (una variante por clase); una elección mal formada no se deserializa y cada fila trae su clase y la etiqueta de su Enter: `cargo test -p zapdos-core launcher` y `cargo test -p zapdos launcher`; el lado de la UI, `pnpm --dir app/ui test` (`keys.test.ts`, «Enter se decide por la clase de la fila»).

### Fase 2 — launcher con el teclado real (manual)

Las teclas simuladas por System Events no llegan al campo de búsqueda del panel no activante, así que `e2e-fase2.sh` no escribe en el launcher (se puede forzar con `LAUNCHER_TYPING=1`). Con el teclado real:

```sh
open --env ZAPDOS_CONFIG=$PWD/target/e2e2/commands.toml target/debug/bundle/macos/Zapdos.app
```

1. En TextEdit, escribe `hola zapdos` y selecciónalo.
2. ⌃⌥K → escribe `may` → Return (ejecuta «Mayúsculas») → Return (pega). Esperado: `HOLA ZAPDOS`.
3. ⌃⌥K → escribe `eco` → Tab → escribe un argumento → Return → Return. Esperado: el argumento procesado en TextEdit.
4. Argumentos en línea (ticket 03), con un documento vacío en TextEdit:
   - ⌃⌥K → escribe `dos`. Esperado: junto a la búsqueda aparecen los campos `primera` y `segunda`.
   - Tab salta a `primera`, Tab a `segunda` y Tab vuelve a la búsqueda; ⇧Tab retrocede.
   - Con `primera` vacío, Return no ejecuta: el campo se marca en rojo y recibe el foco.
   - Escribe `hola` y `zapdos` → Return → Return. Esperado: `HOLA ZAPDOS`.
   - ⌃⌥D (atajo de «dos»). Esperado: el launcher abre con «Dos argumentos» resaltado y el cursor en `primera`; escribir llega a ese campo.
5. En Chrome, en un textarea con `hola zapdos` seleccionado: ⌃⌥K → `may` → Return → Return. Esperado: `HOLA ZAPDOS` (el e2e no lo cubre: con teclas simuladas Chrome descarta el ⌘V).
6. Comprueba que `recents.json` (en el directorio de datos de la app) lista los comandos usados.

Verificado a mano el 2026-11-07 (paso 2).

### Editor de comandos con el teclado real (manual, ticket 05 → 09)

`e2e-fase2.sh` guarda comandos por el gancho de depuración `zapdos --editor=<new|id>:<json>` (el mismo camino que ⌘Enter) y comprueba crear, ejecutar, editar con su atajo sin reiniciar y que, con el toml inválido, guardar falla con la línea sin tocar el archivo. Lo que solo se puede probar con el teclado real:

1. ⌃⌥K → «Crear comando» → Return: se abre el editor vacío con el foco en Nombre.
2. Escribe un nombre y, en el prompt, `{`: aparece el menú Selección / Portapapeles / Argumento. ↓↑ y Return insertan `{selection}` o `{clipboard}`; Argumento pide un nombre e inserta `{argument name="…"}`; Esc deja la llave escrita. El botón `{ }` abre el mismo menú.
3. Modelo, esfuerzo (solo los que admite el modelo), Pegar/Copiar y el atajo con el grabador (un atajo en uso avisa y no se guarda). Abrir las opciones no oculta el panel.
4. ⌘Enter sin nombre o sin prompt marca el campo y no guarda; con ambos, vuelve al launcher con el comando.
5. ⌘K sobre un comando → Editar → cambia algo → Esc: vuelve al launcher sin preguntar y deja arriba la sección «Borradores» con la fila «Borrador»; Enter («Abrir borrador») reabre el editor con los cambios. Lo mismo con «Crear comando» a medias. Con cambios sin guardar, cualquier atajo sale del editor y los deja como Borrador: el del launcher abre la búsqueda (con el editor visible, una sola pulsación deja el Borrador y abre la búsqueda, sin cerrar la ventana), el del historial abre el historial y el de un comando lo ejecuta; ninguno muestra aviso ni se bloquea. Cierra y vuelve a abrir Zapdos: el Borrador sigue. ⌘Enter lo guarda y la fila desaparece; Esc sin cambios no deja ninguna.

### Borradores (launcher-seams, ticket 02)

`cargo test -p zapdos-core drafts` cubre el almacén (`drafts.json` junto a `commands.toml`, con carpeta temporal): guardar y listar, uno por comando más el del comando nuevo (claves tipadas `Key::Command`, `Key::Copy` y `Key::New`), descartar, sobrevivir a recargar, archivo ilegible (sin Borradores, copia a `drafts.json.corrupto`) y «mantener» (se guarda si el formulario difiere de lo guardado, se borra si coincide). `pnpm --dir app/ui test` (`keys.test.ts`): Enter sobre la fila de Borrador abre el editor y el pie dice «Abrir borrador». `./scripts/e2e-fase2.sh editor` (`check_drafts`, con el gancho `--editor-key=Escape`): Esc sin cambios no deja Borrador, Esc con cambios deja la fila «Borrador» al principio de `launcher filas=` y en `drafts.json`, y Enter sobre ella más ⌘Enter guarda el comando y quita la fila. El diálogo «¿Descartar los cambios sin guardar?» ya no existe.

### Atajos que dejan Borrador (launcher-seams, ticket 03)

`cargo test -p zapdos shortcut` (`decide_segun_atajo_y_estado`): la tabla gana editor abierto → Borrador (solo si difiere de lo guardado, `Store::keep`) y la vista del atajo (launcher o historial), editor cerrado → la vista del atajo sin Borrador, y con la ventana visible cualquier atajo la cierra, salvo con el editor a la vista: ahí deja el Borrador y abre su vista (historias 3, 5 y 6 sobre la 23). La UI entrega su formulario a la app en cada cambio (`editor_form`), de modo que un atajo lo deja como Borrador sin pasar por la vista; ya no existen `UNSAVED`, `editor_dirty` ni el aviso «Guarda o descarta los cambios del editor…». `./scripts/e2e-fase2.sh editor`: `check_duplicate_delete` (un atajo de comando con el editor con cambios lo ejecuta, deja el Borrador arriba del launcher y Enter + ⌘Enter lo guarda) y `check_drafts` («salir por el atajo del launcher»: un ⌃⌥K con el editor visible abre la búsqueda, sin cerrar la ventana, con la fila «Borrador» primera y en `drafts.json`).

### Descartar Borradores y conflictos (launcher-seams, ticket 04)

`cargo test -p zapdos-core config` (`save_command`): guardar el Borrador de un comando borrado lo crea como comando nuevo; guardarlo tras editar a mano `commands.toml` sobrescribe el comando con el id intacto. `cargo test -p zapdos editor`: el editor de un comando borrado parte del formulario vacío (antes fallaba con «el comando no existe») y una copia (Duplicar) modificada no pisa el del comando nuevo (ver ticket 09). `pnpm --dir app/ui test` (`keys.test.ts`): ⌘K sobre un Borrador ofrece «Abrir borrador», «Descartar borrador» y Ajustes, y Descartar sale como efecto. Manual: ⌘K sobre una fila «Borrador» → «Descartar borrador»: la fila desaparece y `drafts.json` ya no la tiene; Duplicar un comando, cambiarlo y Esc deja su propia fila en «Borradores» (ver ticket 09). El archivo ilegible lo cubre el test del almacén del ticket 02.

### Filas en core (launcher-seams, ticket 06)

`cargo test -p zapdos-core launcher`: `zapdos_core::launcher::rows` entrega la lista final de filas sin E/S (comandos, filas fijas con su atajo, Borradores, secciones «Borradores», «Sugerencias» y «Comandos», recientes y ranking). Casos: búsqueda vacía (comandos y luego las fijas en su orden), con texto (fijas y Borradores se rankean con los comandos), sección de Borradores primero solo con la búsqueda vacía, secciones solo con algo usado y sin buscar, filas y secciones tras borrar un comando, y la serialización que lee la UI. La app (`app/launcher.rs`) solo da las filas fijas (ids y orden), lee los recientes y los Borradores y serializa; el e2e `launcher` sigue leyendo `launcher filas=` sin cambios.

### Borrador de la copia y al cerrar con un atajo (launcher-seams, ticket 09)

`cargo test -p zapdos editor`: una copia (Duplicar) modificada deja su Borrador con clave `Key::Copy { from }` sin tocar el de `Key::New`, guardarla lo descarta, una copia sin cambios no deja ninguno, y `editor_state` reabre la copia con los cambios del Borrador (`shown`). `cargo test -p zapdos shortcut`: visible con el editor a la vista → Borrador y la vista del atajo (no cierra). Manual: Duplicar, cambiar algo y Esc deja una fila «Borrador» con el título de la copia; Enter la reabre como copia y ⌘Enter crea el comando y quita la fila. Con el editor a la vista, el atajo del launcher abre la búsqueda y la fila ya está en ella.
