# 03: Argumentos en línea

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** el prompt admite `{argument name="…"}` con la sintaxis de Raycast, incluido `default` si lo trae, y un comando puede pedir varios argumentos.

Al resaltar en el launcher un comando con argumentos, junto a la búsqueda aparecen campos con el nombre de cada uno. Tab salta entre ellos y Enter ejecuta. Un argumento vacío sin `default` bloquea la ejecución y marca el campo.

El atajo propio de un comando con argumentos abre el launcher con ese comando resaltado y el foco en su primer campo. El argumento cuenta como entrada para «copiar la entrada» del menú de acciones.

**Blocked by:** 02

**Status:** ready-for-agent

- [ ] El parser de marcadores devuelve los argumentos con nombre, en orden y sin repetir. Los marcadores no admitidos (`{snippet}`, `{browser-tab}`) quedan como texto literal y se reportan.
- [ ] Test con puertos falsos: los valores de los argumentos sustituyen a sus marcadores. Un argumento vacío sin `default` impide el envío.
- [ ] e2e mediante gancho de depuración: un comando con dos argumentos, ejecutado con valores, pega el resultado esperado.
- [ ] El atajo de un comando con argumentos abre el launcher con el comando resaltado.
- [ ] La escritura en los campos con el teclado real queda en el checklist manual (ticket 09).
