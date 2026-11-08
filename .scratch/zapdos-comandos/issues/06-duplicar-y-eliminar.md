# 06: Duplicar y eliminar desde ⌘K

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** el menú ⌘K sobre un comando del launcher suma dos acciones:
- **Duplicar:** abre el editor con una copia llamada «<nombre> (copia)», sin atajo.
- **Eliminar:** pide confirmación. Al confirmar, el comando desaparece del launcher y del toml, y su atajo deja de estar registrado.

Los comandos de ejemplo borrados no reaparecen.

**Blocked by:** 05

**Status:** ready-for-agent

- [ ] `config` duplica y borra comandos preservando comentarios. Borrar el último comando deja un toml válido.
- [ ] e2e mediante gancho: al duplicar, el comando aparece con el nombre correcto y sin atajo; tras eliminar, su atajo no hace nada y el comando no está en el launcher.
- [ ] Reiniciar Zapdos tras borrar un comando de ejemplo no lo recrea.

- [ ] Un atajo de comando pulsado con el editor abierto y cambios sin guardar no descarta el borrador (hallazgo del ticket 05): se ignora con aviso, como un atajo en vuelo.
