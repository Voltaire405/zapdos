# 04: Descartar Borradores y conflictos

Parent: `.scratch/launcher-seams/spec.md`

**What to build:** el usuario descarta un Borrador desde el launcher con ⌘K → «Descartar borrador», y la fila desaparece. En los conflictos gana el Borrador:
- si se borró el comando del que había Borrador, el Borrador sigue como el de un comando nuevo y guardarlo crea el comando;
- si el comando se editó a mano en `commands.toml`, guardar el Borrador lo sobrescribe.

Si el archivo de borradores es ilegible, Zapdos arranca sin borradores y lo anota en el log.

**Blocked by:** 02

**Status:** resolved

- [x] ⌘K sobre una fila de Borrador ofrece «Descartar borrador» y la quita de la lista y del disco.
- [x] Test: un Borrador de un comando que ya no existe se muestra y se guarda como comando nuevo.
- [x] Test: guardar un Borrador sobrescribe el comando aunque `commands.toml` haya cambiado.
- [x] Test del almacén: un archivo ilegible da una lista vacía, no un error.
- [x] Suite liviano verde.

## Notas de resolución

- **Comando borrado:** `baseline` ya no falla si el `id` no existe: parte del formulario vacío (el Borrador se muestra y sigue bajo su clave). `config::save_command` actualiza el comando si existe y, si no, lo crea como comando nuevo (id nuevo sacado del título); al guardar se descarta el Borrador por su clave.
- **Duplicar y `:nuevo`:** una copia (Duplicar) modificada ya no deja Borrador al salir (`keep_draft` no escribe si hay `from`). La spec admite solo un Borrador de comando nuevo, así que no hay clave para la copia; costo: los cambios de una copia sin guardar se pierden al salir. Alternativa descartada: una clave `:copia:<id>` (más superficie que el alcance de la spec).
- **Archivo ilegible:** ya cubierto por el test del almacén del ticket 02 (`drafts.rs`); no se duplica.
