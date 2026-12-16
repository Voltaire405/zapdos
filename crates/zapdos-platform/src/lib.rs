//! Adapters de SO para los puertos de `zapdos-core`.

#[cfg(target_os = "macos")]
pub mod applications;
#[cfg(target_os = "macos")]
pub mod dialogs;
#[cfg(target_os = "macos")]
pub mod keychain;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub mod pdf;
