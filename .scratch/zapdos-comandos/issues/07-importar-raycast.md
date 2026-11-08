# 07: Importar comandos de Raycast

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** la fila «Importar comandos» del launcher abre el panel nativo de abrir archivo y lee un JSON de AI Commands de Raycast (un array de objetos). Cada objeto se convierte en un comando:
- `title` → nombre;
- `prompt` → prompt, con los marcadores de Raycast intactos;
- `model` → modelo del registro si es un Claude conocido; si no, el modelo predeterminado con aviso;
- `outputBehavior` → acción primaria: los valores que copian pasan a Copiar y el resto a Pegar.

`icon`, `creativity`, `highlightEdits`, `promptTemplateMentionFormat` y tags se ignoran. Los campos extra de Zapdos (esfuerzo, atajo) se respetan si vienen.

Si un nombre ya existe, se pregunta Reemplazar, Conservar ambos (sufijo « (2)») u Omitir, con «Aplicar a todos». La importación es atómica: un JSON inválido, o un objeto sin `title` o sin `prompt`, no importa nada y da un error claro. Al final se muestra un resumen: importados, reemplazados, omitidos y pasados al predeterminado. Los marcadores no admitidos se avisan.

**Blocked by:** 02

**Status:** ready-for-agent

- [ ] Una función pura de `config` convierte `improve-writing.json` (el ejemplo del usuario, `google-gemini-3.8-flash`) en un comando con el modelo predeterminado, la acción Pegar y el aviso del modelo.
- [ ] Tests del plan de conflictos: reemplazar, conservar ambos y omitir, cada uno con y sin «Aplicar a todos». La aplicación es atómica.
- [ ] JSON inválido y objeto sin `title`: error claro y el toml no cambia.
- [ ] e2e mediante gancho, con la ruta del archivo en lugar del panel: importar el ejemplo, ver el comando en el launcher y ejecutarlo.
- [ ] Se fija la tabla de ids de modelo de Raycast para Claude a partir de un export real. Si aún no lo hay, queda anotado en Comments y los ids desconocidos pasan al predeterminado.
