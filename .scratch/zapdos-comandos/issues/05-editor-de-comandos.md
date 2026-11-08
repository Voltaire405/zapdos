# 05: Editor de comandos — crear y editar

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** la fila «Crear comando» del launcher y ⌘K → Editar sobre un comando abren el editor de comandos en la misma ventana. El editor tiene:
- nombre y prompt;
- modelo: los del registro más «Predeterminado (Claude Haiku 5.5)»;
- esfuerzo de razonamiento: Predeterminado, Bajo, Medio o Alto, según lo que admita el modelo;
- acción primaria: Pegar o Copiar;
- atajo, con el grabador de Ajustes y aviso de conflicto.

En el prompt, escribir `{` o pulsar el botón del campo abre el menú Selected Text / Clipboard Text / Argument. Argument pide un nombre.

⌘Enter guarda y vuelve al launcher; Esc o la flecha atrás vuelven, pidiendo confirmación si hay cambios sin guardar. No se puede guardar sin nombre o sin prompt. Guardar escribe el toml preservando comentarios, con recarga y rearme de atajos inmediatos. Si el toml en disco es inválido, el editor no lo sobrescribe y muestra la línea del error.

Este ticket crea el menú ⌘K sobre comandos del launcher, con Editar.

**Blocked by:** 02

**Status:** ready-for-agent

- [ ] `config` crea y actualiza comandos con `toml_edit`: los comentarios y el orden se conservan; el id se genera a partir del nombre sin colisiones.
- [ ] Guardar un comando con un modelo o un esfuerzo no admitido es imposible desde la UI y se rechaza en core.
- [ ] e2e mediante gancho: crear un comando, verlo en el launcher, ejecutarlo; editarlo y ver el cambio; su atajo funciona sin reiniciar.
- [ ] Con un toml inválido en disco, guardar desde el editor falla con la línea del error y el archivo no cambia.
- [ ] La escritura en el editor con el teclado real y el menú `{` quedan en el checklist manual (ticket 09).
