# Spec: Borradores y seams del launcher

Status: ready-for-agent
Integration branch: `spec/launcher-seams` (worktree `../zapdos-launcher-seams`, base `main` d7d453f)
Decisiones de dominio: `GLOSSARY.md` (**Borrador**, nuevo; **Resultado pendiente**, **Launcher**, **Editor de comandos**). ADR-0001, ADR-0003 y ADR-0005 siguen vigentes.
Origen: revisión de arquitectura del 2026-11-08, candidatos 2, 3, 4 y 5 (el candidato 1, «Pegar en el Destino», ya está en `main`).

## Problem Statement

El editor de comandos atrapa al usuario. Si tiene cambios sin guardar, Esc abre un diálogo de confirmación. Los atajos del launcher, del historial y de los comandos se bloquean con el aviso «Guarda o descarta los cambios del editor…». Aunque el editor no tenga cambios, el atajo del launcher vuelve a él en vez de abrir la búsqueda. Para atender otra cosa el usuario tiene que decidir antes qué hace con lo que estaba escribiendo, y si descarta, lo pierde.

Cada atajo decide además a su manera qué hacer con la ventana. El del launcher reabre el Resultado pendiente y vuelve al editor; el del historial no hace ninguna de las dos cosas. Esa lógica está repetida y ya provocó arreglos en los llamadores.

Para quien mantiene Zapdos:

- **El launcher se reparte entre lenguajes y módulos.** Las filas fijas se identifican con siete ids de texto definidos por duplicado en Rust y TS. Lo que el usuario elige viaja como una tupla de cadenas, y el pegado desde el historial va disfrazado de «argumentos».
- **Las filas se arman sin tests.** Las filas que el usuario ve (fijas, secciones, recientes) se arman fuera del módulo del launcher de core, sin tests.
- **La navegación de listas está escrita cinco veces.** Cada menú reescribe ↑/↓/Enter/Esc y ya se comportan distinto: el launcher se detiene al llegar al extremo y los menús dan la vuelta.

## Solution

El editor deja de atrapar al usuario. Al salir con Esc o con cualquier atajo, lo que tenía sin guardar queda como **Borrador**. Hay un Borrador por comando editado y uno para el comando nuevo; se guardan en disco y duran hasta que se guardan o se descartan. El launcher los muestra en una sección «Borradores», encima de las sugerencias, y Enter («Abrir borrador») los retoma en el editor. Así ningún atajo vuelve a quedar bloqueado y nada se pierde.

Todos los atajos que abren la ventana siguen una sola regla:
- si la ventana está visible, se cierra;
- si no, cada atajo abre su vista: el del launcher reabre el Resultado pendiente si lo hay, o abre la búsqueda; el del historial abre el historial y reemplaza el pendiente, como cualquier Invocación nueva (el Chat sigue y se retoma con Tab).

Todas las listas (launcher, ⌘K, historial, Notes, menú de marcadores del editor) se navegan igual: ↑/↓ se detienen al llegar al extremo.

Por dentro:
- El módulo launcher de core entrega las filas finales de una búsqueda, cada una con su tipo y su acción de Enter.
- Lo que el usuario elige viaja como un tipo, no como cadenas.
- Un solo reducer de menú en la UI lleva la navegación, el filtro y el paso de confirmar.

## User Stories

1. Como usuario que edita un comando, quiero que Esc me devuelva al launcher sin preguntar, para no detenerme a decidir qué hacer con mis cambios.
2. Como usuario que edita un comando, quiero que mis cambios sin guardar queden como Borrador al salir con Esc, para retomarlos después.
3. Como usuario que edita un comando, quiero que el atajo del launcher abra la búsqueda aunque el editor tenga cambios, para buscar otra cosa sin perder lo escrito.
4. Como usuario que edita un comando, quiero que el atajo de un comando lo ejecute aunque el editor tenga cambios, para no tener que guardar antes.
5. Como usuario que edita un comando, quiero que el atajo del historial del portapapeles abra el historial aunque el editor tenga cambios, para pegar algo sin perder el borrador.
6. Como usuario, quiero que el atajo del launcher abra la búsqueda aunque el editor esté abierto sin cambios, para no tener que salir del editor primero.
7. Como usuario, quiero ver mis borradores en la sección «Borradores», encima de las sugerencias, al abrir el launcher, para recordar qué dejé a medias.
8. Como usuario, quiero que cada fila de borrador lleve la etiqueta «Borrador», para distinguirla del comando ya guardado.
9. Como usuario, quiero que Enter sobre un borrador diga «Abrir borrador» y lo abra en el editor con mis cambios, para seguir donde lo dejé.
10. Como usuario, quiero encontrar un borrador al buscar por su título, para llegar a él sin bajar por la lista.
11. Como usuario, quiero descartar un borrador con ⌘K → Descartar borrador, para limpiar lo que ya no quiero.
12. Como usuario, quiero que guardar el comando elimine su borrador, para que no quede un duplicado en el launcher.
13. Como usuario, quiero que mis borradores sigan ahí después de cerrar y volver a abrir Zapdos, para no perder trabajo por un reinicio.
14. Como usuario, quiero tener a la vez un borrador por cada comando que dejé a medias, para editar varios sin que uno pise a otro.
15. Como usuario, quiero un borrador para el comando nuevo que empecé a crear, para terminarlo después.
16. Como usuario, quiero que «Editar» sobre un comando con borrador retome el borrador, para no empezar de nuevo desde lo guardado.
17. Como usuario que borró un comando del que tenía borrador, quiero que el borrador siga como borrador de un comando nuevo, para no perder lo escrito.
18. Como usuario que editó a mano en `commands.toml` un comando del que tenía borrador, quiero que guardar el borrador sobrescriba el comando, para que gane lo último que hice en el editor.
19. Como usuario, quiero que salir de un editor sin cambios no deje ningún borrador, para que el launcher no se llene de filas vacías.
20. Como usuario con un Resultado pendiente, quiero que el atajo del launcher lo reabra, como hasta ahora.
21. Como usuario con un Resultado pendiente, quiero que el atajo del historial abra el historial, para pegar lo que pedí aunque se reemplace el pendiente.
22. Como usuario que abrió el historial sobre un pendiente, quiero retomar el Chat con Tab desde el launcher, para no perder la conversación.
23. Como usuario, quiero que cualquier atajo de la ventana la cierre si ya está visible, para que todos se comporten igual.
24. Como usuario, quiero que ↑/↓ se detengan al llegar al primer o al último elemento en todas las listas, para no saltar al otro extremo sin querer.
25. Como usuario del menú ⌘K, del historial, de Notes o del menú de marcadores, quiero que Enter, Esc y la búsqueda funcionen igual en todos, para no aprender cada menú por separado.
26. Como usuario, quiero que el paso de confirmar (p. ej. eliminar) se comporte igual en todos los menús, para que Esc lo cancele siempre de la misma forma.
27. Como usuario del launcher, quiero que las filas fijas (Zapdos Notes, Historial del portapapeles, Crear, Importar, Exportar, Ajustes) sigan apareciendo donde están hoy, para que el cambio interno no me mueva nada.
28. Como usuario del launcher, quiero que las secciones «Sugerencias» y «Comandos» sigan saliendo solo con la búsqueda vacía y algo ya usado, como hasta ahora.
29. Como mantenedor, quiero que las filas que ve el usuario salgan de un solo módulo con tests, para cambiar el orden o las secciones en un solo lugar.
30. Como mantenedor, quiero que la UI no conozca los ids de las filas fijas, para añadir una fila sin tocar dos lenguajes a la vez.
31. Como mantenedor, quiero que lo que el usuario elige llegue tipado, para que una elección mal formada falle al deserializarla y no en una cadena de ifs.
32. Como mantenedor, quiero una sola regla para lo que hace cada atajo según el estado de la ventana, probada con una tabla, para que un atajo nuevo no repita el bug del pendiente.
33. Como mantenedor, quiero una sola navegación de listas probada sin React, para que el próximo menú no la reescriba.

## Implementation Decisions

**Orden de entrega:** (1) apertura compartida y Borradores; (2) elección tipada; (3) filas en core; (4) navegación de listas. Cada entrega deja `main` funcionando.

### 1. Apertura compartida y Borradores

- **Borradores en core.** Un almacén nuevo en `zapdos-core`, junto a `commands.toml`, como `clipboard::Store` y las notas. Interface: listar, leer por clave, guardar, descartar. La clave es el id del comando editado, o una clave fija para el comando nuevo. El contenido es el `config::Draft` actual más su título para la fila. Escribe de forma atómica y tolera un archivo ilegible (sin borradores, con aviso en el log).
- **Al salir del editor:** si el formulario difiere de lo guardado, se escribe el Borrador; si no, no se escribe nada (y se borra el que hubiera, si el formulario volvió a coincidir con lo guardado).
- **Al guardar el comando** se descarta su Borrador. Si el comando ya no existe en `commands.toml`, guardar lo crea como comando nuevo. Si cambió a mano, el Borrador lo sobrescribe.
- **Abrir el editor** sobre un comando con Borrador, o «Crear comando» con el Borrador de comando nuevo, carga el Borrador.
- **Lo que desaparece:** el diálogo de confirmación del editor, el aviso «Guarda o descarta los cambios del editor…», el bloqueo de los atajos de comando por «editor sin guardar» y el estado `UNSAVED`. `EDITING` deja de hacer que el atajo del launcher vuelva al editor.
- **Una sola decisión de atajo en la app:** una función pura que recibe qué atajo se pulsó (launcher, historial; los de comando siguen su camino) y el estado (ventana visible, Invocación viva con Resultado pendiente, editor abierto con o sin cambios) y devuelve qué hacer:
  - visible → cerrar;
  - launcher con pendiente → reabrir;
  - si no, abrir la vista del atajo, dejando antes el editor como Borrador si tenía cambios.

  `launcher::toggle` y `clipboard::toggle` pasan a ser adapters finos sobre ella.
- **El atajo del historial reemplaza el Resultado pendiente.** Es el comportamiento actual y el del glosario; queda documentado y deja de figurar como bug.

### 2. Elección tipada

- Lo que el usuario elige en el launcher pasa a ser un enum serializado con una variante por tipo:
  - ejecutar comando (id, argumentos, fuente);
  - abrir Zapdos Notes;
  - pegar una entrada del Historial (id de la entrada; acción: pegar, texto plano o copiar);
  - crear, importar, exportar, ajustes;
  - abrir Borrador (clave).
- `pick_and_run` despacha por variante en lugar de comparar ids.
- Cada fila enviada a la UI lleva su tipo y la etiqueta de su acción de Enter. La UI deja de conocer los ids de las filas fijas. La unión de TS se escribe una vez a mano, espejo del enum.
- Que la fila del historial abra su vista sigue resolviéndose en la UI. Ahora lo decide el tipo de la fila, no su id.

### 3. Filas en core

- El módulo launcher de core entrega, para una búsqueda, la lista final de filas: comandos, filas fijas, Borradores, secciones («Borradores», «Sugerencias», «Comandos»), recientes y ranking. Recibe los comandos, los Borradores, los recientes y los atajos de las filas fijas. No hace E/S.
- La app solo serializa esas filas y lee y escribe `recents.json` y los Borradores.
- Con la búsqueda vacía, los Borradores van primero, en su propia sección. Al buscar, se rankean por título junto con lo demás.

### 4. Navegación de listas

- Una función pura de navegación en `keys.ts`: ↑/↓ se detienen al llegar al extremo, y Enter y Esc salen como efecto. La usa el reducer del launcher que ya existe.
- Un reducer de menú, también puro, encima de esa función: elemento resaltado, filtro y paso de confirmar.
- `Popup` lo usa y maneja sus propias teclas. Cada vista (⌘K del launcher y del chat, historial, Notes, menú de marcadores del editor) solo le pasa los items y `onPick`.
- El tipo de tecla deja de estar duplicado: hoy está en `keys.ts` y en `clipboardState.ts`.

## Testing Decisions

- **Qué es un buen test aquí:** pasa por el interface del módulo y comprueba el comportamiento que ve el usuario (qué filas y en qué orden, qué hace un atajo, qué queda en disco, qué elemento queda resaltado), nunca su estructura interna.
- **Seams (acordados con el usuario):**
  1. **Módulo launcher de core** (`cargo test -p zapdos-core`): filas para búsqueda vacía y con texto, posición de las fijas, sección de Borradores, secciones solo con algo usado, filas tras borrar un comando. Prior art: los 6 tests actuales del módulo (`rank`, `suggestions`, `Recents`).
  2. **Almacén de Borradores en core**, con una carpeta temporal: guardar y listar, uno por comando más el nuevo, descartar, sobrevivir a recargar, archivo ilegible. Prior art: los tests de `clipboard::Store` y de `notes`.
  3. **Decisión de atajo en la app** (`cargo test -p zapdos`), con una tabla de casos:
     - visible → cerrar;
     - launcher con pendiente → reabrir;
     - historial con pendiente → historial;
     - editor con cambios → Borrador y vista del atajo;
     - editor sin cambios → vista del atajo, sin Borrador.

     Hoy el crate de la app no tiene tests de esto; este es el primero.
  4. **Reducer de menú en TS** (`pnpm --dir app/ui test`): detenerse en los extremos, filtro que reinicia el resaltado, confirmar y cancelar con Esc, Enter con lista vacía. Prior art: `keys.test.ts`.
- **Lo que ya existe y debe seguir verde:** los tests de `keys.test.ts` (la navegación del launcher no cambia de comportamiento) y los e2e `editor` y `launcher` de `scripts/e2e-fase2.sh`. Los casos del e2e `editor` que esperan el aviso de «editor sin guardar» o el diálogo de confirmación pasan a esperar el Borrador.
- **e2e, a discreción y desechables:** un caso que salga del editor con cambios por un atajo, vea la fila «Borrador» y la abra; un caso de reinicio que conserve el Borrador.

## Out of Scope

- **Un módulo dueño del modo de la ventana.** Los atómicos `EDITING` y `BACK_TO_LAUNCHER` siguen donde están; solo la decisión de atajo se concentra.
- **Generar los tipos de TS desde Rust.** La unión de TS se mantiene a mano.
- **Varios Borradores de comandos nuevos a la vez:** solo hay uno.
- **Borradores de Notas, Ajustes o el Chat.**
- **Que el Resultado pendiente sobreviva a abrir el historial.**
- **Cambiar el ranking o las reglas de secciones existentes**, más allá de añadir «Borradores».

## Further Notes

- El editor ya tiene su modelo de formulario (`config::Draft` en Rust, `draft.ts` en TS), pero no lleva el id del comando. Por eso el Borrador se guarda con esa clave aparte.
- `docs/agents/design-system.md` rige el aspecto de la sección y de la etiqueta «Borrador» (estética Raycast en acrílico). Hay que leerlo antes de tocar `app/ui`.
- Hay que actualizar `TESTING.md` con los tests nuevos y con los casos del e2e `editor` que cambian.
- **Historias 3, 5 y 6 frente a la 23 (revisión):** con el editor a la vista, un atajo de la ventana (launcher o historial) deja el Borrador y abre su vista directamente, sin cerrarla. Con cualquier otra vista visible, el atajo sigue cerrando la ventana (23).
- **Menú de marcadores del editor (revisión):** no usa `Popup`; sí comparte `navigate` (↑/↓ se detienen, Enter, Esc). `Popup` toma las teclas de la ventana y trae su propio filtro, y el menú de marcadores deja el foco en el textarea (lo que se escribe sigue entrando en el prompt) y lleva dentro el campo para nombrar el argumento. Usarlo cambiaría el comportamiento, así que se queda como está.
