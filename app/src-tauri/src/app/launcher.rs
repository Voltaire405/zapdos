//! Launcher (tickets 10 y 02): su atajo solo consulta el destino y muestra la búsqueda; el
//! comando elegido lee lo que piden sus marcadores y sigue en la misma ventana como vista
//! de resultado.

use super::export::{EXPORT_ROW, EXPORT_TITLE};
use super::import::{IMPORT_ROW, IMPORT_TITLE};
use super::{
    WindowUi, config_path, current_config, hide, llm_for, notify, on_press, present, reopen,
    report, spawn_invocation,
};
use crate::hotkey::symbols;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::Shortcut;
use zapdos_core::config::{Argument, Config, ConfigHandle};
use zapdos_core::in_flight::Ticket;
use zapdos_core::invocation::{FOCUS_POLL, FOCUS_TIMEOUT};
use zapdos_core::invocation::{Launch, Outcome};
use zapdos_core::launcher::{Recents, fixed_row_matches, rank, uses};
use zapdos_platform::macos::ports;

/// La fila fija «Ajustes»: Enter la abre como ⌘, (`SETTINGS_ROW` en `keys.ts`).
const SETTINGS_ROW: &str = "zapdos:ajustes";
const SETTINGS_TITLE: &str = "Ajustes";
/// La fila fija «Crear comando»: abre el editor vacío (`CREATE_ROW` en `keys.ts`).
const CREATE_ROW: &str = "zapdos:crear";
const CREATE_TITLE: &str = "Crear comando";

/// El launcher abierto: lo que necesita la búsqueda y el canal por el que llega la elección
/// (`None` = cerrar sin ejecutar).
#[derive(Default)]
pub struct Picking(Mutex<Option<Picker>>);

struct Picker {
    config: Arc<Config>,
    recents: Recents,
    choice: mpsc::Sender<Option<(String, HashMap<String, String>)>>,
}

/// Lo que recibe la vista al abrirse: las filas y, si lo abrió el atajo de un comando con
/// argumentos, ese comando resaltado con el foco en su primer campo.
#[derive(Clone, Serialize)]
struct Opened {
    rows: Vec<Row>,
    highlight: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct Row {
    id: String,
    title: String,
    /// Atajo con los símbolos de macOS (`⌃⌥U`).
    hotkey: Option<String>,
    provider: String,
    model: String,
    /// Los campos que aparecen junto a la búsqueda al resaltarlo.
    arguments: Vec<Argument>,
    /// Qué leerá al ejecutarse («Usa: selección»); vacío si nada.
    uses: String,
}

/// Registra el atajo de `[launcher]` (`hotkey_macos` manda sobre `hotkey`).
pub fn register(app: &AppHandle, config: Arc<Config>) {
    let hotkey = config.launcher.effective_hotkey().to_string();
    let shortcut = match hotkey.parse::<Shortcut>() {
        Ok(s) => s,
        Err(e) => return eprintln!("zapdos: atajo del launcher `{hotkey}` no válido: {e}"),
    };
    let registered = on_press(app, shortcut, move |app| {
        toggle(app, config.clone(), Instant::now())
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
    if window.is_visible().unwrap_or(false) {
        close_launcher(app.clone(), app.state());
        return hide(app);
    }
    if reopen(app) {
        return;
    }
    // El editor sigue montado aunque el panel se ocultara: se vuelve a él con su borrador.
    if EDITING.load(Ordering::Relaxed) {
        return present(&window);
    }
    start(app, config, pressed, None);
}

/// El editor de comandos ocupa la ventana (desde `leave_launcher` hasta la siguiente
/// Invocación, que también es la que reabre el launcher al guardar o volver).
pub static EDITING: AtomicBool = AtomicBool::new(false);

/// El editor tiene cambios sin guardar: los atajos de comando se ignoran (no lo sustituyen
/// por la vista de resultado) mientras `EDITING` siga en pie.
pub static UNSAVED: AtomicBool = AtomicBool::new(false);

/// El editor avisa cada vez que su borrador pasa a tener (o deja de tener) cambios.
#[tauri::command]
pub fn editor_dirty(dirty: bool) {
    UNSAVED.store(dirty, Ordering::Relaxed);
}

/// Abre el launcher (Esc sobre un resultado pendiente reabierto).
pub fn open(app: &AppHandle) {
    if let Some(config) = current_config(app) {
        start(app, config, Instant::now(), None);
    }
}

/// Mientras se elige, la Invocación cuenta como en vuelo: los atajos de comando se ignoran.
/// `highlight`: el comando que se resalta al abrir (su atajo, si pide argumentos).
pub fn start(
    app: &AppHandle,
    config: Arc<Config>,
    pressed: Instant,
    highlight: Option<String>,
) -> bool {
    spawn_invocation(app, move |app, ticket| {
        pick_and_run(app, config, ticket, pressed, highlight)
    })
}

fn pick_and_run(
    app: &AppHandle,
    config: Arc<Config>,
    ticket: Ticket,
    pressed: Instant,
    highlight: Option<String>,
) {
    let ports = ports();
    // Solo el destino y las protecciones: ni selección, ni clipboard, ni ⌘C al abrir.
    let launch = match Launch::begin(&ports, &[]) {
        Ok(launch) => launch,
        Err(r) => {
            eprintln!("zapdos: launcher sin destino: {r}");
            if r.outcome == Outcome::Protected {
                notify(app, super::PROTECTED);
            }
            return;
        }
    };
    let window = app.get_webview_window("main").expect("ventana main");
    let recents = recents_path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or_else(Recents::default, |s| Recents::parse(&s));
    let (choice_tx, choice) = mpsc::channel();
    let picker = Picker {
        config: config.clone(),
        recents: recents.clone(),
        choice: choice_tx,
    };
    let rows = picker.rows("");
    if cfg!(debug_assertions) {
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        eprintln!("zapdos: launcher filas={}", ids.join(","));
    }
    *app.state::<Picking>().0.lock().unwrap() = Some(picker);
    let highlighted = highlight
        .as_deref()
        .map_or(String::new(), |id| format!(" resaltado={id}"));
    let _ = window.emit("launcher://open", Opened { rows, highlight });
    present(&window);
    eprintln!(
        "zapdos: launcher visible_ms={:.1}{highlighted}",
        pressed.elapsed().as_secs_f64() * 1e3
    );
    // Cerrar sin elegir suelta `launch`, que no leyó nada.
    let Ok(Some((id, arguments))) = choice.recv() else {
        return;
    };
    if id == IMPORT_ROW {
        hide(app);
        return super::import::run(app, None);
    }
    if id == EXPORT_ROW {
        hide(app);
        return super::export::run(app, arguments.get("command").cloned(), None);
    }
    let Some(command) = config.command(&id) else {
        return;
    };
    if let Some(path) = recents_path(app) {
        let mut recents = recents;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        recents.record(&id, now);
        let _ = std::fs::write(path, recents.to_json());
    }
    // Antes de leer la key: el diálogo del llavero nunca recibe el ⌘C simulado.
    let launch = match launch.read(command, &mut || yield_keyboard(&window)) {
        Ok(launch) => launch,
        Err(r) => {
            hide(app);
            return report(app, &window, &r);
        }
    };
    let llm = match llm_for(app, command) {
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
        streaming: ticket.streaming,
        actions: ticket.actions,
    };
    super::status_icon::update(app, |m| m.push_recent(&id, &command.title));
    let delay = super::settings::get(app).restore_delay();
    let r = launch.run(command, arguments, &*llm, &ticket.cancel, delay, &mut ui);
    if matches!(r.outcome, Outcome::Empty(_)) {
        hide(app); // la vista de resultado nunca llegó a abrirse
    }
    report(app, &window, &r);
}

/// Antes de la copia simulada: oculta el panel y espera (hasta `FOCUS_TIMEOUT`) a que deje
/// de ser la ventana clave, para que el ⌘C llegue al destino. `false` si no lo deja.
fn yield_keyboard(window: &tauri::WebviewWindow) -> bool {
    hide(window.app_handle());
    let t = Instant::now();
    while window.is_focused().unwrap_or(false) {
        if t.elapsed() >= FOCUS_TIMEOUT {
            return false;
        }
        std::thread::sleep(FOCUS_POLL);
    }
    true
}

/// `recents.json` junto a `commands.toml` (en macOS, la misma carpeta que los datos).
fn recents_path(app: &AppHandle) -> Option<PathBuf> {
    Some(config_path(app)?.with_file_name("recents.json"))
}

impl Picker {
    fn rows(&self, query: &str) -> Vec<Row> {
        let commands = &self.config.commands;
        let create = fixed_row_matches(CREATE_TITLE, query).then(|| Row {
            id: CREATE_ROW.into(),
            title: CREATE_TITLE.into(),
            hotkey: None,
            provider: String::new(),
            model: String::new(),
            arguments: vec![],
            uses: String::new(),
        });
        rank(commands, query, &self.recents)
            .into_iter()
            .map(|i| {
                let c = &commands[i];
                Row {
                    id: c.id.get_ref().clone(),
                    title: c.title.clone(),
                    hotkey: c.hotkey.as_deref().map(symbols),
                    provider: c.registry_model().provider.to_string(),
                    model: c.registry_model().id.to_string(),
                    arguments: c.arguments(),
                    uses: uses(c),
                }
            })
            .chain(create)
            .chain(fixed_row_matches(IMPORT_TITLE, query).then(|| Row {
                id: IMPORT_ROW.into(),
                title: IMPORT_TITLE.into(),
                hotkey: None,
                provider: String::new(),
                model: String::new(),
                arguments: vec![],
                uses: String::new(),
            }))
            .chain(fixed_row_matches(EXPORT_TITLE, query).then(|| Row {
                id: EXPORT_ROW.into(),
                title: EXPORT_TITLE.into(),
                hotkey: None,
                provider: String::new(),
                model: String::new(),
                arguments: vec![],
                uses: String::new(),
            }))
            .chain(fixed_row_matches(SETTINGS_TITLE, query).then(|| Row {
                id: SETTINGS_ROW.into(),
                title: SETTINGS_TITLE.into(),
                hotkey: Some("⌘,".into()),
                provider: String::new(),
                model: String::new(),
                arguments: vec![],
                uses: String::new(),
            }))
            .collect()
    }
}

/// El editor de comandos ocupa la ventana: el launcher deja de elegir, sin ocultarla, para
/// que la Invocación deje de estar en vuelo y los atajos de comando sigan funcionando.
#[tauri::command]
pub fn leave_launcher(state: tauri::State<Picking>) {
    EDITING.store(true, Ordering::Relaxed);
    UNSAVED.store(false, Ordering::Relaxed);
    if let Some(p) = state.0.lock().unwrap().take() {
        let _ = p.choice.send(None);
    }
}

/// Vuelta del editor sin guardar: el launcher con la configuración vigente.
#[tauri::command]
pub fn open_launcher(app: AppHandle) {
    open(&app);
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

/// Enter (o ⌘Enter: la vista no ofrece la acción primaria) sobre una fila, con lo escrito
/// en sus campos de argumento (por nombre).
#[tauri::command]
pub fn launch(state: tauri::State<Picking>, id: String, arguments: HashMap<String, String>) {
    if let Some(p) = state.0.lock().unwrap().take() {
        let _ = p.choice.send(Some((id, arguments)));
    }
}

/// ⌘K → Eliminar, ya confirmado: borra el comando del toml (su atajo se suelta al rearmar) y
/// devuelve las filas de `query` sin él; el launcher sigue abierto. `async`: rearmar los
/// atajos necesita el hilo principal libre.
#[tauri::command]
pub async fn delete_command(app: AppHandle, id: String, query: String) -> Result<Vec<Row>, String> {
    let handle = app
        .try_state::<ConfigHandle>()
        .ok_or("No se encontró commands.toml")?;
    let written = handle.edit(|src| zapdos_core::config::delete_command(src, &id));
    let config = match written {
        Ok(written) => written.or_else(|| current_config(&app)),
        Err(e) => {
            eprintln!("zapdos: comando sin eliminar: {e}");
            notify(&app, &format!("No se pudo eliminar el comando: {e}"));
            return Err(e);
        }
    };
    eprintln!("zapdos: comando eliminado id={id}");
    if let Some(config) = &config {
        super::applied(&app, config);
    }
    let state = app.state::<Picking>();
    let mut picking = state.0.lock().unwrap();
    let Some(picker) = picking.as_mut() else {
        return Ok(vec![]);
    };
    if let Some(config) = config {
        picker.config = config;
    }
    let rows = picker.rows(&query);
    if cfg!(debug_assertions) {
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        eprintln!("zapdos: launcher filas={}", ids.join(","));
    }
    Ok(rows)
}

/// Esc con la búsqueda vacía o el atajo con la ventana visible.
#[tauri::command]
pub fn close_launcher(app: AppHandle, state: tauri::State<Picking>) {
    if let Some(p) = state.0.lock().unwrap().take() {
        hide(&app);
        let _ = p.choice.send(None);
    }
}
