# 03: Argumentos en línea

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** el prompt admite `{argument name="…"}` con la sintaxis de Raycast, incluido `default` si lo trae, y un comando puede pedir varios argumentos.

Al resaltar en el launcher un comando con argumentos, junto a la búsqueda aparecen campos con el nombre de cada uno. Tab salta entre ellos y Enter ejecuta. Un argumento vacío sin `default` bloquea la ejecución y marca el campo.

El atajo propio de un comando con argumentos abre el launcher con ese comando resaltado y el foco en su primer campo. El argumento cuenta como entrada para «copiar la entrada» del menú de acciones.

**Blocked by:** 02

**Status:** ready-for-agent

- [x] El parser de marcadores devuelve los argumentos con nombre, en orden y sin repetir. Los marcadores no admitidos (`{snippet}`, `{browser-tab}`) quedan como texto literal y se reportan.
- [x] Test con puertos falsos: los valores de los argumentos sustituyen a sus marcadores. Un argumento vacío sin `default` impide el envío.
- [x] e2e mediante gancho de depuración: un comando con dos argumentos, ejecutado con valores, pega el resultado esperado.
- [x] El atajo de un comando con argumentos abre el launcher con el comando resaltado.
- [x] La escritura en los campos con el teclado real queda en el checklist manual (ticket 09).

## Comments

- 2026-11-07 (implementer): `cargo build`, `clippy -D warnings`, `fmt --check`, `cargo test` (113 ok en core), `pnpm build`, `pnpm test` (15 ok), bundle debug y firma «Zapdos Dev»: en verde, antes y después de integrar `spec/zapdos-comandos` (ticket 04). E2E: `e2e-fase2.sh` 30 ✅ / 0 ❌ / 1 ⏭️ manual; `e2e-icono.sh` 72 ✅ / 0 ❌. Casos nuevos en `e2e-fase2`: ⌃⌥D sobre «Dos argumentos» abre el launcher con `resaltado=dos`; con `--arg=primera=hola --arg=segunda=zapdos` pega `HOLA ZAPDOS` (`marcadores=Argument,Argument`); sin `primera` da `Empty(Argument(…"primera"…))`, no llama al proveedor y no toca el documento. Los logs no contienen los valores de los argumentos. Cómo queda: `Marker::Argument(Argument { name, default })`; `Command::arguments()` los da en orden y sin repetir por nombre; `config::unsupported_markers(prompt)` reporta los no admitidos (para el ticket 07); `Launch::run` recibe los valores por nombre y «copiar la entrada» los incluye. En la UI, `keys.ts` lleva los campos: Tab/⇧Tab recorren búsqueda → campos → búsqueda, Enter con un vacío sin `default` marca el campo y le da el foco, y cambiar de fila vacía los campos. Desviaciones: (1) `{argument}` sin nombre es el argumento «argumento». (2) Se ignoran los atributos que no son `name` ni `default` (p. ej. `options`); un `{argument …}` mal formado queda literal y se reporta. (3) «Resaltado» se comprueba con la línea de log `resaltado=<id>` y el test de `opened()`; el foco real en el campo queda en el checklist manual (`TESTING.md`, Fase 2 paso 4; ticket 09). (4) Se elimina `RowState`: la fila lleva `arguments`, y `launcher://open` envía `{ rows, highlight }`. (5) Gancho de depuración nuevo: `--arg=<nombre>=<valor>` junto a `--launcher=<id>`. (6) Aviso de vacío: «Falta el argumento «nombre»».
