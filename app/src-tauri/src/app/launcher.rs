//! Launcher (ticket 10): su atajo captura el destino, muestra la búsqueda y el comando
//! elegido sigue en la misma ventana como vista de resultado.

use super::{
    CACHE, REOPENED, WindowUi, config_path, hide, llm_for, notify, present, reopen, report,
    yield_focus,
};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use zapdos_core::config::{Config, Inputs, Source};
use zapdos_core::invocation::{Action, Launch, Outcome, Ports};
use zapdos_core::launcher::{Recents, RowState, context, rank, row_state};
use zapdos_core::live::Live;
use zapdos_platform::macos::{MacOs, app_name};

/// Atajo del launcher si `[launcher]` no indica ninguno.
pub const DEFAULT_HOTKEY: &str = "Alt+Space";

/// El launcher abierto: lo que necesita la búsqueda y el canal por el que llega la elección
/// (`None` = cerrar sin ejecutar).
#[derive(Default)]
pub struct Picking(Mutex<Option<Picker>>);

/// La configuración del atajo, para abrir el launcher sin pulsarlo (Esc sobre un pendiente).
#[derive(Default)]
pub struct Loaded(Mutex<Option<Arc<Config>>>);

struct Picker {
    config: Arc<Config>,
    inputs: Inputs,
    recents: Recents,
    choice: mpsc::Sender<Option<(String, Option<String>)>>,
}

#[derive(Clone, Serialize)]
pub struct Row {
    id: String,
    title: String,
    hotkey: Option<String>,
    provider: String,
    model: String,
    state: RowState,
    /// Acepta argumento: Tab abre el campo.
    argument: bool,
}

#[derive(Clone, Serialize)]
struct Opened {
    source: String,
    preview: String,
    rows: Vec<Row>,
}

/// Registra el atajo de `[launcher]` (`hotkey_macos` manda sobre `hotkey`).
pub fn register(app: &AppHandle, config: Arc<Config>) {
    *app.state::<Loaded>().0.lock().unwrap() = Some(config.clone());
    let l = &config.launcher;
    let hotkey = l
        .hotkey_macos
        .as_deref()
        .or(l.hotkey.as_deref())
        .unwrap_or(DEFAULT_HOTKEY)
        .to_string();
    let shortcut = match hotkey.parse::<Shortcut>() {
        Ok(s) => s,
        Err(e) => return eprintln!("zapdos: atajo del launcher `{hotkey}` no válido: {e}"),
    };
    let registered = app
        .global_shortcut()
        .on_shortcut(shortcut, move |app, _, e| {
            if e.state == ShortcutState::Pressed {
                toggle(app, config.clone(), Instant::now());
            }
        });
    match registered {
        Ok(()) => eprintln!("zapdos: atajo {hotkey} → launcher"),
        Err(e) => eprintln!("zapdos: no se pudo registrar el launcher `{hotkey}`: {e}"),
    }
}

/// Con la ventana visible la oculta: el launcher se cierra y un resultado queda pendiente.
/// Si no, reabre el resultado pendiente o en vuelo y, si no lo hay, abre el launcher.
pub fn toggle(app: &AppHandle, config: Arc<Config>, pressed: Instant) {
    let window = app.get_webview_window("main").expect("ventana main");
    let mut opened = OPENED_AT.lock().unwrap();
    if window.is_visible().unwrap_or(false) {
        // El plugin a veces entrega dos «Pressed» por pulsación: el segundo cerraría la
        // ventana recién abierta.
        if is_echo(*opened, pressed) {
            return;
        }
        close_launcher(app.clone(), app.state());
        return hide(app);
    }
    *opened = Some(pressed);
    drop(opened);
    if !reopen(app) {
        start(app, config, pressed);
    }
}

/// Cuándo abrió el atajo la ventana por última vez.
static OPENED_AT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
/// Una pulsación que llega a menos de esto de la apertura es un eco, no un cierre.
const ECHO: std::time::Duration = std::time::Duration::from_millis(300);

fn is_echo(opened: Option<Instant>, pressed: Instant) -> bool {
    opened.is_some_and(|o| pressed.saturating_duration_since(o) < ECHO)
}

#[cfg(test)]
mod echo {
    use super::*;
    use std::time::Duration;

    #[test]
    fn una_segunda_pulsacion_inmediata_no_cierra_la_ventana_recien_abierta() {
        let t = Instant::now();
        assert!(is_echo(Some(t), t + Duration::from_millis(20)));
        assert!(!is_echo(Some(t), t + Duration::from_millis(400)));
        assert!(!is_echo(None, t));
    }
}

/// Abre el launcher (Esc sobre un resultado pendiente reabierto).
pub fn open(app: &AppHandle) {
    let config = app.state::<Loaded>().0.lock().unwrap().clone();
    if let Some(config) = config {
        start(app, config, Instant::now());
    }
}

/// Mientras se elige, la Invocación cuenta como en vuelo: los atajos de comando se ignoran.
fn start(app: &AppHandle, config: Arc<Config>, pressed: Instant) {
    let Some(ticket) = app.state::<Live>().begin() else {
        return notify(app, "Ya hay una invocación en curso");
    };
    REOPENED.store(false, Ordering::Relaxed);
    let app = app.clone();
    std::thread::spawn(move || {
        let live = app.state::<Live>();
        let _turn = live.turn();
        yield_focus(&app);
        pick_and_run(
            &app,
            config,
            &ticket.cancel,
            ticket.streaming.clone(),
            ticket.actions,
            pressed,
        );
        live.end(ticket.id);
    });
}

fn pick_and_run(
    app: &AppHandle,
    config: Arc<Config>,
    cancel: &AtomicBool,
    streaming: Arc<AtomicBool>,
    actions: mpsc::Receiver<Action>,
    pressed: Instant,
) {
    let ports = Ports {
        focus: &MacOs,
        selection: &MacOs,
        clipboard: &MacOs,
        keyboard: &MacOs,
        cache: &CACHE,
    };
    let launch = match Launch::begin(&ports) {
        Ok(launch) => launch,
        Err(r) => return eprintln!("zapdos: launcher sin destino: {r}"),
    };
    let window = app.get_webview_window("main").expect("ventana main");
    let recents = recents_path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or_else(Recents::default, |s| Recents::parse(&s));
    let destination = launch.destination();
    let name = app_name(destination)
        .or_else(|| destination.bundle_id.clone())
        .unwrap_or_default();
    let (source, preview) = context(&launch.inputs, &name);
    let (choice_tx, choice) = mpsc::channel();
    let picker = Picker {
        config: config.clone(),
        inputs: launch.inputs.clone(),
        recents,
        choice: choice_tx,
    };
    let rows = picker.rows("");
    *app.state::<Picking>().0.lock().unwrap() = Some(picker);
    let _ = window.emit(
        "launcher://open",
        Opened {
            source,
            preview,
            rows,
        },
    );
    present(&window);
    eprintln!(
        "zapdos: launcher visible_ms={:.1}",
        pressed.elapsed().as_secs_f64() * 1e3
    );
    // Cerrar sin elegir suelta `launch`: el guard restaura el clipboard.
    let Ok(Some((id, argument))) = choice.recv() else {
        return;
    };
    let Some(command) = config.command(&id) else {
        return;
    };
    if let Some(path) = recents_path(app) {
        let mut recents = Recents::parse(&std::fs::read_to_string(&path).unwrap_or_default());
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        recents.record(&id, now);
        let _ = std::fs::write(path, recents.to_json());
    }
    // Con la ventana ya visible: si el llavero pregunta, el destino sigue capturado.
    let llm = match llm_for(app, command, &config) {
        Ok(llm) => llm,
        Err(e) => {
            eprintln!("zapdos: {e}");
            hide(app);
            return notify(app, &e);
        }
    };
    let mut ui = WindowUi {
        app: app.clone(),
        window: window.clone(),
        title: command.title.clone(),
        streaming,
        actions,
    };
    super::status_icon::update(app, |m| m.used(&id, &command.title));
    let delay = super::settings::get(app).restore_delay();
    let r = launch.run(command, argument, &*llm, cancel, delay, &mut ui);
    super::status_icon::update(app, |m| m.running = None);
    if r.outcome == Outcome::NoInput {
        hide(app); // la vista de resultado nunca llegó a abrirse
    }
    report(app, &window, &r);
}

/// `recents.json` junto a `commands.toml` (en macOS, la misma carpeta que los datos).
fn recents_path(app: &AppHandle) -> Option<PathBuf> {
    Some(config_path(app)?.with_file_name("recents.json"))
}

impl Picker {
    fn rows(&self, query: &str) -> Vec<Row> {
        let commands = &self.config.commands;
        rank(commands, query, &self.recents)
            .into_iter()
            .map(|i| {
                let c = &commands[i];
                Row {
                    id: c.id.get_ref().clone(),
                    title: c.title.clone(),
                    hotkey: c.hotkey.clone(),
                    provider: c.provider.get_ref().clone(),
                    model: c.model.clone(),
                    state: row_state(c, &self.inputs),
                    argument: c.input.contains(&Source::Argument),
                }
            })
            .collect()
    }
}

#[tauri::command]
pub fn search(state: tauri::State<Picking>, query: String) -> Vec<Row> {
    state
        .0
        .lock()
        .unwrap()
        .as_ref()
        .map_or_else(Vec::new, |p| p.rows(&query))
}

/// Enter (o ⌘Enter: la vista no ofrece la acción primaria) sobre una fila.
#[tauri::command]
pub fn launch(state: tauri::State<Picking>, id: String, argument: Option<String>) {
    if let Some(p) = state.0.lock().unwrap().take() {
        let _ = p
            .choice
            .send(Some((id, argument.filter(|a| !a.is_empty()))));
    }
}

/// Esc con la búsqueda vacía o el atajo con la ventana visible.
#[tauri::command]
pub fn close_launcher(app: AppHandle, state: tauri::State<Picking>) {
    if let Some(p) = state.0.lock().unwrap().take() {
        hide(&app);
        let _ = p.choice.send(None);
    }
}
