# Zapdos v1: comandos de IA de escritorio (macOS + Windows)

Status: ready-for-agent
Branch: spec/zapdos-v1 (base: main)
Source: SPEC-ai-command-2.md (José Luis Marín) + grilling del 2026-11-06. ADRs: 0001, 0002.

## Problem Statement

Quiero transformar con IA el texto que tengo delante (corregir, traducir, reescribir) sin salir de la app en la que trabajo. Hoy tengo que copiar, abrir un chat, pegar, esperar, copiar la respuesta, volver y pegar, y en el camino pierdo el clipboard que tenía. Raycast resuelve esto en macOS, pero no es multiplataforma, no controlo sus proveedores ni sus modelos, y quiero mis comandos en un archivo de texto versionable.

## Solution

Zapdos es una utilidad residente con un icono de estado y sin ventana principal. Un atajo global abre una ventana al estilo Raycast:

- el **launcher**, para elegir un comando, o
- directamente la **vista de resultado**, si el atajo es el de un comando.

Antes de mostrarse, Zapdos captura la selección y el clipboard del destino. El comando se ejecuta contra el proveedor de LLM configurado y el resultado llega en streaming. **Nada se aplica solo** (ADR-0001): Enter ejecuta la acción primaria del comando, que es pegar en el destino (reemplazando la selección si sigue marcada) o copiar, y ⌘K abre el menú de acciones. Tras pegar, el clipboard del usuario se restaura en todos sus formatos. Los comandos y los proveedores viven en `commands.toml`, y las API keys en el llavero del SO.

## User Stories

### Captura y entrada

1. Como usuario, quiero seleccionar texto en cualquier app y pulsar el atajo de un comando, para que Zapdos lo use como entrada sin copiarlo yo.
2. Como usuario, quiero que, si no hay selección, el comando use el clipboard cuando su orden de respaldo lo permita, para lanzar comandos sobre lo que acabo de copiar.
3. Como usuario, quiero un aviso breve («No hay texto seleccionado») cuando ninguna fuente de entrada produce texto, para saber por qué no pasó nada y no gastar una llamada al LLM.
4. Como usuario, quiero escribir un argumento en el launcher para los comandos que lo aceptan, para usar comandos que no parten de un texto existente.
5. Como usuario, quiero que la captura no dispare `⌘⇧C` por accidente cuando mi atajo usa Shift, para que la app destino no ejecute otra cosa.
6. Como usuario, quiero que la captura funcione en apps Cocoa, Chrome (textarea y contenteditable), VS Code, Slack o Discord, Word o Pages y terminales, para usar Zapdos en todo mi trabajo.
7. Como usuario, quiero que la captura sea rápida (p95 < 150 ms por accesibilidad y < 400 ms por copia simulada), para no notar retraso al abrir la ventana.
8. Como usuario, quiero que Zapdos recuerde durante la sesión qué estrategia de lectura funciona en cada app, para que la segunda vez sea más rápida.
9. Como usuario, quiero que mi clipboard quede idéntico tras la captura, incluido el texto enriquecido y las imágenes, para no perder lo que tenía copiado.

### Launcher

10. Como usuario, quiero abrir el launcher con un atajo global configurable (por defecto ⌥Space en macOS y Alt+Space en Windows), para lanzar cualquier comando aunque no tenga atajo propio.
11. Como usuario, quiero que el atajo del launcher funcione como toggle, para cerrarlo con la misma tecla.
12. Como usuario, quiero que el launcher aparezca centrado en el tercio superior del monitor donde está el cursor y sobre apps en pantalla completa, para no buscarlo.
13. Como usuario, quiero buscar comandos con búsqueda difusa por título, id y keywords, ordenados por coincidencia y luego por uso reciente, para encontrar el comando con dos o tres letras.
14. Como usuario, quiero ver primero los comandos recientes cuando la búsqueda está vacía, para repetir lo habitual sin escribir.
15. Como usuario, quiero ver en cada fila el icono, el título, el atajo asignado y el proveedor/modelo, para saber qué voy a ejecutar.
16. Como usuario, quiero una franja con la vista previa truncada del texto capturado y su origen («Selección · VS Code», «Clipboard», «Sin texto»), para confirmar sobre qué va a actuar el comando.
17. Como usuario, quiero que los comandos que solo admiten selección aparezcan deshabilitados («requiere selección») cuando no hay texto capturado, para no lanzarlos en vano.
18. Como usuario, quiero moverme con ↑/↓ o Ctrl+P/Ctrl+N, ejecutar con Enter, pasar al argumento con Tab y abrir Ajustes con ⌘/Ctrl+,, para usar el launcher solo con teclado.
19. Como usuario, quiero que Esc borre la búsqueda y, si ya está vacía, cierre el launcher, para salir rápido.
20. Como usuario, quiero que ⌘/Ctrl+Enter ejecute el comando forzando la vista de resultado sin acción automática, para revisar antes de decidir.

### Vista de resultado y acciones

21. Como usuario, quiero ver el título del comando y el stream en vivo con markdown renderizado, para seguir el progreso.
22. Como usuario, quiero que Enter ejecute la acción primaria del comando (pegar por defecto, o copiar), para aplicar el resultado con una tecla.
23. Como usuario, quiero que pegar devuelva el foco a la app donde estaba y pegue en su cursor, reemplazando la selección si sigue marcada, para que el resultado quede donde lo necesito.
24. Como usuario, quiero que, si Zapdos no consigue devolver el foco al destino, copie el resultado y me avise («Resultado copiado al portapapeles»), para que nunca pegue en una ventana equivocada.
25. Como usuario, quiero que, tras pegar, se restaure mi clipboard original pasado un retardo configurable, para que las apps que leen el clipboard de forma asíncrona peguen bien y yo no pierda lo que tenía.
26. Como usuario, quiero que el pegado temporal se marque como transitorio para que no aparezca en mi gestor de historial del clipboard, para no ensuciarlo.
27. Como usuario, quiero abrir con ⌘K un menú de acciones con Paste, Copy Response, Retry y copiar la entrada, para elegir qué hacer con el resultado.
28. Como usuario, quiero que Copy Response deje el resultado en el clipboard sin restaurar el anterior, porque esa copia es intencional.
29. Como usuario, quiero que Retry repita la llamada con la misma entrada, para pedir otra versión.
30. Como usuario, quiero que Esc cancele el stream y cierre la vista sin tocar nada, para abortar si me equivoqué de comando.
31. Como usuario, quiero que, si cambio de ventana mientras llega el stream, Zapdos se oculte y siga trabajando en segundo plano, para no bloquearme.
32. Como usuario, quiero que el atajo del launcher reabra la vista de resultado cuando hay un resultado pendiente o en vuelo, para recuperarlo y pegarlo donde esté ahora.
33. Como usuario, quiero que Esc sobre un resultado pendiente lo descarte y me lleve a la búsqueda, para empezar otra cosa.
34. Como usuario, quiero que un comando nuevo descarte el resultado pendiente anterior, para no acumular estado.
35. Como usuario, quiero que el atajo de otro comando se ignore con aviso mientras hay un stream en vuelo, para no mezclar dos invocaciones.
36. Como usuario, quiero que el resultado llegue sin espacios sobrantes y, si el comando lo pide, sin el envoltorio de bloque de código, para que lo pegado quede limpio.

### LLM y proveedores

37. Como usuario, quiero configurar proveedores Anthropic y compatibles con OpenAI con `base_url` libre (OpenAI, Ollama, LM Studio, OpenRouter, vLLM), para elegir el modelo de cada comando.
38. Como usuario, quiero escribir el nombre del modelo como texto libre, para usar modelos nuevos sin actualizar Zapdos.
39. Como usuario, quiero proveedores locales sin API key (`requires_key = false`), para usar Ollama.
40. Como usuario, quiero errores cortos y claros (key inválida, rate limit, proveedor caído, timeout), para saber qué hacer.
41. Como usuario, quiero que un error del LLM no toque mi selección ni mi clipboard, para no perder nada.
42. Como usuario, quiero timeouts configurables de conexión (10 s) y de inactividad del stream (60 s), para que una llamada colgada no quede abierta para siempre.

### Configuración

43. Como usuario, quiero definir mis comandos en `commands.toml` (id, título, atajo, fuentes de entrada, acción primaria, proveedor, modelo, temperatura, system, plantilla de prompt, keywords y strip_code_fence), para versionarlos y editarlos con mi editor.
44. Como usuario, quiero usar en la plantilla `{{input}}`, `{{selection}}`, `{{clipboard}}` y `{{argument}}`, para componer prompts con varias fuentes.
45. Como usuario, quiero que los cambios en `commands.toml` se apliquen en caliente, para no reiniciar.
46. Como usuario, quiero errores de validación legibles con la línea afectada, y que Zapdos siga usando la última configuración válida, para corregir sin quedarme sin herramienta.
47. Como usuario, quiero que mis comentarios y mi formato en `commands.toml` sobrevivan cuando Ajustes escribe un atajo, para que el archivo siga siendo mío.

### Atajos

48. Como usuario, quiero asignar un atajo opcional a cada comando, para lanzar los frecuentes sin el launcher.
49. Como usuario, quiero un grabador de atajos en Ajustes que capture la combinación y la muestre con los símbolos del SO, para configurarlos sin escribir accelerators.
50. Como usuario, quiero que el grabador exija un modificador (salvo F13–F24), rechace los atajos reservados del SO y detecte duplicados, para no romper mi sistema.
51. Como usuario, quiero que un atajo nuevo se aplique al instante y que, si falla el registro, se revierta al anterior con el motivo, para no quedarme sin atajo.
52. Como usuario de macOS, quiero que al elegir ⌘Space se me explique cómo desactivar el de Spotlight, con un botón a los ajustes de Teclado, porque Spotlight lo intercepta.
53. Como usuario, quiero que, si el atajo por defecto falla en el primer arranque, Ajustes se abra con el grabador enfocado, para resolverlo de inmediato.
54. Como usuario, quiero overrides por SO para el atajo del launcher (`hotkey_macos`, `hotkey_windows`), para compartir el mismo archivo entre máquinas.

### Icono de estado

55. Como usuario, quiero un icono en la barra de menús o en el área de notificación, sin icono en el Dock, en ⌘Tab ni en la barra de tareas, para que Zapdos sea discreto.
56. Como usuario, quiero que el icono muestre `idle`, `running`, `paused` y `attention` con su tooltip (el atajo real, el comando en curso o el motivo de alerta), para saber el estado de un vistazo.
57. Como usuario de macOS, quiero que el icono se vea bien en modo claro, oscuro y resaltado, y como usuario de Windows, que cambie de variante con el tema sin reiniciar.
58. Como usuario, quiero un menú con abrir el launcher, comandos recientes, avisos de atención, pausar atajos, recargar configuración, abrir `commands.toml`, Ajustes, inicio con la sesión, Acerca de y Salir.
59. Como usuario, quiero que lanzar un comando reciente desde el menú capture el destino correcto, para que pegue donde estaba.
60. Como usuario, quiero «Cancelar: {comando}» en el menú mientras hay uno en vuelo, para cancelarlo sin abrir la ventana.
61. Como usuario, quiero que «Pausar atajos» desactive y restaure todos los atajos globales al instante, para cuando juego o comparto pantalla.
62. Como usuario, quiero que Salir cancele el stream, restaure el clipboard pendiente y desregistre los atajos, para no dejar nada roto.
63. Como usuario, quiero que una segunda instancia abra el launcher de la primera y termine, para no tener dos iconos ni atajos duplicados.
64. Como usuario, quiero activar el inicio con la sesión desde el menú o Ajustes (desactivado por defecto), para tener Zapdos siempre disponible.
65. Como usuario, quiero poder ocultar el icono, salvo cuando hay un estado `attention`, para no perder avisos importantes.

### Permisos, seguridad y ajustes

66. Como usuario de macOS, quiero un onboarding que detecte la falta del permiso de Accesibilidad y abra el panel correcto de Ajustes del Sistema, para concederlo sin buscar.
67. Como usuario de macOS, quiero que revocar el permiso con la app abierta ponga el icono en `attention` en ≤ 5 s, para enterarme.
68. Como usuario de macOS, quiero que el permiso de Accesibilidad sobreviva a cada recompilación gracias a una firma estable, para no volver a concederlo constantemente.
69. Como usuario, quiero guardar y probar las API keys en Ajustes, guardadas en el llavero del SO y nunca en el TOML, los logs ni el WebView, para que no se filtren.
70. Como usuario de Windows, quiero un aviso claro cuando la app destino está elevada (UIPI) y no se puede pegar, para no creer que Zapdos falló en silencio.
71. Como usuario de Windows, quiero que Zapdos reintente cuando otro proceso tiene bloqueado el clipboard, para que funcione en condiciones reales.
72. Como usuario, quiero configurar en Ajustes los retardos de restauración del clipboard, la ruta de `commands.toml` (con «abrir en editor») y ver el estado del permiso, para ajustar Zapdos a mis apps.
73. Como usuario, quiero logs rotativos sin el contenido de mis textos ni mis keys, para diagnosticar sin exponer datos.

## Implementation Decisions

### Estructura y dependencias

- **Workspace de Cargo en la raíz del repo** con tres crates (`zapdos-core`, `zapdos-platform` y `zapdos-spike`) y la app Tauri v2 (Rust más React/TypeScript). Producto «Zapdos», bundle id `com.voltaire405.zapdos`. Los textos «AI Command» de la spec original pasan a «Zapdos».
- **Dirección de dependencias:** `app → platform, core`; `platform → core`. `core` no conoce ningún SO ni Tauri, y `platform` no hace HTTP.
- **Puertos (ADR-0002).** `core` define los traits del SO: `FocusTracker`, `KeyboardSimulator`, `ClipboardStore`, `SelectionReader`, `TextInjector` y `Permissions`. `platform` los implementa por SO detrás de `#[cfg(target_os)]`. Linux en el futuro será solo otro adapter.
- **Selección y pegado con adapters propios.** Se escriben con objc2 (AX, CGEvent, NSPasteboard, NSRunningApplication) y con el crate `windows` (UIA en un hilo MTA dedicado, SendInput, clipboard Win32, AttachThreadInput y SetForegroundWindow). `get-selected-text`, `selection` y `selection-hook` sirven de referencia, no como dependencias.

### Modelo de la Invocación (ADR-0001)

- **Una sola ventana precreada con dos vistas: launcher y vista de resultado.** La ventana toma el foco. Se descartan el NSPanel no-activante y los atajos globales temporales para Esc y Enter.
- **Secuencia única**, tanto para el atajo de un comando como para el launcher:
  1. `FocusTracker.capture()` guarda el destino.
  2. Se espera a que se suelten los modificadores.
  3. Captura: lectura de la selección, con la cadena de estrategias y la caché, y del texto del clipboard.
  4. Se muestra la ventana con foco.
  5. Stream del LLM.
  6. Acción del usuario.
  7. Para pegar: ocultar la ventana, `restore(destino)`, verificar el foco con reintentos durante unos 300 ms y luego pegar. Si el foco no vuelve, se copia y se avisa.
  8. Restauración del clipboard tras el retardo configurable.
- **Destino del pegado:** la última app activa antes de mostrar la ventana. Si la ventana se reabre desde un resultado pendiente, se hace un nuevo `capture()` antes de mostrarla, de modo que Enter pega en la app activa de ese momento.
- **`output`** pasa a significar la acción primaria de Enter: `paste` (por defecto) o `copy`. Se eliminan `replace`, `panel` y `confirm`. ⌘/Ctrl+Enter en el launcher ejecuta sin acción primaria, solo mostrando el resultado.
- **Menú de acciones (⌘K):** Paste, Copy Response, Retry y copiar la entrada.
- **Pérdida de foco de la ventana:** se oculta y se conserva el resultado. Si hay stream, continúa en segundo plano con el icono en `running`.
- **Resultado pendiente:** como mucho uno. Lo reemplaza la siguiente invocación. Esc sobre él lo descarta. La selección capturada vive solo mientras dura la invocación.
- **Concurrencia:** solo una invocación en vuelo, entendiendo «en vuelo» como stream activo.
  - Un atajo de comando durante un stream se ignora con aviso.
  - El atajo del launcher durante un stream abre la vista de resultado en vivo (Esc cancela).
  - Un comando lanzado con un resultado pendiente ya terminado lo descarta y arranca.
- **Invariantes:** ante un fallo en cualquier etapa, la selección y el clipboard del usuario quedan intactos. La restauración del snapshot está garantizada por un guard RAII. Nunca se escribe en el destino antes de tener el resultado completo.
- **Snapshot del clipboard:** todos los formatos con API nativa (`pasteboardItems`/`types` y `EnumClipboardFormats`). La detección de copia simulada se hace por `change_token`, con polling de unos 10 ms y timeout de unos 300 ms. En Windows, `OpenClipboard` se reintenta con backoff (5 × 20 ms).
- **Escritura transitoria solo en Paste:** `org.nspasteboard.TransientType` en macOS y `ExcludeClipboardContentFromMonitorProcessing` en Windows. Copy Response se escribe sin marcar.
- **Caché de estrategia de lectura:** por bundle id o nombre de exe, solo en memoria. El reemplazo por AX directo es una optimización opcional limitada a una allowlist por bundle id.

### LLM

- **Adapters propios** detrás de `LlmProvider::stream(request, cancel) → Stream<Result<Delta>>`:
  - `openai_compat`: `POST {base_url}/chat/completions`, SSE hasta `[DONE]`, sin asumir campos opcionales.
  - `anthropic`: `POST /v1/messages` con `x-api-key` y `anthropic-version`; eventos `content_block_delta`, `message_stop` y `error`; `system` como campo de nivel superior.
- **HTTP:** reqwest con rustls. Timeouts configurables de conexión (10 s) y de inactividad del stream (60 s).
- **Errores mapeados** a mensajes cortos: 401 → key inválida, 429 → rate limit, 5xx → proveedor caído, timeout.
- **Post-proceso:** trim del resultado y `strip_code_fence` opcional por comando.

### Configuración

- **`commands.toml`** vive en `app_config_dir`, con secciones `[launcher]` (`hotkey`, `hotkey_macos`, `hotkey_windows`), `[tray]` (`visible`), `[[provider]]` y `[[command]]` (incluye `keywords`, `strip_code_fence` y `output = paste|copy`).
- **Validación y recarga:** errores con la línea afectada; si la configuración nueva es inválida, se sigue usando la última válida (el icono pasa a `attention`); recarga en caliente con file watcher.
- **Escrituras desde Ajustes** (grabador de atajos) con edición que preserva comentarios y formato.
- **Uso reciente** (frecuencia y recencia) en un archivo local aparte.
- **Plantillas:** `{{input}}` es la primera fuente no vacía; `{{selection}}`, `{{clipboard}}` y `{{argument}}` son explícitas. Si no hay entrada, se avisa y no se llama al LLM.

### Tauri, UI y SO

- **Icono de estado:** API de bandeja integrada de Tauri, creada en `setup()` antes de registrar los atajos. Estados con prioridad `attention > running > paused > idle`. En macOS, template image de 18 pt; en Windows, `.ico` multirresolución con variante clara/oscura según el registro y `WM_SETTINGCHANGE`.
- **Clics:** en macOS el clic izquierdo abre el menú; en Windows abre el launcher y el doble clic abre Ajustes.
- **Plugins:** `tauri-plugin-global-shortcut` (registro dinámico, revertir al anterior si falla, pausa), `tauri-plugin-single-instance`, `tauri-plugin-autostart` (desactivado por defecto) y `tauri-plugin-opener`.
- **macOS:**
  - `ActivationPolicy::Accessory`.
  - La ventana aparece sobre pantalla completa y en el Space actual.
  - Sondeo de `AXIsProcessTrusted` cada ≤ 5 s y onboarding de permisos.
  - El beep de la copia simulada sin selección es aceptable y queda documentado.
- **Windows:**
  - Sin botón en la barra de tareas (`skip_taskbar` y `WS_EX_TOOLWINDOW`).
  - Se detecta UIPI y se notifica.
  - En el clic de bandeja se captura el destino antes de abrir el menú.
- **Firma en macOS:** certificado auto-firmado estable «Zapdos Dev», creado una vez con un wizard guiado. El spike se firma con `codesign` tras compilar y la app con `signingIdentity`. Sin notarizar.
- **Keys:** crate `keyring`. Nunca aparecen en logs, en el TOML ni en el WebView.
- **Logs:** rotativos, sin el contenido de los textos.

### Fases

- **Fase 0 (spike CLI sin Tauri ni LLM):** atajo con `global-hotkey`, captura, `to_uppercase()` y pegado automático. Valida la mecánica, no la UX de ADR-0001. Registra la app, la estrategia de lectura, las latencias y el éxito de cada ejecución.
  - **Gate solo en macOS:** la matriz de §8 completa, p95 de captura dentro del límite y clipboard idéntico tras 20 ejecuciones con texto enriquecido e imágenes.
- **Fase 1:** `core` completo (config, plantillas, Invocación y los dos adapters con streaming y cancelación) con tests. El spike llama al LLM real.
- **Fase 2:** app Tauri (icono de estado, instancia única, autostart, atajos desde la config, ventana launcher/resultado, menú ⌘K, grabador, Ajustes, keyring y onboarding).
- **Fase 3:** endurecimiento (caché de estrategia, argumento con restauración de foco, UIPI, clipboard bloqueado, recarga en caliente y logs rotativos).

## Testing Decisions

- **Un buen test** ejercita el comportamiento externo a través de la seam más alta y comprueba qué ve el usuario y qué queda en su clipboard, no los pasos internos ni el orden de llamadas privadas.
- **Seam principal: la Invocación en `core`.** Se conduce con fakes de todos los puertos y un `LlmProvider` fake. Escenarios:
  - captura por accesibilidad y respaldo a copia simulada;
  - selección vacía con respaldo al clipboard, y sin entrada sin llamar al LLM;
  - stream completo → Enter → pegar;
  - foco que no vuelve → copy con aviso;
  - Copy Response sin restaurar el clipboard;
  - Retry y Esc/cancelación sin tocar nada;
  - error del LLM sin tocar la selección;
  - resultado pendiente que sobrevive a la ocultación y que reemplaza la siguiente invocación;
  - atajo ignorado durante el stream;
  - restauración del clipboard ante cualquier error (guard).
- **Seam secundaria (a), adapters LLM:** desde bytes SSE grabados de OpenAI-compat y Anthropic hasta deltas, fin y errores mapeados, incluidos idle timeout y cancelación, sin red.
- **Seam secundaria (b), configuración:** carga y validación de `commands.toml` desde un string, con errores por línea, resolución de `{{input}}` y render de plantillas.
- **Sin tests automatizados en `platform` ni en la UI.** Se cubren con la matriz manual de TESTING.md (apps de §8, latencias, 20 ejecuciones sobre el clipboard y los criterios de §7.1.4 y §7.2.6 adaptados a ADR-0001).
- **Prior art:** ninguno, el repo está vacío. Estos tests fijan el patrón.
- **CI:** `cargo clippy -D warnings` y `cargo test` en `macos-latest`. `windows-latest` se añade en la segunda entrega.

## Out of Scope

- **Windows en esta primera entrega.** Ver «Segunda entrega» en Further Notes. Las decisiones de Windows de este documento siguen vigentes para entonces.
- Linux (X11/Wayland). El diseño de puertos no lo impide.
- OCR, imágenes y archivos como entrada.
- Chat multi-turno e historial persistente. Más allá del único resultado pendiente en memoria, no hay historial.
- LLM embebidos (sí sirven los locales vía API compatible con OpenAI).
- Store de extensiones, sync, cuentas, auto-updater, telemetría, instalador sofisticado y Mac App Store.
- Notarización y firma en Windows (se acepta SmartScreen).
- Persistir la caché de estrategia.
- Reemplazo automático al terminar el stream y la opción `confirm` (ADR-0001).
- Desactivar Spotlight por código.

## Further Notes

- **Desviaciones conscientes de SPEC-ai-command-2.md:** ADR-0001 (nada se aplica solo; la ventana toma el foco) y ADR-0002 (puertos en `core`). La spec original pedía documentar las decisiones abiertas de §11 en `DECISIONS.md`; quedan resueltas aquí:
  - concurrencia: ignorar con aviso;
  - `confirm`: eliminado;
  - LLM: adapters propios;
  - caché de estrategia: solo en memoria.
- **Primera entrega solo en macOS** (decisión del 2026-11-06). Los tickets de `issues/` cubren macOS y CI en `macos-latest`.
- **Segunda entrega (Windows),** con su propio desglose de tickets cuando haya una máquina Windows. Incluye:
  - adapters de `platform` para Windows (UIA en MTA, SendInput, clipboard Win32 con reintentos, transitorio);
  - foco con AttachThreadInput;
  - UIPI;
  - bandeja (clics y tema claro/oscuro);
  - CI en `windows-latest`;
  - la matriz manual de §8 en Windows.
- **Limitaciones del SO a documentar en el README:** el desbordamiento de la bandeja en Windows 11 y el icono oculto bajo el notch en macOS.
- **Entorno verificado:** Rust 1.96, Node 26, pnpm 11 y macOS 27.2 arm64. No había identidades de firma y `xcodebuild` falló, lo que sugiere que solo están las Command Line Tools: compruébalo antes de la Fase 2.
- **Supuestos sin confirmar:**
  - la vista de resultado comparte la posición del launcher (tercio superior del monitor del cursor);
  - un comando con `input = ["argument"]` lanzado por su atajo abre el launcher con el campo de argumento enfocado.
