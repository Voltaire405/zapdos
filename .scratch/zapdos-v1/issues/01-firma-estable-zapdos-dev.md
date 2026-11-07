# 01: Firma estable «Zapdos Dev»

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el usuario crea una vez, en su Mac, un certificado auto-firmado de firma de código llamado «Zapdos Dev», guiado por un wizard interactivo. Así el permiso de Accesibilidad que conceda a Zapdos (spike y app) sobrevive a cada recompilación. El wizard también deja documentado el comando para firmar el binario del spike tras compilarlo.

**Blocked by:** None (can start immediately)

**Status:** ready-for-human

- [ ] Existe un wizard ejecutable que guía la creación del certificado con Certificate Assistant y su confianza para firma de código
- [ ] `security find-identity -v -p codesigning` lista «Zapdos Dev»
- [ ] Firmar un binario de prueba con esa identidad, concederle Accesibilidad, recompilarlo y volver a firmarlo conserva el permiso
- [ ] El procedimiento queda documentado en el README (sección de desarrollo en macOS)
