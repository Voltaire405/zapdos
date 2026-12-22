//! Un solo hilo consulta el catálogo del Proveedor y mantiene al día el Registro de modelos.

use super::{chat, config_path, launcher, revalidate_config, settings};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use zapdos_core::llm::anthropic;
use zapdos_core::models::{self, Registry};
use zapdos_platform::keychain::read_key;

const START: Duration = Duration::from_secs(30);
const PERIOD: Duration = Duration::from_secs(6 * 3600);
const RETRY: Duration = Duration::from_secs(15 * 60);

struct Requests(mpsc::Sender<()>);

fn path(app: &AppHandle) -> Option<PathBuf> {
    Some(config_path(app)?.with_file_name("models.json"))
}

/// Antes de la primera carga de commands.toml, que valida los modelos.
pub fn load(app: &AppHandle) {
    if let Some(p) = path(app) {
        models::install(Registry::load(&p));
    }
}

pub fn start(app: &AppHandle) {
    let (tx, requests) = mpsc::channel();
    app.manage(Requests(tx));
    let app = app.clone();
    std::thread::spawn(move || {
        let mut wait = START;
        loop {
            let _ = requests.recv_timeout(wait);
            wait = match refresh(&app) {
                Ok(()) => PERIOD,
                Err(e) => {
                    eprintln!("zapdos: registro de modelos sin actualizar: {e}");
                    RETRY
                }
            };
        }
    });
}

/// Sin esperar a la siguiente comprobación.
pub fn request(app: &AppHandle) {
    if let Some(r) = app.try_state::<Requests>() {
        let _ = r.0.send(());
    }
}

/// Sin key no consulta nada: guardarla lo pide.
fn refresh(app: &AppHandle) -> Result<(), String> {
    let Some(key) = read_key(settings::PROVIDER)? else {
        return Ok(());
    };
    let timeouts = settings::get(app).timeouts();
    let path = path(app).ok_or("no se encontró la carpeta de configuración")?;
    let new = models::current().refresh(&anthropic::base_url(), &key, timeouts, &path)?;
    let Some(registry) = new else {
        return Ok(());
    };
    models::install(registry);
    let ids: Vec<_> = registry.offered().map(|m| m.id).collect();
    eprintln!("zapdos: registro de modelos: {}", ids.join(", "));
    revalidate_config(app);
    launcher::config_changed(app);
    chat::emit(app);
    settings::refresh(app);
    let _ = app.emit_to("main", "models://changed", ());
    Ok(())
}
