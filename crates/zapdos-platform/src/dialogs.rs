//! Diálogos nativos de AppKit: paneles de abrir y guardar archivo y alertas. Solo en el hilo principal;
//! fuera de él no muestran nada.

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSControlStateValueOn, NSModalResponseOK,
    NSOpenPanel, NSSavePanel,
};
use objc2_foundation::{NSArray, NSString};
use std::path::PathBuf;

/// Zapdos nunca es la app activa (panel no activante): un diálogo modal sin activar la app
/// se abriría detrás de la app al frente.
fn activate(mtm: MainThreadMarker) {
    #[allow(deprecated)] // `activate()` es cooperativo y no basta para una app Accessory.
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
}

/// El panel de abrir archivo, limitado a `.json`. `None` si se cancela.
pub fn choose_json(message: &str) -> Option<PathBuf> {
    let mtm = MainThreadMarker::new()?;
    activate(mtm);
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseFiles(true);
    panel.setCanChooseDirectories(false);
    panel.setMessage(Some(&NSString::from_str(message)));
    #[allow(deprecated)] // `allowedContentTypes` pide UniformTypeIdentifiers.
    panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str(
        "json",
    )])));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    Some(panel.URL()?.path()?.to_string().into())
}

/// El panel de guardar un `.json`, con `name` sugerido. `None` si se cancela.
pub fn save_json(name: &str) -> Option<PathBuf> {
    let mtm = MainThreadMarker::new()?;
    activate(mtm);
    let panel = NSSavePanel::savePanel(mtm);
    panel.setNameFieldStringValue(&NSString::from_str(name));
    #[allow(deprecated)] // `allowedContentTypes` pide UniformTypeIdentifiers.
    panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str(
        "json",
    )])));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    Some(panel.URL()?.path()?.to_string().into())
}

/// Una alerta modal con `buttons` (el primero es el predeterminado) y, si se pide, una
/// casilla. Devuelve el índice del botón pulsado y si la casilla quedó marcada.
pub fn alert(message: &str, info: &str, buttons: &[&str], checkbox: Option<&str>) -> (usize, bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        return (buttons.len().saturating_sub(1), false);
    };
    activate(mtm);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(message));
    alert.setInformativeText(&NSString::from_str(info));
    for b in buttons {
        alert.addButtonWithTitle(&NSString::from_str(b));
    }
    if let Some(label) = checkbox {
        alert.setShowsSuppressionButton(true);
        if let Some(b) = alert.suppressionButton() {
            b.setTitle(&NSString::from_str(label));
        }
    }
    let pressed = (alert.runModal() - NSAlertFirstButtonReturn).max(0) as usize;
    let checked = (alert.suppressionButton()).is_some_and(|b| b.state() == NSControlStateValueOn);
    (pressed, checkbox.is_some() && checked)
}
