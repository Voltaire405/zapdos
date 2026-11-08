//! Importar comandos de Raycast (ticket 07): la fila «Importar comandos» abre el panel de
//! abrir archivo, pregunta por cada nombre repetido y escribe `commands.toml` de una vez.
//! Los diálogos son los nativos de AppKit; la lógica vive en `config::raycast`.

use super::{applied, current_config};
use std::path::PathBuf;
use std::sync::mpsc;
use tauri::{AppHandle, Manager};
use zapdos_core::config::ConfigHandle;
use zapdos_core::config::raycast::{self, Decision};
use zapdos_platform::dialogs;

/// La fila fija del launcher (`IMPORT_ROW` en `keys.ts`).
pub const IMPORT_ROW: &str = "zapdos:importar";
pub const IMPORT_TITLE: &str = "Importar comandos";

/// Solo en depuración (e2e): la ruta y la respuesta a todos los conflictos, en lugar del
/// panel y de las preguntas. Tampoco se muestra el resumen, que bloquearía el script.
pub struct Scripted {
    pub path: PathBuf,
    pub decision: Decision,
}

/// Importa en un hilo propio: los diálogos se muestran en el principal y esperan al usuario.
pub fn run(app: &AppHandle, scripted: Option<Scripted>) {
    let app = app.clone();
    std::thread::spawn(move || {
        let (path, decision) = match scripted {
            Some(s) => (Some(s.path), Some(s.decision)),
            None => (
                on_main(&app, || dialogs::choose_json(PANEL_MESSAGE)).flatten(),
                None,
            ),
        };
        let Some(path) = path else {
            return eprintln!("zapdos: importación cancelada");
        };
        match import(&app, &path, decision) {
            Ok(summary) => {
                eprintln!("zapdos: importación {}", summary.counts());
                if decision.is_none() {
                    show(&app, "Comandos importados", summary.text());
                }
            }
            // El mensaje puede nombrar comandos: al log solo va el hecho.
            Err(e) => {
                eprintln!("zapdos: importación rechazada; commands.toml sin cambios");
                if decision.is_none() {
                    show(&app, "No se importó ningún comando", e);
                }
            }
        }
    });
}

const PANEL_MESSAGE: &str = "Elige un JSON de AI Commands exportado de Raycast";

fn import(
    app: &AppHandle,
    path: &PathBuf,
    decision: Option<Decision>,
) -> Result<raycast::Summary, String> {
    let json = std::fs::read_to_string(path).map_err(|e| format!("No se pudo leer: {e}"))?;
    let items = raycast::parse(&json)?;
    let config = current_config(app).ok_or("commands.toml no es válido: corrígelo antes")?;
    // Las preguntas van antes de `edit`, que bloquea el archivo mientras escribe.
    let plan = raycast::plan(&config, items, |title| match decision {
        Some(d) => (d, true),
        None => on_main(app, {
            let message = format!("Ya existe un comando llamado «{title}»");
            move || ask(&message)
        })
        .unwrap_or((Decision::Skip, true)),
    });
    let handle = app.state::<ConfigHandle>();
    if let Some(config) = handle.edit(|src| raycast::apply(src, &plan))? {
        applied(app, &config);
    }
    Ok(plan.summary().clone())
}

/// Reemplazar, Conservar ambos u Omitir, con «Aplicar a todos».
fn ask(message: &str) -> (Decision, bool) {
    let buttons = ["Reemplazar", "Conservar ambos", "Omitir"];
    let info = "«Conservar ambos» importa el nuevo con el sufijo « (2)».";
    let (i, all) = dialogs::alert(message, info, &buttons, Some("Aplicar a todos"));
    let d = [Decision::Replace, Decision::KeepBoth, Decision::Skip];
    (d.get(i).copied().unwrap_or(Decision::Skip), all)
}

pub(super) fn show(app: &AppHandle, message: &'static str, info: String) {
    on_main(app, move || {
        dialogs::alert(message, &info, &["Aceptar"], None)
    });
}

/// Ejecuta `f` en el hilo principal y espera su resultado.
pub(super) fn on_main<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(f());
    })
    .ok()?;
    rx.recv().ok()
}
