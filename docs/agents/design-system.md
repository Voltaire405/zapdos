# Design system de la UI

La referencia es **Raycast**, adaptada a Zapdos: si una pantalla nueva tiene equivalente en Raycast, se copia su forma (disposición, teclas, textos de las acciones) y se viste con los tokens de aquí. Todo en español.

Los valores viven en `:root` de `app/ui/src/style.css`; este documento dice cuándo usar cada uno y por qué. Un color nuevo es un token nuevo en `:root`, nunca un literal en una regla.

## Superficies

- **Panel**: la ventana, vidrio al estilo de Siri: un degradado de `--panel-top` (casi negro) arriba a `--panel` (translúcido) abajo, sobre el Liquid Glass nativo de macOS 26+ (`glass` en `main.rs`, `NSGlassEffectView`; antes de 26, el material HUD). Siempre oscuro: `glass` fuerza la apariencia oscura de la ventana, porque con macOS en modo claro el vidrio se vuelve blanquecino. Fondo de todas las vistas. Por defecto `--panel` es muy transparente (se ve el escritorio desenfocado) y no cumple AA sobre fondos claros, a propósito; con «Aumentar contraste» de macOS vuelve al valor de `:root`, el mínimo que deja AA.
- **Acrílico claro**: todo lo que flota sobre el panel: menús emergentes, desplegables, la píldora del pie y las confirmaciones. `--acrylic` + `backdrop-filter: blur(30px) saturate(1.8)` + borde `rgb(255 255 255 / 0.14)` + sombra; esquinas de 14px (999px en píldoras). La opción resaltada es `--acrylic-selected`, sin barra lateral.
- **Chip**: controles en reposo dentro del panel (campos, burbuja del usuario en el chat, botones redondos): `--chip` con borde `--line`. Foco: borde `--accent`. Un campo de texto sobre la parte clara del vidrio (el del chat) lleva debajo una base oscura (`--chat-input-base`): para dar contraste al texto se oscurece, nunca se sube el blanco, que lo baja.
- **Dorado** (`--accent`, el rayo del logo): foco, caret y la fila resaltada de la lista del launcher (`--selected` con barra lateral dorada). Escaso: nunca de relleno.

Cada token de color nuevo lleva su prueba de contraste AA en `theme.test.ts`, medida con los valores de `:root` (los de «Aumentar contraste») sobre el peor fondo (escritorio blanco). El vidrio por defecto (`@media (prefers-contrast: no-preference)`) solo aclara `--panel` y no se mide. Esa prueba ya obligó a oscurecer el acrílico una vez: un tono que "se ve bien" sobre fondo oscuro puede fallar.

## Componentes

Reutiliza antes de crear; cada uno tiene una sola implementación:

- **Menú emergente** (`.popup`): título opcional arriba, opciones con icono + etiqueta + texto o atajo a la derecha, grupos separados por una línea (`li[role="separator"]`), "Sin resultados" si el filtro no deja nada, y **búsqueda abajo** ("Buscar acciones…"). ↑/↓ mueven, Enter elige, Esc cierra; lo escrito filtra. Lo usan el ⌘K del launcher, el ⌘K del chat y los selectores de modelo y esfuerzo. Su lógica (opciones, filtro, grupos) va en un módulo puro con prueba (`keys.ts`, `chatState.ts`), no en el componente.
- **Atajos**: cada tecla en su cápsula `<kbd>` con borde (`⇧` `⌘` `M`), a la derecha de la acción. Solo se muestra un atajo que de verdad funciona.
- **Píldora del pie** (`footer.actions .pill`): abajo a la derecha, la acción de Enter primero (texto `--fg`) y "Acciones ⌘K" después. Nada más: las demás acciones viven en el ⌘K.
- **Píldora de resultado** (`Toast.tsx`): a la izquierda del pie, en acrílico con un tinte tenue: punto verde (`--ok`) o rojo (`--fail`), el título en `--fg` y el detalle (comando, entrada o error) atenuado. La usa toda acción que deja la ventana abierta (eliminar un comando, fijar o borrar una entrada del historial) o que vuelve al launcher (guardar, crear o duplicar un comando; ejecutar uno sin selección, también por su atajo: Rust deja el aviso en `launcher::notice`, reabre el launcher al terminar la Invocación y lo entrega con `launcher://open`; un desenlace breve va en la píldora, no en el chat) y se retira sola (3 s; 5 s si falló). Las que ocultan la ventana (pegar, importar) siguen con la notificación nativa.
- **Desplegable** (`Dropdown.tsx`): píldora con icono, etiqueta y flecha que abre una lista acrílica con el elegido marcado. Va siempre este y no un `<select>` nativo: su menú le quita el foco al panel de macOS (ADR-0001).
- **Iconos** (`Glyph.tsx`): trazo de 24×24 estilo Lucide, `currentColor`, 16px. Un icono nuevo es un path nuevo en ese mapa.
- **Fila de preferencia** (`Pref.tsx`): etiqueta atenuada alineada a la derecha en una columna fija, y a su derecha el control con su nota debajo. Toda opción de Ajustes es una fila; lo de un mismo tema se separa del resto con `.pref-divider`.
- **Pestañas** (Ajustes): iconos con su etiqueta debajo, centradas arriba, que además arrastran la ventana; una pestaña a la vez, ⌘1…⌘n. Una sección nueva de Ajustes es una pestaña o una fila en una existente, nunca una tarjeta suelta.
- **Fuente `{a|b}`** (`.query .sources`): control segmentado en píldora (chip con borde `--line`); la opción elegida se rellena con `--acrylic-selected` y el foco del teclado pinta el borde `--accent`. Nunca el radio nativo.
- **Badges de entrada**: iconos atenuados en el `::after` del nombre de la fila (máscara de `glyphsUrl`), uno por tipo de entrada.
- **Cabecera de vista**: flecha atrás `‹` (`.icon-button`) a la izquierda; título y, debajo, un subtítulo atenuado. Lo clicable del subtítulo (modelo, esfuerzo) abre su menú.

## Teclado

La navegación de Raycast: **Tab avanza** (launcher → chat) y **Esc retrocede** (cierra el menú abierto; si no hay, vuelve a la vista anterior; desde el launcher, oculta la ventana). Enter es la acción primaria, ⌘K el menú de acciones, ⌘↵ la variante sin acción primaria. Toda acción con ratón tiene su tecla y todo botón con tecla la anuncia (`title` o `<kbd>`).

## Al cambiar la UI

Para verla como queda sin recompilar, usa la instancia de `tauri dev` con recarga en caliente (`TESTING.md` → «Desarrollo con recarga en caliente»): edita y fotografía. Para el juego completo de capturas (fondo claro y oscuro), `SKIP_BUILD=1 ./scripts/capturas.sh` las deja en `target/capturas/`; cierra cualquier Zapdos abierto, también el de desarrollo. Lo que carga el CSS con `url()` (`data:`, fuentes, imágenes) pasa por el `csp` de `app/src-tauri/tauri.conf.json`: un tipo nuevo de recurso puede necesitar su directiva, y como `tauri dev` no aplica el CSP, compruébalo en el bundle (`capturas.sh`).

Pantalla nueva o rediseñada: compárala con su equivalente en Raycast (pide la captura si no la tienes), cumple cada regla de arriba y deja verdes `pnpm --dir app/ui test` (incluye el contraste) y `pnpm --dir app/ui build`. La ventana del launcher mide 760×480 (esquinas de 24px, como Raycast): comprueba que todo cabe sin desplazar el contenido fijo.
