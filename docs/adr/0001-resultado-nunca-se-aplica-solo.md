# El resultado nunca se aplica solo; la ventana de Zapdos toma el foco

La spec original reemplazaba la selección automáticamente al terminar el stream, con un panel no-activante (NSPanel `NonactivatingPanel` / `WS_EX_NOACTIVATE`) para no robar el foco. Decidimos seguir el modelo de Raycast: una sola ventana (launcher y vista de resultado) que **sí toma el foco**. El resultado espera a Enter (acción primaria: pegar o copiar) o a ⌘K (menú de acciones), y al pegar se oculta la ventana, se restaura el foco al destino y se verifica antes de pegar. Si el foco no vuelve, el resultado se copia y se avisa.

## Considered Options

- **Reemplazo automático con panel sin foco** (spec original): rechazado. Un panel no-activante no recibe teclado en Windows, y en macOS volverlo key roba las teclas al destino. Esc, Enter y ⌘K habrían exigido atajos globales temporales o hooks de teclado. Además, si el usuario cambiaba de ventana durante el stream, el reemplazo automático podía caer en la app equivocada.
- **Panel sin foco durante el stream, foco al terminar**: rechazado. Necesita dos modelos de foco en la misma ventana.

## Consequences

- El atajo de un comando y el del launcher siguen la misma secuencia: captura → mostrar con foco → stream → acción → restaurar foco → pegar.
- Si la ventana pierde el foco, se oculta y conserva el resultado pendiente (el stream continúa). El atajo del launcher la reabre en la vista de resultado.
- Mecanismo en macOS (ticket 17): «tomar el foco» es **recibir el teclado**, no activar la app. Desde macOS 14 la activación es cooperativa y una app Accessory no puede quitarle el frente a otra, así que la ventana es un `NSPanel` no activante que puede ser key (cambio de clase en `zapdos_platform::macos::into_panel`); la app de origen sigue al frente y recupera el teclado al ocultarse el panel.
- Desaparece `confirm` del TOML y `output` pasa a significar la acción primaria de Enter.
- Fase 0 sigue pegando automáticamente (`to_uppercase()`): el spike valida la mecánica de captura y pegado, no la UX.
