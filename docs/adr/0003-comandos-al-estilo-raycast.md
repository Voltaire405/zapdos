# Comandos al estilo Raycast: marcadores, captura al ejecutar y editor en el launcher

La v1 definía cada comando a mano en `commands.toml` con una lista de fuentes de entrada en orden de respaldo (`input = ["selection", "clipboard"]`) y un único `{{input}}`, y capturaba la selección al pulsar el atajo, antes de mostrar la ventana. Eso hacía que el launcher tardara 430–700 ms en aparecer y que crear un comando exigiera editar un archivo.

Decidimos adoptar el modelo de Raycast:
- El prompt declara lo que necesita con marcadores (`{selection}`, `{clipboard}`, `{argument name="…"}`). Cada marcador es independiente y, si uno queda vacío, el comando no se envía; desaparece el respaldo selección → clipboard.
- La captura ocurre al ejecutar el comando elegido y solo lee lo que piden sus marcadores. El launcher se abre sin capturar nada.
- Los comandos se crean, editan, importan y exportan desde el propio launcher. Importar y exportar usan el JSON de Raycast.
- `commands.toml` sigue siendo el único almacén: la app lo escribe preservando comentarios y sigue siendo editable a mano.

## Considered Options

- **Mantener las fuentes con respaldo y capturar al abrir:** descartada; impide abrir en < 200 ms y no admite combinar selección, clipboard y argumentos en un mismo prompt.
- **Editor en Ajustes:** descartada a favor del launcher, para que todo el flujo viva en una ventana como en Raycast.
- **Almacén interno (JSON o BD) en vez del toml:** descartada; el toml ya tiene recarga en caliente y edición que preserva comentarios.

## Consequences

- Los comandos importados de Raycast funcionan sin traducir el prompt.
- `outputBehavior` de Raycast se traduce a la acción primaria; ADR-0001 se mantiene: el resultado siempre se muestra antes de aplicarse.
- La sintaxis v1 (`input`, `{{input}}`) deja de existir; no había comandos que migrar.
