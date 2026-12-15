# User stories

Las **historias de usuario (HU)** de `docs/historias/` son la **fuente de la verdad** de cómo debe comportarse el sistema. Se escriben con `/elicitar-historias`, que pregunta al usuario lo que no puede inferir y registra las respuestas como criterios.

Cada archivo de HU cubre un sistema o módulo, no una funcionalidad: una **Intención**, un **Mapa** de historias `HU-NN`, criterios de aceptación numerados por historia, y las secciones *Fuera de alcance* y *Preguntas abiertas*. Los términos de dominio nuevos van al glosario del repo.

## Fuente de la verdad

Cuando algo contradice a una HU sobre el comportamiento, gana la HU:

- **El código y los tests** que se comportan distinto de un criterio son un defecto, aunque existieran antes o parezcan razonables. Lo que hace el código es evidencia de lo que se construyó, nunca de lo que debió construirse.
- **Una spec o un ticket** que contradice un criterio está mal y se corrige para que coincida con la HU.
- **La propia HU** cambia solo cuando el usuario decide que el comportamiento esperado es otro: se enmienda con la skill `elicitar-historias`, y después la siguen spec, tickets, código y tests.

Cada comportamiento tiene exactamente una HU entre todos los archivos. Las demás skills nunca escriben historias propias: llaman a `elicitar-historias`, que revisa primero todas las HU existentes y amplía o enmienda la que ya cubre el comportamiento en lugar de escribir otra.

## Checkboxes

Cada criterio de aceptación lleva un checkbox: `1. [x]` implementado y verificado, `1. [ ]` pendiente.

- `elicitar-historias` no verifica los criterios contra el sistema: registra los nuevos y modifica los existentes tal como se le dan, y nunca marca ni desmarca.
- Las skills de ingeniería marcan los criterios que entregan, solo con evidencia (un test que pasa, una comprobación ejecutada, una verificación manual en la app), en el mismo commit que el trabajo. Las marcas son lo único de un archivo de HU que pueden cambiar.
- Quien confirme que un criterio marcado ya no se cumple (un bug, una regresión) lo desmarca.

## Solo lectura

Las demás skills leen los archivos de HU y dejan su texto tal como se aprobó. Un cambio de comportamiento es decisión del usuario, así que cuando el trabajo técnico destapa uno, se registra como **HU gap**:

- un caso que ningún criterio cubre,
- un criterio que no se puede construir o probar tal como está escrito,
- dos historias o criterios que se contradicen,
- una construcción que cambiaría un comportamiento que un criterio fija.

Cada HU gap nombra la historia, qué falta o qué choca, y la pregunta para el usuario. La skill que los encuentra llama a `elicitar-historias` en modo Enmienda, pasándole el archivo de HU y los gaps; los IDs se mantienen estables, y el trabajo que depende de un gap espera la respuesta. Los subagentes reportan los gaps a la sesión principal, que hace la llamada.

## Cómo encontrar la HU de un trabajo

1. Una ruta citada en la conversación, la spec o el ticket.
2. La carpeta de arriba: elegir el archivo cuyo **Mapa** cubra el trabajo. Si pueden aplicar varios, preguntar al usuario cuál.

Si ningún archivo de HU cubre el trabajo, el comportamiento aún no está fijado: llamar a `elicitar-historias` en modo Requerimiento antes de construir. Si la skill no está disponible, avisar al usuario.
