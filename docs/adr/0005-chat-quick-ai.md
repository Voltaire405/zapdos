# El resultado de un comando es el primer turno de un chat

Raycast muestra el resultado de un AI Command en su chat (Quick AI): volver a él recupera la respuesta y se puede seguir conversando. Decidimos que la vista de resultado sea esa vista de chat y que el modelo reciba todo el historial.

- El **Chat** vive en memoria en la app (`app/chat.rs`), no en `zapdos-core`: es lo que ve la vista. El historial que se envía al modelo lo mantiene la Invocación (`Conversation` en `invocation.rs`) mientras está viva; al retomar el chat con Tab, una Invocación nueva (la del launcher) arranca con ese historial (`Launch::chat`).
- El chat no sobrevive a una Invocación que lo reemplaza ni a `chat_ttl_min` minutos sin actividad. La caducidad se comprueba al abrirlo; no hay temporizador.
- Un error del proveedor ya no termina la Invocación una vez hay una respuesta (o en un chat sin comando): se puede reintentar o seguir escribiendo.
- Esc retrocede (cancela la Invocación y reabre el launcher) y Tab avanza (launcher → chat). Si la ventana no se abrió desde el launcher, Esc la oculta. El chat se conserva en ambos casos.
- ADR-0001 se mantiene: nada se pega solo; Enter con el campo vacío es la acción primaria sobre la última respuesta.

## Considered Options

- **Chat independiente de las Invocaciones**, con su propio hilo de streaming: descartada; duplicaba el pegado, el foco y la restauración del clipboard, que ya viven en la Invocación.
- **Solo mostrar la última respuesta, sin seguimiento:** descartada; no sería un chat.

## Consequences

- «Copiar entrada» solo existe si el chat viene de un comando (la entrada se guarda con el chat).
- Un comando que se interrumpe con Esc durante el stream pierde su turno: el chat conserva solo lo contestado.
