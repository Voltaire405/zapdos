//! Puertos del SO (ADR-0002). `zapdos-platform` los implementa por SO.

use std::time::Duration;

/// El destino: la app que estaba activa justo antes de la invocación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    /// Bundle id en macOS; `None` si la app no lo expone.
    pub bundle_id: Option<String>,
    pub pid: i32,
    /// Nombre visible de la app («Notas»), para «Pegar en Notas»; `None` si no lo expone.
    pub name: Option<String>,
}

pub trait FocusTracker {
    /// Guarda el destino: la app activa en este momento.
    fn capture(&self) -> Option<Destination>;
    /// Devuelve el foco al destino (activa su app).
    fn restore(&self, destination: &Destination) -> bool;
    /// La entrada segura del SO está activa (campo de contraseña, diálogo de credenciales).
    fn secure_input(&self) -> bool;
}

pub trait SelectionReader {
    /// Lee la selección del destino por accesibilidad.
    fn read(&self, destination: &Destination) -> Option<String>;
}

/// Copia de todo el clipboard: por cada ítem, sus pares (tipo, bytes) en orden.
pub type ClipboardSnapshot = Vec<Vec<(String, Vec<u8>)>>;

pub trait ClipboardStore {
    fn read_text(&self) -> Option<String>;
    /// Escritura temporal para pegar: va marcada como transitoria para los gestores de historial.
    fn write_text(&self, text: &str) -> bool;
    /// Escritura normal, sin marca transitoria: lo que el usuario copia y conserva.
    fn copy_text(&self, text: &str) -> bool;
    /// Copia todos los ítems y tipos del clipboard.
    fn snapshot(&self) -> ClipboardSnapshot;
    /// Sustituye el clipboard por `snapshot`.
    fn restore(&self, snapshot: &ClipboardSnapshot) -> bool;
    /// Contador que cambia con cada escritura en el clipboard (`changeCount` en macOS).
    fn change_token(&self) -> u64;
}

pub trait KeyboardSimulator {
    /// Espera a que se suelten los modificadores; devuelve `false` si vence el timeout.
    fn wait_modifiers_released(&self, timeout: Duration) -> bool;
    /// Simula ⌘V (Ctrl+V en Windows) con flags explícitas.
    fn paste(&self) -> bool;
    /// Simula ⌘C (Ctrl+C en Windows) con flags explícitas.
    fn copy(&self) -> bool;
}

pub trait Permissions {
    /// Comprueba el permiso de Accesibilidad; con `prompt` lo pide al SO si falta.
    fn accessibility_trusted(&self, prompt: bool) -> bool;
}
