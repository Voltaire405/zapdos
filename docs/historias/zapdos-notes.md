# Historias de usuario: Zapdos Notes

**Intención:** Quien escribe una Nota quiere compartirla o archivarla en PDF con su formato.
Sin la exportación tiene que copiarla a otra aplicación.

**Origen:** Requerimiento

## Mapa

| ID | Historia | Rol | Grupo | Implementada |
|---|---|---|---|---|
| HU-01 | Exportar la Nota abierta a PDF | Usuario de Zapdos Notes | Salida | 8/8 |

## Salida

### HU-01: Exportar la Nota abierta a PDF

**Como:** usuario de Zapdos Notes.

**Quiero:** exportar la Nota abierta a PDF.

**Para:** compartirla o archivarla sin copiarla a otra aplicación.

**Criterios de aceptación:**

1. [x] Dada una Nota con contenido, cuando la exporto a PDF, entonces puedo elegir el nombre y la ubicación del archivo a partir de un nombre sugerido por el título.
2. [x] El PDF contiene la Nota completa al iniciar la exportación, incluidos los últimos cambios pendientes de guardado.
3. [x] El PDF conserva el formato del Markdown, incluidas las tablas completas, el código monoespaciado, las entidades y las notas al pie, y muestra símbolos, emoji y texto chino y japonés. El HTML básico conserva su formato sin ejecutar contenido activo.
4. [x] La Nota queda intacta después de exportarla.
5. [x] Si la Nota está vacía o solo contiene espacios en blanco, recibo un aviso y no se genera un PDF.
6. [x] Si cancelo la exportación, no se crea ni se reemplaza ningún archivo.
7. [x] Si la exportación falla, recibo un aviso del fallo.
8. [x] El PDF incorpora las imágenes incluidas en la Nota y muestra el texto alternativo de las externas o su dirección si falta el texto.

## Fuera de alcance

- Exportar por lotes. La solicitud se limita a la Nota abierta.

## Preguntas abiertas

Ninguna.
