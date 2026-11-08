# Spec: comandos gestionados desde el launcher, al estilo Raycast

Status: ready-for-agent
Integration branch: `spec/zapdos-comandos` (worktree `../zapdos-comandos`, base `main` 91d8cb0)
Decisiones de dominio: `GLOSSARY.md`, `docs/adr/0003-comandos-al-estilo-raycast.md`, `docs/adr/0004-registro-fijo-de-modelos.md`. ADR-0001 sigue vigente: el resultado nunca se aplica solo.

## Problem Statement

Hoy Zapdos solo sirve a quien sabe editar `commands.toml` a mano y guardar keys con `security` en la terminal:

- Crear un comando exige escribir TOML con proveedores, modelos y fuentes de entrada.
- No hay forma de traer los comandos que el usuario ya tiene en Raycast ni de compartir los propios.
- La key de la API depende del llavero por CLI. Ajustes solo muestra campos de key para los proveedores que ya están en el toml, y el toml recién creado no trae ninguno.
- El usuario no encuentra cómo cambiar el atajo del launcher. Hasta `2458eb6` no funcionaba porque faltaba el toml.
- El launcher tarda 430–700 ms en aparecer (`visible_ms` en el log), porque espera a capturar la selección antes de mostrarse.
- Algunos modelos rechazan parámetros que Zapdos envía (`temperature` → HTTP 400 con claude-haiku-5-5), y el usuario lo descubre en mitad de una invocación.

## Solution

Zapdos funciona como los AI Commands de Raycast, sin salir del launcher:

- El launcher se abre al instante. Desde él se crean, editan, duplican, eliminan, importan y exportan comandos.
- El prompt de un comando usa marcadores (`{selection}`, `{clipboard}`, `{argument name="…"}`), que se rellenan al ejecutarlo.
- Importar y exportar usan el JSON de Raycast.
- Zapdos ofrece solo los modelos de su registro fijo: Claude Opus 5.5, Sonnet 5.5 y Haiku 5.5, con Haiku 5.5 como modelo predeterminado. Cada comando elige su esfuerzo de razonamiento.
- La key de Anthropic se pega en Ajustes y se valida al guardarla.
- Al instalarse, Zapdos trae tres comandos de ejemplo.

## User Stories

### Abrir el launcher

1. Como usuario, quiero que el launcher aparezca y acepte teclas en menos de 200 ms tras pulsar su atajo, para no notar espera.
2. Como usuario, quiero que lo que escribo justo después del atajo llegue al launcher y no a la app de destino, para no reemplazar mi selección por accidente.
3. Como usuario, quiero que abrir el launcher no toque mi clipboard ni simule ⌘C, para que abrirlo y cerrarlo con Esc no tenga efectos.
4. Como usuario, quiero cambiar el atajo del launcher en Ajustes con el grabador, para usar la combinación que prefiero.
5. Como usuario, quiero que el atajo nuevo funcione al guardarlo, sin reiniciar Zapdos.
6. Como usuario, quiero que, si el atajo elegido no se puede registrar, Ajustes me lo diga y conserve el anterior.

### Ejecutar comandos con marcadores

7. Como usuario, quiero que un comando con `{selection}` lea la selección de la app de destino al ejecutarlo, para transformar lo que tengo marcado.
8. Como usuario, quiero que un comando con `{clipboard}` lea el texto de mi clipboard al ejecutarlo.
9. Como usuario, quiero combinar `{selection}`, `{clipboard}` y argumentos en un mismo prompt, como en Raycast.
10. Como usuario, quiero que, si no hay texto seleccionado y el comando usa `{selection}`, Zapdos avise «No hay texto seleccionado» y no llame al proveedor.
11. Como usuario, quiero que, si el clipboard no tiene texto y el comando usa `{clipboard}`, Zapdos avise y no llame al proveedor.
12. Como usuario, quiero que un comando sin marcadores se envíe tal cual, para prompts fijos.
13. Como usuario, quiero que la selección se lea primero por accesibilidad y, si no se puede, con una copia simulada tras devolver el teclado a la app de destino, para que funcione en Chrome y VS Code.
14. Como usuario, quiero que, tras una copia simulada, se restaure mi clipboard como hoy.
15. Como usuario, quiero que el atajo propio de un comando lo ejecute directamente, leyendo lo que piden sus marcadores.
16. Como usuario, quiero que el resultado se muestre siempre antes de aplicarse y que Enter haga la acción primaria, como en la v1 (ADR-0001).

### Argumentos

17. Como usuario, quiero que, al resaltar en el launcher un comando con argumentos, aparezcan junto a la búsqueda campos con el nombre de cada argumento.
18. Como usuario, quiero saltar entre esos campos con Tab y ejecutar con Enter.
19. Como usuario, quiero que un argumento vacío impida ejecutar y lo marque.
20. Como usuario, quiero que un comando con argumentos lanzado por su atajo abra el launcher con ese comando resaltado y sus campos listos.

### Editor de comandos

21. Como usuario, quiero una fila «Crear comando» en el launcher que abra el editor de comandos en la misma ventana.
22. Como usuario, quiero que el editor tenga nombre, prompt, modelo, esfuerzo de razonamiento, acción primaria y atajo.
23. Como usuario, quiero que escribir `{` en el prompt, o pulsar el botón del campo, abra un menú con Selected Text, Clipboard Text y Argument, que inserta el marcador.
24. Como usuario, quiero que al insertar un argumento se me pida su nombre.
25. Como usuario, quiero que el selector de modelo muestre los modelos del registro y la opción «Predeterminado (Claude Haiku 5.5)».
26. Como usuario, quiero que el esfuerzo de razonamiento ofrezca Predeterminado, Bajo, Medio y Alto, limitado a lo que admite el modelo elegido.
27. Como usuario, quiero elegir la acción primaria, Pegar o Copiar.
28. Como usuario, quiero grabar el atajo del comando en el editor, con el mismo grabador de Ajustes, y que me avise si choca con otro.
29. Como usuario, quiero guardar con ⌘Enter y volver al launcher con Esc o con la flecha atrás.
30. Como usuario, quiero que el editor no deje guardar sin nombre o sin prompt, y que marque el campo que falta.
31. Como usuario, quiero que, al salir con cambios sin guardar, se me pida confirmar.
32. Como usuario, quiero que el comando guardado aparezca en el launcher al instante.

### Menú de acciones sobre un comando

33. Como usuario, quiero que ⌘K sobre un comando del launcher ofrezca Editar, Duplicar, Exportar y Eliminar.
34. Como usuario, quiero que Duplicar abra el editor con una copia llamada «<nombre> (copia)».
35. Como usuario, quiero que Eliminar pida confirmación antes de borrar.
36. Como usuario, quiero que el comando borrado desaparezca del launcher y libere su atajo.

### Importar y exportar

37. Como usuario, quiero una fila «Importar comandos» que abra el panel nativo de abrir archivo y lea un JSON de Raycast.
38. Como usuario, quiero que cada objeto del JSON se convierta en un comando: `title` → nombre, `prompt` → prompt, `model` → modelo y `outputBehavior` → acción primaria.
39. Como usuario, quiero que los marcadores de Raycast (`{selection}`, `{clipboard}`, `{argument …}`) funcionen sin cambios.
40. Como usuario, quiero que un `model` de Claude que exista en el registro se conserve, y que uno ajeno (p. ej. `google-gemini-3.8-flash`) pase al modelo predeterminado con aviso.
41. Como usuario, quiero que los `outputBehavior` que copian se conviertan en la acción Copiar y el resto en Pegar.
42. Como usuario, quiero que los campos que Zapdos no usa (`icon`, `creativity`, `highlightEdits`, `promptTemplateMentionFormat`, tags) se ignoren sin error.
43. Como usuario, quiero que, si un comando importado se llama igual que uno existente, se me pregunte Reemplazar, Conservar ambos u Omitir, con una casilla «Aplicar a todos».
44. Como usuario, quiero que «Conservar ambos» añada el sufijo « (2)».
45. Como usuario, quiero un resumen al final: cuántos se importaron, se reemplazaron, se omitieron o pasaron al modelo predeterminado.
46. Como usuario, quiero que un JSON inválido o con un comando sin `title` o sin `prompt` dé un error claro, sin importar nada a medias.
47. Como usuario, quiero que el prompt de un comando importado que use un marcador no admitido (`{snippet}`, `{browser-tab}`) se importe con un aviso de que ese marcador no se rellenará.
48. Como usuario, quiero una fila «Exportar comandos» que guarde todos mis comandos, con el panel nativo de guardar y el nombre sugerido `zapdos-commands.json`.
49. Como usuario, quiero exportar un solo comando desde ⌘K, con su nombre como nombre de archivo.
50. Como usuario, quiero que el JSON exportado tenga la forma de Raycast y que Raycast pueda importarlo.
51. Como usuario, quiero que exportar e importar en Zapdos conserve el modelo, el esfuerzo, la acción primaria y el atajo.

### Modelos, proveedor y key

52. Como usuario, quiero que Ajustes tenga una sección «IA» con un campo para la key de Anthropic.
53. Como usuario, quiero pegar la key con ⌘V y guardarla, sin usar la terminal.
54. Como usuario, quiero que al guardar se compruebe la key y vea «Key válida» o «Key inválida (401)».
55. Como usuario, quiero que, sin red, la key se guarde igual y se me avise de que no se pudo comprobar.
56. Como usuario, quiero que la key nunca se muestre entera después de guardarla, y poder reemplazarla o borrarla.
57. Como usuario, quiero elegir el modelo predeterminado en Ajustes.
58. Como usuario, quiero que, si ejecuto un comando sin key guardada, el resultado diga «Configura tu key de Anthropic» y Enter abra Ajustes en la sección IA.
59. Como usuario, quiero que Zapdos nunca envíe a un modelo un parámetro que este rechaza, para no ver errores 400 evitables.
60. Como usuario, quiero que el esfuerzo «Predeterminado» no envíe nada y el modelo use el suyo.

### Ajustes

61. Como usuario, quiero una fila «Ajustes» en el launcher.
62. Como usuario, quiero abrir Ajustes con ⌘, mientras el launcher está abierto.
63. Como usuario, quiero seguir abriendo Ajustes desde el icono de estado.

### Primer arranque

64. Como usuario nuevo, quiero encontrar tres comandos de ejemplo: «Mejorar redacción», «Explicar de forma simple» y «Traducir al inglés», todos sobre `{selection}`, para probar Zapdos en cuanto guarde mi key.
65. Como usuario, quiero poder editar o borrar los comandos de ejemplo como cualquier otro.
66. Como usuario, quiero que los comandos de ejemplo no vuelvan a aparecer después de borrarlos.

### Archivo `commands.toml`

67. Como usuario avanzado, quiero que `commands.toml` siga siendo el almacén y que pueda editarlo a mano, con recarga en caliente.
68. Como usuario avanzado, quiero que los cambios que haga la app conserven mis comentarios y el orden del archivo.
69. Como usuario avanzado, quiero que un `commands.toml` con la sintaxis v1 (`input`, `{{input}}`, `[[provider]]`) dé un error que diga qué cambiar.
70. Como usuario, quiero que, si el toml queda inválido por una edición a mano, el editor no lo sobrescriba y me indique la línea del error.

## Implementation Decisions

**Registro de modelos (core):**
- Un toml embebido en el binario declara, por modelo: id de API, nombre visible, proveedor y opciones admitidas (niveles de esfuerzo de razonamiento ofrecidos y si acepta `temperature`).
- Entradas iniciales: `claude-opus-5-5`, `claude-sonnet-5-5` y `claude-haiku-5-5`. Las tres con proveedor Anthropic, esfuerzos `low`/`medium`/`high` y sin `temperature`.
- Expone listar modelos, buscar por id y traducir un id de Raycast a un id del registro.

**Esquema de `commands.toml` (core, `config`):**
- `[[command]]` lleva `id`, `title`, `prompt`, `model` (opcional: sin él usa el modelo predeterminado), `effort` (opcional: `low`/`medium`/`high`), `output` (`paste`|`copy`), `hotkey` (opcional) y `keywords`.
- Se eliminan `input`, `provider`, `temperature`, `system` y el marcador `{{input}}`. También desaparece la sección `[[provider]]`.
- Una sección de ajustes guarda `default_model`.
- Al cargar se valida que el `model` exista en el registro y que `effort` sea admitido por él. Un error señala la línea, como hoy.
- La sintaxis v1 da un error que nombra la sustitución.
- Las escrituras se hacen con `toml_edit`, preservando comentarios: crear, actualizar, duplicar y borrar comandos, y fijar el modelo predeterminado y los atajos. Todas pasan por el `ConfigHandle` existente, para que la recarga en caliente y `rearm_shortcuts` sigan siendo el único punto de rearme.

**Marcadores (core):**
- Un parser de prompt con la sintaxis de Raycast devuelve los marcadores que usa: `{selection}`, `{clipboard}` y `{argument name="…"}`, este último con `default` opcional como en Raycast si el formato lo trae.
- Otros marcadores entre llaves se tratan como texto literal y se reportan como «no admitidos» al importar.
- El renderizado sustituye cada marcador por su valor. Un valor vacío detiene la invocación con un aviso que nombra el marcador.

**Captura al ejecutar (core, `invocation`):**
- El `Launch` actual, que captura al abrir, se divide en dos pasos:
  1. Abrir: solo registra el destino (app y ventana), sin leer nada.
  2. Ejecutar: lee únicamente lo que piden los marcadores del comando.
- Si el comando pide la selección y la lectura por accesibilidad falla: se oculta la ventana, el teclado vuelve al destino, se hace la copia simulada con snapshot y restauración del clipboard, y se muestra la vista de resultado.
- La caché de estrategia por bundle id y las protecciones existentes se mantienen: destino protegido, secure input y modificadores pulsados.

**Apertura del launcher (app):**
- El atajo muestra la ventana y la hace clave sin esperar a ninguna captura. Solo consulta el destino, que es rápido y no requiere accesibilidad.
- El log mantiene `visible_ms`.
- Se elimina la vista previa de la entrada en el launcher. La sustituye la descripción de lo que el comando resaltado leerá («Usa: selección, clipboard»).

**Adapter Anthropic (core, `llm`):**
- Envía `output_config.effort` solo cuando el comando fija un esfuerzo, y nunca envía `temperature`. El registro decide qué se puede enviar.
- El adapter compatible con OpenAI queda en el código sin uso (ADR-0004).

**Import/export Raycast (core):**
- Funciones puras de JSON a comandos y de comandos a JSON, con un plan de conflictos. La UI decide cada conflicto, y la aplicación del plan es atómica: o se escribe el toml completo o nada.
- Al exportar se escriben los campos de Raycast (`title`, `prompt`, `model`, `outputBehavior`, `creativity: "none"`) y, para el viaje de ida y vuelta, campos extra de Zapdos que Raycast ignora: esfuerzo y atajo.
- El mapeo de `outputBehavior` y de los ids de modelo de Raycast vive junto al registro.

**Launcher (UI + app):**
- Filas fijas: «Crear comando», «Importar comandos», «Exportar comandos» y «Ajustes», buscables con el mismo fuzzy.
- ⌘K sobre un comando: Editar, Duplicar, Exportar, Eliminar.
- Campos de argumentos en línea, con Tab y Enter.
- El editor de comandos es una vista más de la ventana única: launcher, editor y vista de resultado. Escribir `{` abre el menú de marcadores.
- Las órdenes Tauri nuevas son las de crear, editar, borrar, importar y exportar comandos. Delegan en core; la UI nunca escribe el toml.

**Ajustes:**
- La sección «Proveedores» pasa a llamarse «IA»: key de Anthropic (guardar, validar con `GET /v1/models`, borrar) y selector de modelo predeterminado.
- La key sigue sin llegar al WebView: se guarda en el llavero (service `zapdos`, account `anthropic`) y solo vuelve su estado (guardada, válida, inválida).
- «Atajos» se conserva, con el launcher y los comandos.

**Primer arranque:**
- El `commands.toml` sembrado incluye los tres comandos de ejemplo y el modelo predeterminado. Solo se escribe si el archivo no existe (comportamiento de `seed`), así que borrar los ejemplos es definitivo.

## Testing Decisions

- **Qué es un buen test:** comprueba el comportamiento observable a través de la interfaz pública del módulo, no su implementación. Ejemplos: qué se envía al proveedor, qué texto se pega, qué queda en el toml, qué ve el usuario. Ningún test depende de nombres internos ni del orden de llamadas privadas.
- **Seam 1, motor de invocación de core con puertos falsos.** Prior art: los 39 tests de `invocation`. Cubre:
  - abrir sin capturar;
  - leer solo lo que piden los marcadores;
  - aviso y ningún envío con un marcador vacío;
  - respaldo a la copia simulada con restauración del clipboard;
  - esfuerzo enviado u omitido según el registro;
  - ningún `temperature`;
  - destino protegido.
- **Seam 2, módulo `config` de core (puro).** Prior art: los 21 tests de `config` (parseo con línea de error, `toml_edit` que preserva comentarios, `seed`). Cubre:
  - esquema nuevo;
  - error explicativo con la sintaxis v1;
  - validación contra el registro;
  - crear, editar, duplicar y borrar preservando comentarios;
  - import del JSON de ejemplo de Raycast (`improve-writing.json`);
  - conflictos y su aplicación atómica;
  - export y viaje de ida y vuelta;
  - semilla con los tres ejemplos;
  - parser de marcadores.
- **Seam 3, e2e de macOS (`scripts/e2e-fase2.sh`, `scripts/e2e-icono.sh`).** Prior art: los 17 casos de `e2e-fase2` y los 120 de `e2e-icono`, conducidos con ganchos de depuración. Cubre:
  - p95 < 200 ms en 20 aperturas, desde el atajo hasta visible y con teclado, con TextEdit, Chrome y VS Code al frente;
  - comando con `{selection}` y con `{clipboard}`;
  - aviso sin selección;
  - crear, editar y borrar desde el launcher, mediante ganchos de depuración, porque escribir con System Events no llega al panel;
  - importar el JSON de ejemplo y exportar;
  - cambiar el atajo del launcher en Ajustes y usarlo.
  
  La escritura real con el teclado queda como prueba manual en `TESTING.md`.
- **Tests de UI (vitest):** solo donde hay prior art (`keys`, `recorder`). El parser del `{` en el prompt puede reutilizar ese estilo si vive en TS; si vive en core, se prueba allí.
- **Adapter Anthropic:** se prueba en sus tests existentes (8), con un servidor HTTP local: forma del cuerpo con y sin `effort`, y validación de la key con `GET /v1/models` (200, 401 y sin red).

## Out of Scope

- Marcadores `{snippet}` y `{browser-tab}`, y extensiones con `@`.
- Modelos fuera del registro, proveedores personalizados, OpenAI, Gemini y Ollama. El registro los añadirá en versiones futuras.
- Icono por comando, highlight edits (diff del resultado), tags y esfuerzos `xhigh`/`max`.
- Quick AI y chat.
- Sincronizar comandos entre equipos.
- Otro almacén de keys que evite el diálogo «Always Allow» tras cada actualización con la firma auto-firmada.
- Windows (segunda entrega, igual que en la v1).

## Further Notes

- Falta confirmar qué ids usa Raycast para los modelos Claude en el campo `model`: el JSON de ejemplo trae uno de Gemini. Antes de cerrar el mapeo de importación, exportar un comando de Claude desde Raycast y fijar la tabla. Mientras tanto, cualquier id desconocido pasa al modelo predeterminado con aviso, así que no bloquea.
- Ticket 06 de `zapdos-v1` (e2e de OpenAI): no aplica tras ADR-0004.
- Ticket 16 de `zapdos-v1` (verificación manual de la v1): sus comprobaciones de icono y ventana siguen valiendo. Las de captura al abrir quedan sustituidas por las de esta spec.
- Datos de la API verificados en la documentación de Claude:
  - Opus 5.5, Sonnet 5.5 y Haiku 5.5 admiten `output_config.effort` de `low` a `max`.
  - El nivel por defecto es `medium` en Opus y Haiku, y `high` en Sonnet.
  - `temperature` con un valor no por defecto devuelve 400.
