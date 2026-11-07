# Los puertos del sistema operativo viven en `core`, no en `platform`

La spec ponía los traits (`FocusTracker`, `ClipboardStore`, `KeyboardSimulator`, …) en `platform/lib.rs`, pero también exigía que el pipeline de `core` dependiera de ellos y que `core` no importara nada de `platform`. Las dos cosas no caben juntas. Decidimos definir los traits en `core` (`core::ports`) y que `platform` los implemente dependiendo de `core`. Así el pipeline se prueba con fakes sin SO ni Tauri, y añadir Linux sigue siendo añadir un adapter en `platform/linux/`.
