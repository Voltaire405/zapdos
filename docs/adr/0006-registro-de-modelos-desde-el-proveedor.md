# El Registro de modelos sale del catálogo del Proveedor

Sustituye a ADR-0004. Con el registro embebido, usar un modelo recién publicado exigía una versión de la app. El catálogo del Proveedor (`GET /v1/models`) ya dice de cada modelo su línea, su ciclo de vida, su fecha y los esfuerzos que admite: lo que había que declarar a mano.

Decidimos que el Registro de modelos se construya con ese catálogo y ofrezca, de cada Línea de modelos, solo el más reciente activo (o, sin ninguno, el más reciente en desuso). Un hilo lo consulta al arrancar, cada 6 horas y al guardar una key.

- Un id en `commands.toml` nombra una línea: al leerlo se resuelve al modelo que esta ofrece. El archivo no se reescribe.
- El catálogo se guarda en `models.json`, junto a `settings.json`, y sobrevive a un fallo de red y a un reinicio. Se piden también los retirados, para saber la línea de los ids antiguos.
- La app trae un registro de respaldo. Con un catálogo del Proveedor deja de ofrecerse y solo sirve para conocer la línea de un id.
- Un modelo cuya línea ya no ofrece ninguno no invalida la configuración: el comando no se envía y avisa. Un id que nadie conoce sigue siendo un error con su línea. Los ids que desaparecen del catálogo (por ejemplo, con la key de otra organización) cuentan como retirados.
- Un esfuerzo válido que el modelo resuelto no admite pasa al nivel admitido más cercano y, entre dos iguales, al menor.

## Considered Options

- **Registro embebido, ampliado con cada versión (ADR-0004):** descartada; obliga a publicar la app por cada modelo.
- **Fijar la versión exacta de un modelo:** descartada; obliga a revisar cada comando cuando sale otro.
- **Modelos añadidos a mano por el usuario:** descartada, como en ADR-0004; reintroduce combinaciones sin comprobar.

## Consequences

- Un modelo nuevo se usa sin que nadie lo haya probado con Zapdos. La petición se limita a lo que admiten todos: nunca `temperature` y solo un esfuerzo declarado.
- Un comando puede cambiar de precio o de estilo de respuesta cuando su línea avanza.
- Cada catálogo distinto queda en memoria hasta cerrar la app (`Box::leak`), a cambio de compartir `Model` como `&'static`; cambia unas pocas veces al año.
- El adapter compatible con OpenAI se conserva en el código, sin uso.
