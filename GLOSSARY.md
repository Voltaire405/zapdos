# Zapdos

Utilidad residente de escritorio (macOS y Windows) que ejecuta comandos de IA sobre texto de la app activa y deja el resultado listo para pegarlo donde estaba el usuario.

## Language

### Comandos y configuración

**Comando**:
Una transformación de IA con nombre: prompt con marcadores, modelo, esfuerzo de razonamiento y acción primaria. El usuario lo crea, edita, importa y exporta desde el launcher.
_Avoid_: AI command, acción, extensión

**Proveedor**:
El servicio que sirve los modelos del registro (hoy solo Anthropic). Está disponible cuando el usuario guarda su key en Ajustes.
_Avoid_: backend, servicio

**Registro de modelos**:
Los modelos que Zapdos ofrece, el más reciente de cada **Línea de modelos**, con las opciones que admite cada uno. Se actualiza solo desde el **Proveedor**; cada versión de la app trae uno de respaldo y el usuario no lo amplía.
_Avoid_: catálogo, lista de modelos, model list

**Línea de modelos**:
La familia a la que pertenece un modelo según el Proveedor: Opus, Sonnet, Haiku, Fable… Lo configurado con un modelo pasa solo al más reciente de su línea.
_Avoid_: familia, gama, tier

**Modelo predeterminado**:
El modelo que usa un comando que no elige uno propio, fijado en Ajustes.
_Avoid_: modelo por defecto, default model

**Esfuerzo de razonamiento**:
Cuánto razona el modelo antes de responder: Bajo, Medio o Alto, entre los que el registro admite para su modelo. Siempre es un nivel concreto; el **Esfuerzo predeterminado**, fijado en Ajustes (Medio si no se elige), es con el que empiezan el chat y los comandos nuevos, y el que usa un comando sin esfuerzo propio.
_Avoid_: reasoning effort, creatividad, temperatura

**Marcador**:
Un hueco del prompt que se rellena al ejecutar el comando: `{selection}`, `{clipboard}`, `{selection|clipboard}` (una **Fuente** a elegir) o `{argument}`. Una imagen copiada también llena `{clipboard}`: va adjunta al prompt. Si un marcador queda vacío, el comando no se envía.
_Avoid_: placeholder, variable, fuente de entrada

**Fuente**:
De dónde sale el valor de un marcador `{a|b}`: la selección o el clipboard. El launcher la muestra como radios; la primera del marcador es la predeterminada (y la única que usa el atajo de un comando). Solo se lee la elegida.
_Avoid_: origen, input source

**Entrada**:
Los valores con que se rellenaron los marcadores de una invocación.
_Avoid_: input, texto capturado

**Argumento**:
Texto con nombre que el usuario escribe en el launcher para un comando cuyo prompt tiene un marcador `{argument}`. Un comando puede pedir varios.
_Avoid_: parámetro, query

**Acción primaria**:
Lo que hace Enter sobre un resultado: pegar (por defecto) o copiar. Se configura por comando con `output`.
_Avoid_: modo de salida, output mode, replace

### Invocación

**Invocación**:
Una ejecución de un comando, desde el atajo hasta pegar, copiar o descartar el resultado.
_Avoid_: ejecución, run, sesión

**Destino**:
La app y la ventana que estaban activas justo antes de que Zapdos tomara el foco, y a las que se devuelve el foco para pegar.
_Avoid_: target, app activa, ventana de origen

**Selección**:
El texto marcado en el destino en el momento de la captura.
_Avoid_: texto seleccionado, highlight

**Captura**:
Leer del destino la selección o el clipboard que piden los marcadores del comando elegido, al ejecutarlo.
_Avoid_: lectura, grab

**Estrategia de lectura**:
El método con el que se obtuvo la selección: accesibilidad del SO o copia simulada.
_Avoid_: método, vía

**En vuelo**:
Estado de una invocación mientras su stream del LLM está activo. Solo puede haber una en vuelo.
_Avoid_: en curso, running, activa

**Resultado**:
El texto completo que devolvió el LLM para una invocación, ya post-procesado.
_Avoid_: respuesta, output, completion

**Resultado pendiente**:
El único resultado terminado que nadie ha pegado, copiado ni descartado. Sobrevive a que la ventana se oculte y lo reemplaza la siguiente invocación.
_Avoid_: último resultado, historial

**Chat**:
La conversación con el modelo que muestra la vista de chat (Quick AI). Un comando es su primer turno; el usuario puede seguir escribiendo con todo el historial. Se retoma desde el launcher con Tab y se limpia tras `chat_ttl_min` minutos sin actividad (5 por defecto, en Ajustes → Tiempos). Un comando nuevo la reemplaza; «Nuevo chat» (⌘N) la vacía y conserva el modelo y el esfuerzo. Su modelo y su esfuerzo de razonamiento se cambian en cualquier momento (⇧⌘M, ⇧⌘U o clic en la cabecera) y valen para los siguientes turnos. Solo vive en memoria.
_Avoid_: historial, sesión, conversación guardada

**Pegar**:
Devolver el foco (y el teclado) al destino e insertar el resultado o una entrada del **Historial del portapapeles** en su cursor, de modo que reemplaza la selección si sigue marcada. Después se restaura el clipboard del usuario, salvo al pegar desde el historial, donde lo pegado se queda en el clipboard. Si el destino está protegido o el teclado no vuelve, no se pega.
_Avoid_: reemplazar, inyectar, replace

### Superficies

**Launcher**:
Vista de búsqueda de la ventana de Zapdos para abrir una aplicación por nombre o elegir un comando y escribir sus argumentos. Desde él también se crean, editan, importan y exportan comandos.
_Avoid_: paleta de comandos, spotlight, buscador

**Editor de comandos**:
Vista del launcher con el formulario de un comando: nombre, prompt, modelo, esfuerzo de razonamiento, acción primaria y atajo.
_Avoid_: formulario, create command

**Borrador**:
Los cambios sin guardar de un **Editor de comandos** que se dejó, por Esc o por cualquier atajo. Hay uno por comando editado, uno para el comando nuevo y uno por cada comando que se duplica (la copia; al abrirlo, Enter la reabre como copia). Cerrar la ventana con un atajo estando el editor con cambios también lo deja. Sobrevive a cerrar Zapdos hasta que se guarda o se descarta. El launcher los muestra en la sección «Borradores», encima de las sugerencias, y Enter lo reabre en el editor.
_Avoid_: draft, cambios pendientes, sin guardar

**Vista de chat**:
Vista de la ventana de Zapdos con el **Chat**: cabecera con atrás, mensajes (el resultado de un comando es el primero) y una barra con el campo de mensaje. Enter con el campo vacío ejecuta la acción primaria sobre la última respuesta; con texto, lo envía. ⌘K abre el menú de acciones. Esc retrocede al launcher (o oculta la ventana si no se llegó desde él) y Tab, desde el launcher, avanza hasta ella.
_Avoid_: vista de resultado, panel de resultado, panel flotante, popup

**Menú de acciones**:
Lista con búsqueda que abre ⌘K sobre el chat: Pegar respuesta, Copiar respuesta, Reintentar y Copiar entrada; y Nuevo chat, Cambiar modelo… y Cambiar esfuerzo de razonamiento…
_Avoid_: action panel, menú contextual

**Zapdos Notes**:
Ventana de notas siempre al frente, aparte de la del launcher: una **Nota** a la vez en un editor markdown con estilo en vivo, que se guarda sola. Se abre y se oculta con su atajo (⌥⌘N por defecto, `[notes] hotkey`; sin él si otro atajo ya lo usa), desde el icono de estado o con la fila «Zapdos Notes» del launcher. ⌘K abre sus acciones y ⌘P explora las notas. Mientras se ve la ventana del launcher se aparta y vuelve al ocultarse esta, sin quitarle el teclado al destino.
_Avoid_: bloc de notas, scratchpad, Raycast Notes

**Nota**:
Un archivo markdown de la carpeta `notes/` junto a `commands.toml`, con id estable; su título es su primera línea. Se puede fijar; borrarla la lleva a «Notas borradas», de donde se restaura durante 30 días.
_Avoid_: documento, apunte, memo

**Historial del portapapeles**:
Las copias del usuario de los últimos 7 días (500 como máximo; las fijadas no caducan): texto, enlaces, correos, imágenes y archivos, cada una con todos sus tipos para volver a pegarla tal cual. Vive en la carpeta `clipboard/` junto a `commands.toml`, sin cifrar. No guarda lo que una app marca como secreto o temporal (nspasteboard.org) ni las escrituras de Zapdos (copia simulada, restauración, pegado). Es una vista del launcher (su fila o el atajo opcional `[clipboard] hotkey`): Enter pega en el **Destino** y lo pegado se queda en el clipboard, ⌘↵ copia, ⇧↵ pega como texto plano y ⌘K abre sus acciones (Quick Look, Mostrar en Finder, Fijar, Eliminar).
_Avoid_: clipboard history, portapapeles (a secas), historial de copias

**Icono de estado**:
La presencia permanente de Zapdos en la barra de menús o el área de notificación, con su menú y su estado (`idle`, `running`, `paused`, `attention`).
_Avoid_: tray, bandeja, status item
