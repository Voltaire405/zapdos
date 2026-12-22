# Registro fijo de modelos embebido en la app

> Sustituido por [ADR-0006](0006-registro-de-modelos-desde-el-proveedor.md).

Cada modelo admite parámetros distintos: `temperature` devuelve 400 en Claude Haiku 5.5 y Opus 5.5, el esfuerzo por defecto cambia entre modelos y desactivar el razonamiento falla en unos y no en otros. Con proveedores y modelos libres en `commands.toml`, el usuario descubría estas incompatibilidades como errores HTTP en mitad de una invocación.

Decidimos que Zapdos solo ofrece los modelos de un registro fijo embebido en el binario, que declara para cada modelo su proveedor y las opciones que admite (niveles de esfuerzo de razonamiento, si acepta temperatura). Cada versión de la app lo amplía tras probar el modelo. `commands.toml` guarda solo el id del modelo; las secciones `[[provider]]` desaparecen. La primera entrega trae Claude Opus 5.5, Sonnet 5.5 y Haiku 5.5, con Haiku 5.5 como modelo predeterminado.

## Considered Options

- **Proveedores y modelos libres (v1):** descartada; cada combinación sin probar es un fallo en tiempo de uso.
- **Registro embebido ampliable por el usuario:** descartada; reintroduce combinaciones sin probar.

## Consequences

- El adapter compatible con OpenAI se conserva en el código, sin uso, hasta que el registro añada un modelo que lo necesite.
- Usar un modelo nuevo exige publicar una versión de la app.
