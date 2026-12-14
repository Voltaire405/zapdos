//! Un solo hilo consulta y descarga. El WebView solo conoce la acción y el estado.
use super::{QUITTING, chat, launcher, settings, status_icon};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Mutex, atomic::Ordering, mpsc};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_updater::{Update, UpdaterExt};
use zapdos_core::in_flight::InFlight;
use zapdos_core::settings::Settings;

const START: Duration = Duration::from_secs(30);
const PERIOD: Duration = Duration::from_secs(6 * 3600);
const RETRY: Duration = Duration::from_secs(15 * 60);
const IDLE: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Check,
    Download,
    Restart,
}

#[derive(Clone, Serialize)]
pub struct View {
    action: Option<Action>,
    label: &'static str,
    message: String,
    configured: bool,
}

impl View {
    fn new(action: Option<Action>, message: impl Into<String>) -> Self {
        let label = match action {
            Some(Action::Check) => "Buscar actualizaciones",
            Some(Action::Download) => "Descargar actualización",
            Some(Action::Restart) => "Actualizar y reiniciar",
            None => "Actualización en curso…",
        };
        Self {
            action,
            label,
            message: message.into(),
            configured: true,
        }
    }
}

struct State {
    view: Mutex<View>,
    requests: mpsc::SyncSender<Action>,
    dirty: Mutex<HashSet<String>>,
    last_activity: Mutex<Instant>,
}

#[tauri::command]
pub fn update_state(app: AppHandle) -> View {
    app.state::<State>().view.lock().unwrap().clone()
}

#[tauri::command]
pub fn update_dirty(window: WebviewWindow, dirty: bool) {
    let state = window.state::<State>();
    let mut pending = state.dirty.lock().unwrap();
    if dirty {
        pending.insert(window.label().to_owned());
    } else {
        pending.remove(window.label());
    }
}

pub fn activity(app: &AppHandle) {
    if let Some(state) = app.try_state::<State>() {
        *state.last_activity.lock().unwrap() = Instant::now();
    }
}

#[tauri::command]
pub fn update_action(app: AppHandle, action: Action) {
    let state = app.state::<State>();
    if state.view.lock().unwrap().action == Some(action) {
        let _ = state.requests.try_send(action);
    }
}

pub fn menu(app: &AppHandle) {
    let view = update_state(app.clone());
    if let Some(action) = view.action {
        update_action(app.clone(), action);
    }
    if view.action != Some(Action::Restart) {
        settings::open(app, Some("acerca"));
    }
}

fn publish(app: &AppHandle, view: View) {
    *app.state::<State>().view.lock().unwrap() = view.clone();
    status_icon::update(app, |m| m.update_label = Some(view.label));
    let _ = app.emit_to("settings", "updates://state", view);
}

pub fn start(app: &AppHandle) {
    let (requests, rx) = mpsc::sync_channel(1);
    let configured = !cfg!(debug_assertions) && app.updater().is_ok();
    let view = if configured {
        View::new(Some(Action::Check), "Sin comprobaciones en esta sesión.")
    } else {
        View {
            configured: false,
            action: None,
            label: "Buscar actualizaciones",
            message: "Esta compilación no tiene un canal de actualizaciones configurado.".into(),
        }
    };
    app.manage(State {
        requests,
        view: Mutex::new(view),
        dirty: Mutex::default(),
        last_activity: Mutex::new(Instant::now()),
    });
    if configured {
        let app = app.clone();
        std::thread::spawn(move || worker(&app, rx));
    }
}

fn automatic(s: Settings) -> bool {
    s.auto_check && s.auto_install
}

#[derive(Default)]
struct Activity {
    invocation: bool,
    chat: bool,
    editing: bool,
    dirty: bool,
    visible: bool,
}

impl Activity {
    fn allows_restart(&self, manual: bool, prefs: Settings, idle: Duration) -> bool {
        !self.invocation
            && !self.chat
            && !self.editing
            && !self.dirty
            && !self.visible
            && (manual || (automatic(prefs) && idle >= IDLE))
    }
}

fn safe(app: &AppHandle, manual: bool) -> bool {
    let state = app.state::<State>();
    let dirty = !state.dirty.lock().unwrap().is_empty();
    let activity = Activity {
        invocation: app.state::<InFlight>().is_live(),
        editing: launcher::EDITING.load(Ordering::Relaxed),
        chat: chat::active(app),
        dirty,
        visible: app
            .webview_windows()
            .iter()
            .any(|(label, w)| (!manual || label != "settings") && w.is_visible().unwrap_or(true)),
    };
    let idle = state.last_activity.lock().unwrap().elapsed();
    !QUITTING.load(Ordering::Relaxed) && activity.allows_restart(manual, settings::get(app), idle)
}

// La comprobación final y el reinicio se ejecutan juntos en el hilo principal.
// Si se abrió una ventana durante la instalación, el reinicio queda pendiente.
fn restart(app: &AppHandle, manual: bool) {
    let handle = app.clone();
    super::on_main(app, move || {
        if safe(&handle, manual) {
            tauri_plugin_single_instance::destroy(&handle);
            handle.restart();
        }
        publish(
            &handle,
            View::new(
                Some(Action::Restart),
                "Actualización instalada. Reinicio pendiente.",
            ),
        );
    });
}

fn check(app: &AppHandle) -> tauri_plugin_updater::Result<Option<Update>> {
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(90))
        .build()?;
    let mut found = tauri::async_runtime::block_on(updater.check())?;
    if let Some(update) = &mut found {
        update.timeout = Some(Duration::from_secs(90));
        let endpoint = app.config().plugins.0["updater"]["endpoints"][0]
            .as_str()
            .unwrap_or_default();
        let allowed = endpoint
            .strip_suffix("latest/download/latest.json")
            .is_some_and(|base| {
                update
                    .download_url
                    .as_str()
                    .starts_with(&format!("{base}download/v{}/", update.version))
            });
        if !allowed {
            return Err(tauri_plugin_updater::Error::Network(
                "Origen de actualización inesperado".into(),
            ));
        }
    }
    Ok(found)
}

fn worker(app: &AppHandle, rx: mpsc::Receiver<Action>) {
    let mut next = Instant::now() + START;
    let mut available: Option<Update> = None;
    let mut package: Option<Vec<u8>> = None;
    let mut installed = false;
    loop {
        let request = match rx.recv_timeout(START) {
            Ok(action) => {
                if update_state(app.clone()).action != Some(action) {
                    continue;
                }
                Some(action)
            }
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => return,
        };
        let prefs = settings::get(app);
        let manual = request.is_some();
        if installed || package.is_some() {
            if !safe(app, manual) {
                if manual {
                    publish(
                        app,
                        View::new(
                            Some(Action::Restart),
                            "Termina el chat, guarda los cambios y cierra las demás ventanas de Zapdos.",
                        ),
                    );
                    settings::open(app, Some("acerca"));
                }
                continue;
            }
            if let (Some(bytes), Some(update)) = (package.take(), available.as_ref()) {
                publish(app, View::new(None, "Instalando la actualización…"));
                if update.install(bytes).is_err() {
                    next = Instant::now() + RETRY;
                    available = None;
                    publish(
                        app,
                        View::new(Some(Action::Check), "No se pudo instalar la actualización."),
                    );
                    continue;
                }
                installed = true;
            }
            restart(app, manual);
            continue;
        }
        if request != Some(Action::Download) {
            if !manual && (!prefs.auto_check || Instant::now() < next) {
                continue;
            }
            publish(app, View::new(None, "Buscando actualizaciones…"));
            available = match check(app) {
                Ok(update) => update,
                Err(_) => {
                    next = Instant::now() + RETRY;
                    publish(
                        app,
                        View::new(
                            Some(Action::Check),
                            "No se pudo comprobar la versión. Inténtalo de nuevo.",
                        ),
                    );
                    continue;
                }
            };
            next = Instant::now() + PERIOD;
            let Some(update) = &available else {
                publish(
                    app,
                    View::new(Some(Action::Check), "Ya tienes la última versión."),
                );
                continue;
            };
            if !automatic(settings::get(app)) {
                publish(
                    app,
                    View::new(
                        Some(Action::Download),
                        format!("Zapdos {} disponible.", update.version),
                    ),
                );
                continue;
            }
        }
        if let Some(update) = &available {
            publish(
                app,
                View::new(None, "Descargando y verificando la actualización…"),
            );
            match tauri::async_runtime::block_on(update.download(|_, _| {}, || {})) {
                Ok(bytes) => {
                    package = Some(bytes);
                    activity(app);
                    publish(
                        app,
                        View::new(
                            Some(Action::Restart),
                            format!("Zapdos {} listo para instalar.", update.version),
                        ),
                    );
                }
                Err(_) => {
                    next = Instant::now() + RETRY;
                    publish(
                        app,
                        View::new(
                            Some(Action::Check),
                            "No se pudo descargar o verificar la actualización.",
                        ),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_restart_requires_both_preferences_and_idle_time() {
        let quiet = Activity::default();
        let prefs = Settings::default();
        assert!(!quiet.allows_restart(false, prefs, IDLE - Duration::from_secs(1)));
        assert!(quiet.allows_restart(false, prefs, IDLE));
        for disabled in [
            Settings {
                auto_check: false,
                ..prefs
            },
            Settings {
                auto_install: false,
                ..prefs
            },
        ] {
            assert!(!quiet.allows_restart(false, disabled, IDLE));
            assert!(quiet.allows_restart(true, disabled, Duration::ZERO));
        }
    }

    #[test]
    fn even_manual_restart_waits_for_work_to_finish() {
        for busy in [
            Activity {
                invocation: true,
                ..Default::default()
            },
            Activity {
                chat: true,
                ..Default::default()
            },
            Activity {
                editing: true,
                ..Default::default()
            },
            Activity {
                dirty: true,
                ..Default::default()
            },
            Activity {
                visible: true,
                ..Default::default()
            },
        ] {
            for manual in [false, true] {
                assert!(!busy.allows_restart(manual, Settings::default(), IDLE));
            }
        }
    }
}
