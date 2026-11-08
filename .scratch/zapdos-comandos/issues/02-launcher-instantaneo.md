# 02: Launcher instantáneo con captura al ejecutar

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** el atajo del launcher muestra la ventana y le da el teclado sin esperar a ninguna captura. Solo consulta el destino; no lee la selección ni el clipboard, y no simula ⌘C.

Al elegir un comando, Zapdos lee lo que piden sus marcadores:
- primero por accesibilidad;
- si falla, oculta la ventana, devuelve el teclado al destino, hace la copia simulada con snapshot y restauración del clipboard, y muestra la vista de resultado.

En lugar de la vista previa de la entrada, el launcher muestra qué leerá el comando resaltado («Usa: selección», «Usa: clipboard»). Abrir y cerrar con Esc no tiene ningún efecto sobre el clipboard ni sobre el destino.

Se mantienen la caché de estrategia, las protecciones (destino protegido, secure input, modificadores pulsados) y el reabrir de un resultado pendiente.

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] `visible_ms` p95 < 200 ms en 20 aperturas medidas por `e2e-fase2.sh`, desde el atajo hasta la ventana visible y clave, con TextEdit, Chrome y VS Code al frente.
- [ ] Abrir y cerrar con Esc deja el clipboard idéntico (huella) y no publica ningún evento de teclado.
- [ ] Elegir un comando con `{selection}` en TextEdit (por accesibilidad) y en Chrome (por copia simulada) pega el resultado en el destino y restaura el clipboard.
- [ ] Un comando con `{selection}` y sin texto seleccionado avisa y no llama al proveedor.
- [ ] Test con puertos falsos: abrir no llama a ningún lector, y ejecutar llama solo a los lectores que piden los marcadores.
- [ ] `e2e-fase2.sh` y `e2e-icono.sh` en verde.
