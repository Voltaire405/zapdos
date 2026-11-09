# 04: Descartar Borradores y conflictos

Parent: `.scratch/launcher-seams/spec.md`

**What to build:** el usuario descarta un Borrador desde el launcher con ⌘K → «Descartar borrador», y la fila desaparece. En los conflictos gana el Borrador:
- si se borró el comando del que había Borrador, el Borrador sigue como el de un comando nuevo y guardarlo crea el comando;
- si el comando se editó a mano en `commands.toml`, guardar el Borrador lo sobrescribe.

Si el archivo de borradores es ilegible, Zapdos arranca sin borradores y lo anota en el log.

**Blocked by:** 02

**Status:** ready-for-agent

- [ ] ⌘K sobre una fila de Borrador ofrece «Descartar borrador» y la quita de la lista y del disco.
- [ ] Test: un Borrador de un comando que ya no existe se muestra y se guarda como comando nuevo.
- [ ] Test: guardar un Borrador sobrescribe el comando aunque `commands.toml` haya cambiado.
- [ ] Test del almacén: un archivo ilegible da una lista vacía, no un error.
- [ ] Suite liviano verde.
