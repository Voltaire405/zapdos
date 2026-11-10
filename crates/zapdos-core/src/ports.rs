use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub bundle_id: Option<String>,
    pub pid: i32,
    /// Para «Pegar en Notas».
    pub name: Option<String>,
}

pub trait FocusTracker {
    fn capture(&self) -> Option<Destination>;
    fn restore(&self, destination: &Destination) -> bool;
    /// La entrada segura del SO está activa (campo de contraseña, diálogo de credenciales).
    fn secure_input(&self) -> bool;
}

pub trait SelectionReader {
    fn read(&self, destination: &Destination) -> Option<String>;
}

/// Copia de todo el clipboard: por cada ítem, sus pares (tipo, bytes) en orden.
pub type ClipboardSnapshot = Vec<Vec<(String, Vec<u8>)>>;

pub trait ClipboardStore {
    fn read_text(&self) -> Option<String>;
    /// En PNG, si lo copiado es una imagen.
    fn read_image(&self) -> Option<Vec<u8>>;
    /// Escritura temporal para pegar: va marcada como transitoria para los gestores de historial.
    fn write_text(&self, text: &str) -> bool;
    /// Escritura normal, sin marca transitoria: lo que el usuario copia y conserva.
    fn copy_text(&self, text: &str) -> bool;
    fn snapshot(&self) -> ClipboardSnapshot;
    fn restore(&self, snapshot: &ClipboardSnapshot) -> bool;
    /// Contador que cambia con cada escritura en el clipboard (`changeCount` en macOS).
    fn change_token(&self) -> u64;
}

pub trait KeyboardSimulator {
    /// `false`: venció el timeout.
    fn wait_modifiers_released(&self, timeout: Duration) -> bool;
    /// Simula ⌘V (Ctrl+V en Windows) con flags explícitas.
    fn paste(&self) -> bool;
    /// Simula ⌘C (Ctrl+C en Windows) con flags explícitas.
    fn copy(&self) -> bool;
}

pub trait Permissions {
    /// Con `prompt`, lo pide al SO si falta.
    fn accessibility_trusted(&self, prompt: bool) -> bool;
}
