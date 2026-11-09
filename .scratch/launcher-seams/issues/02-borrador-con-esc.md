# 02: Borrador al salir del editor con Esc

Parent: `.scratch/launcher-seams/spec.md`

**What to build:** el usuario edita un comando o crea uno nuevo y pulsa Esc con cambios sin guardar. Vuelve al launcher sin diálogo y sus cambios quedan como **Borrador**. El launcher muestra la sección «Borradores» encima de las sugerencias. Cada fila lleva la etiqueta «Borrador» y Enter («Abrir borrador») la reabre en el editor con los cambios.

- Hay un Borrador por comando editado y uno para el comando nuevo.
- «Editar» sobre un comando con Borrador, o «Crear comando» con el Borrador nuevo, retoma el Borrador.
- Guardar el comando descarta su Borrador.
- Salir sin cambios no deja Borrador; si el formulario vuelve a coincidir con lo guardado, se borra el que hubiera.
- Los Borradores sobreviven a cerrar y volver a abrir Zapdos.
- Al buscar, un Borrador aparece por su título.

El almacén de Borradores vive en core, junto a `commands.toml`, como el Historial del portapapeles y las notas. Su interface es listar, leer por clave, guardar y descartar. La clave es el id del comando o una clave fija para el comando nuevo. Su contenido es el formulario del editor más su título. Escribe de forma atómica.

En este ticket la sección se arma donde hoy se arman las filas del launcher. Pasa a core en el 06.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Tests del almacén en core con carpeta temporal: guardar y listar; uno por comando más el nuevo; descartar; sobrevive a recargar.
- [ ] Esc con cambios vuelve al launcher sin diálogo y deja la fila «Borrador»; Esc sin cambios no deja nada.
- [ ] Enter sobre la fila dice «Abrir borrador» y abre el editor con los cambios; «Editar» y «Crear comando» retoman su Borrador.
- [ ] Guardar el comando elimina su fila de Borrador.
- [ ] La sección y la etiqueta siguen `docs/agents/design-system.md`.
- [ ] Los casos del e2e `editor` que esperan el diálogo de confirmación pasan a esperar el Borrador; `TESTING.md` lo refleja.
- [ ] Suite liviano verde.
