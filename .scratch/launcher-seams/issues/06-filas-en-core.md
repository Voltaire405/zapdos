# 06: Filas en core

Parent: `.scratch/launcher-seams/spec.md`

**What to build:** el módulo launcher de core entrega, para una búsqueda, la lista final de filas: comandos, filas fijas, Borradores, secciones («Borradores», «Sugerencias», «Comandos»), recientes y ranking. Recibe comandos, Borradores, recientes y los atajos de las filas fijas, y no hace E/S. La app solo lee y escribe los recientes y los Borradores, y serializa las filas.

Para el usuario nada cambia:
- las filas fijas siguen donde están;
- «Sugerencias» y «Comandos» siguen saliendo solo con la búsqueda vacía y algo ya usado;
- con la búsqueda vacía, los Borradores van primero en su sección; al buscar, se rankean por título con lo demás.

**Blocked by:** 05

**Status:** ready-for-agent

- [ ] Tests del módulo launcher de core: búsqueda vacía y con texto; posición de las fijas; sección de Borradores; secciones solo con algo usado; filas tras borrar un comando.
- [ ] La app ya no arma filas ni secciones.
- [ ] El e2e `launcher` sigue verde.
- [ ] Suite liviano verde.
