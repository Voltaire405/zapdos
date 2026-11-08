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
La lista fija de modelos que Zapdos ofrece, con las opciones que admite cada uno. Viene con cada versión de la app; el usuario no la amplía.
_Avoid_: catálogo, lista de modelos, model list

**Modelo predeterminado**:
El modelo que usa un comando que no elige uno propio, fijado en Ajustes.
_Avoid_: modelo por defecto, default model

**Esfuerzo de razonamiento**:
Cuánto razona el modelo antes de responder, elegido por comando entre los niveles que el registro admite para su modelo.
_Avoid_: reasoning effort, creatividad, temperatura

**Marcador**:
Un hueco del prompt que se rellena al ejecutar el comando: `{selection}`, `{clipboard}`, `{selection|clipboard}` (una **Fuente** a elegir) o `{argument}`. Si un marcador queda vacío, el comando no se envía.
_Avoid_: placeholder, variable, fuente de entrada

**Fuente**:
De dónde sale el texto de un marcador `{a|b}`: la selección o el clipboard. El launcher la muestra como radios; la primera del marcador es la predeterminada (y la única que usa el atajo de un comando). Solo se lee la elegida.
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

**Pegar**:
Devolver el foco al destino e insertar el resultado en su cursor, de modo que reemplaza la selección si sigue marcada. Después se restaura el clipboard del usuario.
_Avoid_: reemplazar, inyectar, replace

### Superficies

**Launcher**:
Vista de búsqueda de la ventana de Zapdos para elegir un comando y escribir sus argumentos. Desde él también se crean, editan, importan y exportan comandos.
_Avoid_: paleta de comandos, spotlight, buscador

**Editor de comandos**:
Vista del launcher con el formulario de un comando: nombre, prompt, modelo, esfuerzo de razonamiento, acción primaria y atajo.
_Avoid_: formulario, create command

**Vista de resultado**:
Vista de la ventana de Zapdos que muestra el stream y el resultado, con Enter para la acción primaria y ⌘K para el menú de acciones.
_Avoid_: panel de resultado, panel flotante, popup

**Menú de acciones**:
Lista que abre ⌘K sobre un resultado: Pegar, Copiar respuesta, Reintentar y Copiar entrada.
_Avoid_: action panel, menú contextual

**Icono de estado**:
La presencia permanente de Zapdos en la barra de menús o el área de notificación, con su menú y su estado (`idle`, `running`, `paused`, `attention`).
_Avoid_: tray, bandeja, status item
