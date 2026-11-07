# 01: Firma estable «Zapdos Dev»

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el usuario crea una vez, en su Mac, un certificado auto-firmado de firma de código llamado «Zapdos Dev», guiado por un wizard interactivo. Así el permiso de Accesibilidad que conceda a Zapdos (spike y app) sobrevive a cada recompilación. El wizard también deja documentado el comando para firmar el binario del spike tras compilarlo.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] Existe un wizard ejecutable que guía la creación del certificado con Certificate Assistant y su confianza para firma de código
- [x] `security find-identity -v -p codesigning` lista «Zapdos Dev»
- [x] Firmar un binario de prueba con esa identidad, concederle Accesibilidad, recompilarlo y volver a firmarlo conserva el permiso
- [x] El procedimiento queda documentado en el README (sección de desarrollo en macOS)

## Comments

Parte de agente hecha (55e4c06, fusionada en f31412c): wizard `scripts/setup-firma-macos.sh` y sección del README. Pendiente del humano: ejecutar el wizard y verificar que el permiso sobrevive a recompilar.

2026-11-07: verificado. `security find-identity -v` lista «Zapdos Dev» como válida. El spike lanzado con launchd (proceso propio, no hereda la terminal) pasó de «falta el permiso» a «concedido» tras concederlo; luego se recompiló (hash 9d0ac89c → 7e441993), se volvió a firmar y se relanzó: el permiso se conservó. El wizard pasó a CLI (6f2475c) porque los pasos de la UI no coincidían con macOS 27.2 en inglés.
