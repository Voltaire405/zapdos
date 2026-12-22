# Pruebas manuales

Comprobaciones que los tests y los scripts E2E no cubren: necesitan el teclado real, el sistema real o un canal de actualizaciones real. Recorre solo las del área que cambiaste.

Los atajos ⌃⌥ y los comandos que se citan abajo son los del `commands.toml` que genera `./scripts/e2e-fase2.sh`. Cierra cualquier otro Zapdos y abre la app de depuración con él:

```sh
open --env ZAPDOS_CONFIG=$PWD/target/e2e2/commands.toml target/debug/bundle/macos/Zapdos.app
```

## Launcher con el teclado real

Las teclas simuladas por System Events no llegan al campo de búsqueda del panel.

1. En TextEdit, escribe `hola zapdos` y selecciónalo.
2. ⌃⌥K → `may` → Return (ejecuta «Mayúsculas») → Return (pega). Queda `HOLA ZAPDOS`.
3. ⌃⌥K → `eco` → Tab → escribe un argumento → Return → Return. El argumento procesado queda en TextEdit.
4. Con un documento vacío, ⌃⌥K → `dos`: aparecen los campos `primera` y `segunda`.
   - Tab recorre búsqueda, `primera`, `segunda` y vuelve; ⇧Tab retrocede.
   - Con `primera` vacío, Return no ejecuta: el campo se marca y recibe el foco.
   - Con `hola` y `zapdos`, Return → Return deja `HOLA ZAPDOS`.
   - ⌃⌥D abre el launcher con «Dos argumentos» resaltado y el cursor en `primera`.
5. En Chrome, con `hola zapdos` seleccionado en un textarea: ⌃⌥K → `may` → Return → Return. Queda `HOLA ZAPDOS`.
6. `recents.json`, en el directorio de datos de la app, lista los comandos usados.
7. ⌘, y ↓ + Return sobre la fila «Ajustes» abren Ajustes.

## Vista de chat y pegado

- La ventana aparece en el monitor del cursor, centrada en horizontal y algo por debajo del tercio superior, también sobre una app a pantalla completa.
- Si el Destino no recupera el foco, se ve el aviso y no se pega.
- En VS Code, lanza un comando dos veces sobre una Selección: la segunda línea del log termina en `cache=copia_simulada`.

## Editor de comandos y Borradores

1. ⌃⌥K → «Crear comando» → Return: se abre el editor vacío con el foco en Nombre.
2. En el prompt, `{` abre el menú de Marcadores. ↓↑ y Return insertan el elegido; «Argumento» pide antes un nombre; Esc deja la llave escrita. El botón `{ }` abre el mismo menú.
3. Elige modelo, esfuerzo de razonamiento (solo los que admite el modelo), acción primaria y atajo. Un atajo en uso avisa y no se guarda. Abrir los desplegables no oculta la ventana.
4. ⌘Enter sin nombre o sin prompt marca el campo y no guarda; con ambos, vuelve al launcher con el comando.
5. ⌘K sobre un comando → Editar → cambia algo → Esc: vuelve sin preguntar y aparece la sección «Borradores». Enter reabre el editor con los cambios. Lo mismo con «Crear comando» a medias.
6. Con cambios sin guardar, pulsa el atajo del launcher, el del Historial del portapapeles (añade antes `[clipboard] hotkey`, que el toml de prueba no define) y el de un comando: cada uno hace lo suyo y deja el Borrador, sin avisos ni bloqueos.
7. Cierra y abre Zapdos: el Borrador sigue. ⌘Enter lo guarda y la fila desaparece; Esc sin cambios no deja ninguno.
8. ⌘K sobre un Borrador → «Descartar borrador»: la fila desaparece, también de `drafts.json`.
9. Duplica un comando, cambia algo y Esc: queda un Borrador con el título de la copia. Enter la reabre como copia y ⌘Enter crea el comando.

## Ajustes y atajos

- IA: pega la key real con ⌘V y guárdala: «Key válida».
- IA: sin key, la ayuda está abierta, cabe o se desplaza en la ventana y «Crear una key» abre Claude Console en el navegador; al guardar la key se pliega, y se abre y se cierra con el ratón y con el teclado.
- IA: el esfuerzo ofrece solo los niveles del modelo predeterminado. Al cambiarlo, un chat vacío y un comando nuevo empiezan con él.
- Avanzado: un retardo de restauración editado se nota en la siguiente Invocación.
- Atajos: clic en un atajo y pulsa la combinación: se ve con ⌃⌥⇧⌘ y funciona sin reiniciar.
- Con Spotlight activo, «Usar ⌘Space» muestra la guía y «Abrir ajustes de Teclado» abre System Settings. Tras desactivar Spotlight, ⌘Space se guarda y abre el launcher.
- Mientras grabas un atajo, ⌘Q no cierra Zapdos.

## Permiso e icono de estado

- Revoca el permiso de Accesibilidad en Ajustes del Sistema con la app abierta: el icono pasa a `attention` en 5 s o menos.
- El icono se ve bien en modo claro, en oscuro y resaltado (menú abierto).
- Un comando reciente lanzado desde el menú pega en la app activa.
- «Acerca de Zapdos» y «Abrir commands.toml» abren lo que dicen.
- Lanza «Respuesta larga» (⌃⌥L) y pulsa Salir durante el stream: el clipboard queda intacto.

## Historial del portapapeles

- Lo copiado en 1Password no aparece.
- Un archivo copiado en Finder aparece como archivo, con su ruta.
- Una imagen TIFF copiada desde Vista Previa aparece y se ve. Compruébalo en el `.app` empaquetado, porque `tauri dev` no aplica el CSP.

## Actualizaciones

Instala una versión anterior que ya incluya el canal y publica una posterior como describe la [guía de publicación](releases.md).

1. En Ajustes → Acerca de, desactiva «Descargar y reiniciar automáticamente» y busca una actualización desde el icono de estado: ofrece descargarla.
2. Descárgala, deja un Resultado pendiente y pulsa «Actualizar y reiniciar»: no reinicia, y el Resultado pendiente se puede recuperar.
3. Descarta el resultado, termina el Chat, activa la instalación automática y oculta las ventanas. Pasados cinco minutos sin actividad queda la versión nueva, con un solo icono, los atajos, la key del llavero y el permiso de Accesibilidad.
4. No se ofrecen versiones anteriores. Una compilación sin canal lo indica en Ajustes y no hace peticiones.
