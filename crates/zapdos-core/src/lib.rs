//! Núcleo de Zapdos: sin dependencias de SO ni de Tauri.

pub mod clipboard;
pub mod config;
pub mod drafts;
pub mod in_flight;
pub mod invocation;
mod json_file;
pub mod launcher;
pub mod llm;
pub mod log;
pub mod models;
pub mod notes;
pub mod paste;
pub mod ports;
pub mod settings;

/// El valor de la variable de entorno de un gancho de depuración (e2e); siempre `None` en
/// release, así ningún gancho cambia el comportamiento de una build publicada.
pub fn debug_env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|_| cfg!(debug_assertions))
}
