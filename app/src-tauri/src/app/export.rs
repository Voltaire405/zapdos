//! Exportar comandos (ticket 08): la fila «Exportar comandos» guarda todos y ⌘K → Exportar
//! solo uno, en un JSON con la forma de Raycast. La lógica vive en `config::raycast`.

use super::current_config;
use super::import::{on_main, show};
use std::path::PathBuf;
use tauri::AppHandle;
use zapdos_core::config::raycast;
use zapdos_platform::dialogs;

/// La fila fija del launcher (`EXPORT_ROW` en `keys.ts`).
pub const EXPORT_ROW: &str = "zapdos:exportar";
pub const EXPORT_TITLE: &str = "Exportar comandos";

/// Exporta el comando `id` (`None`: todos) en un hilo propio: el panel de guardar se muestra
/// en el principal. `scripted` (solo e2e) es la ruta en lugar del panel, sin alertas.
pub fn run(app: &AppHandle, id: Option<String>, scripted: Option<PathBuf>) {
    let app = app.clone();
    std::thread::spawn(move || {
        let interactive = scripted.is_none();
        match export(&app, id.as_deref(), scripted) {
            Ok(Some(n)) => eprintln!("zapdos: exportación comandos={n}"),
            Ok(None) => eprintln!("zapdos: exportación cancelada"),
            // El mensaje puede nombrar el comando: al log solo va el hecho.
            Err(e) => {
                eprintln!("zapdos: exportación fallida");
                if interactive {
                    show(&app, "No se exportó ningún comando", e);
                }
            }
        }
    });
}

/// Cuántos comandos se escribieron; `None` si se canceló el panel.
fn export(
    app: &AppHandle,
    id: Option<&str>,
    path: Option<PathBuf>,
) -> Result<Option<usize>, String> {
    let config = current_config(app).ok_or("commands.toml no es válido: corrígelo antes")?;
    let (name, json) = raycast::export(&config, id)?;
    let Some(path) = path.or_else(|| on_main(app, move || dialogs::save_json(&name)).flatten())
    else {
        return Ok(None);
    };
    std::fs::write(&path, json).map_err(|e| format!("No se pudo guardar: {e}"))?;
    Ok(Some(id.map_or(config.commands.len(), |_| 1)))
}
