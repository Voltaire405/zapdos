# Zapdos

Utilidad residente de escritorio (macOS y Windows) que ejecuta comandos de IA sobre un texto capturado de la app activa y deja el resultado listo para pegarlo donde estaba el usuario.

## Language

### Comandos y configuración

**Comando**:
Una transformación de IA con nombre, definida en `commands.toml`: plantilla de prompt, fuentes de entrada, proveedor, modelo y acción primaria.
_Avoid_: AI command, acción, extensión

**Proveedor**:
Un endpoint de LLM configurado (Anthropic o compatible con OpenAI) al que un comando envía su prompt.
_Avoid_: backend, servicio, modelo

**Fuente de entrada**:
Origen del texto que alimenta un comando: selección, clipboard o argumento. Un comando lista varias en orden de respaldo.
_Avoid_: input source, origen

**Entrada**:
El texto de la primera fuente de entrada de un comando que no está vacía.
_Avoid_: input, texto capturado

**Argumento**:
Texto que el usuario escribe en el launcher para un comando que lo acepta.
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
Leer la selección y el clipboard del destino antes de mostrar la ventana de Zapdos.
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
Vista de búsqueda de la ventana de Zapdos para elegir un comando y, opcionalmente, escribir un argumento.
_Avoid_: paleta de comandos, spotlight, buscador

**Vista de resultado**:
Vista de la ventana de Zapdos que muestra el stream y el resultado, con Enter para la acción primaria y ⌘K para el menú de acciones.
_Avoid_: panel de resultado, panel flotante, popup

**Menú de acciones**:
Lista que abre ⌘K sobre un resultado: Paste, Copy Response, Retry y copiar la entrada.
_Avoid_: action panel, menú contextual

**Icono de estado**:
La presencia permanente de Zapdos en la barra de menús o el área de notificación, con su menú y su estado (`idle`, `running`, `paused`, `attention`).
_Avoid_: tray, bandeja, status item
