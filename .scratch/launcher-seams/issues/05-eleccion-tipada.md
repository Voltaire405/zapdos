# 05: Elección tipada

Parent: `.scratch/launcher-seams/spec.md`

**What to build:** lo que el usuario elige en el launcher viaja como un tipo con una variante por clase de elección, no como una tupla de cadenas. Las variantes son:
- ejecutar un comando (id, argumentos, fuente);
- abrir Zapdos Notes;
- pegar una entrada del Historial del portapapeles (id y acción: pegar, texto plano o copiar);
- crear, importar, exportar y ajustes;
- abrir un Borrador (clave).

La app despacha por variante. Cada fila que recibe la UI lleva su tipo y la etiqueta de su acción de Enter, y la UI deja de conocer los ids de las filas fijas. Que la fila del historial abra su vista lo decide su tipo. La unión de TS se escribe a mano, espejo del enum de Rust. Para el usuario nada cambia.

**Blocked by:** 03, 04

**Status:** ready-for-agent

- [ ] Una elección mal formada falla al deserializarse, con test.
- [ ] Los ids de las filas fijas ya no aparecen en `app/ui`.
- [ ] Las etiquetas de Enter (p. ej. «Abrir borrador», «Pegar») salen de la fila.
- [ ] El pegado desde el historial ya no viaja como «argumentos».
- [ ] Los e2e `launcher` y `pegar` siguen verdes.
- [ ] Suite liviano verde.
