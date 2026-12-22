use super::shortcut::{self, Shortcut};
use super::{
    config_path, current_config, hide, notify, present, report, run_launch, spawn_invocation,
};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use zapdos_core::config::{Config, Marker};
use zapdos_core::drafts;
use zapdos_core::in_flight::Ticket;
use zapdos_core::invocation::{FOCUS_POLL, FOCUS_TIMEOUT};
use zapdos_core::invocation::{Launch, Outcome};
use zapdos_core::launcher::{Application, Choice, Fixed, Recents, Row, RowKind, rows};
use zapdos_platform::applications;
use zapdos_platform::macos::ports;

const SETTINGS_ROW: &str = "zapdos:ajustes";
const SETTINGS_TITLE: &str = "Ajustes";
const NOTES_ROW: &str = "zapdos:notas";
const NOTES_TITLE: &str = "Zapdos Notes";
pub const CLIPBOARD_ROW: &str = "zapdos:portapapeles";
const CLIPBOARD_TITLE: &str = "Historial del portapapeles";
const CREATE_ROW: &str = "zapdos:crear";
const CREATE_TITLE: &str = "Crear comando";
const IMPORT_ROW: &str = "zapdos:importar";
const IMPORT_TITLE: &str = "Importar comandos";
const EXPORT_ROW: &str = "zapdos:exportar";
const EXPORT_TITLE: &str = "Exportar comandos";

/// La elección `None` cierra sin ejecutar.
#[derive(Default)]
pub struct Picking(Mutex<Option<Picker>>);

// Cada apertura conserva su lista: una actualización nunca cambia el destino de un id.
static APPLICATIONS: std::sync::LazyLock<Mutex<Arc<[Application]>>> =
    std::sync::LazyLock::new(Mutex::default);

pub fn index_applications() {
    std::thread::spawn(|| {
        loop {
            let apps = applications::installed();
            *APPLICATIONS.lock().unwrap() = apps.into();
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    });
}

struct Picker {
    applications: Arc<[Application]>,
    config: Arc<Config>,
    recents: Recents,
    /// Los Borradores al abrir el launcher, del último guardado al primero.
    drafts: Vec<drafts::Entry>,
    choice: mpsc::Sender<Option<Choice>>,
}

/// `highlight`: si lo abrió el atajo de un comando con argumentos, ese comando, con el foco en
/// su primer campo. `clipboard`: lo abrió el atajo del historial, que se muestra directamente.
/// `target`: el nombre del destino («Pegar en Notas»).
#[derive(Clone, Serialize)]
struct Opened {
    rows: Vec<Row>,
    highlight: Option<String>,
    clipboard: bool,
    target: Option<String>,
    /// El resultado de la acción que trajo de vuelta al launcher (guardar un comando, un fallo).
    notice: Option<Notice>,
}

/// Lo que dice la píldora del pie del launcher (`Toast.tsx`): `ok` o fallo, título y detalle.
#[derive(Clone, Serialize)]
pub struct Notice {
    ok: bool,
    title: String,
    detail: Option<String>,
}

/// El aviso para la próxima apertura: quien vuelve al launcher lo deja aquí y `pick_and_run` lo
/// entrega con las filas (abrir es asíncrono: un evento aparte llegaría antes o después).
static NOTICE: Mutex<Option<Notice>> = Mutex::new(None);

pub fn notice(ok: bool, title: String, detail: Option<String>) {
    *NOTICE.lock().unwrap() = Some(Notice { ok, title, detail });
}

pub fn register(app: &AppHandle, config: Arc<Config>) {
    let hotkey = config.launcher.effective_hotkey().to_string();
    super::bind(app, &hotkey, "launcher", move |app| {
        toggle(app, config.clone(), Instant::now())
    });
}

pub fn toggle(app: &AppHandle, config: Arc<Config>, pressed: Instant) {
    shortcut::press(app, Shortcut::Launcher, Some(config), pressed);
}

/// El editor de comandos ocupa la ventana (desde `leave_launcher` hasta la siguiente
/// Invocación, que también es la que reabre el launcher al guardar o volver).
pub static EDITING: AtomicBool = AtomicBool::new(false);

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
    let applications = APPLICATIONS.lock().unwrap().clone();
    let picker = Picker {
        applications: applications.clone(),
        config: config.clone(),
        recents: recents.clone(),
        drafts: super::editor::with_drafts(app, |s| s.list()).unwrap_or_default(),
        choice: choice_tx,
    };
    let rows = picker.rows("");
    log_rows(&rows);
    *app.state::<Picking>().0.lock().unwrap() = Some(picker);
    let highlighted = highlight
        .as_deref()
        .map_or(String::new(), |id| format!(" resaltado={id}"));
    let clipboard = highlight.as_deref() == Some(CLIPBOARD_ROW);
    let opened = Opened {
        rows,
        highlight: highlight.filter(|_| !clipboard),
        clipboard,
        target: launch.destination().name.clone(),
        notice: NOTICE.lock().unwrap().take(),
    };
    let destino = opened.target.clone().unwrap_or_default();
    let _ = window.emit("launcher://open", opened);
    present(&window);
    eprintln!(
        "zapdos: launcher visible_ms={:.1}{highlighted} destino={destino}",
        pressed.elapsed().as_secs_f64() * 1e3
    );
    // Cerrar sin elegir suelta `launch`, que no leyó nada.
    let Ok(Some(choice)) = choice.recv() else {
        return;
    };
    let fixed_used = match &choice {
        Choice::Notes => Some(NOTES_ROW),
        Choice::Paste { .. } => Some(CLIPBOARD_ROW),
        Choice::Import => Some(IMPORT_ROW),
        Choice::Export { command: None } => Some(EXPORT_ROW),
        _ => None,
    };
    if let Some(id) = fixed_used {
        record_recent(app, recents.clone(), id);
    }
    let (id, arguments, source) = match choice {
        Choice::Application { id } => {
            hide(app);
            let selected = application(&applications, &id);
            if !selected.is_some_and(applications::open) {
                notify(app, "No se pudo abrir la aplicación.");
            }
            return;
        }
        Choice::Chat => {
            super::BACK_TO_LAUNCHER.store(true, Ordering::Relaxed);
            match super::run_chat(app, &window, launch, ticket) {
                Ok(r) => report(app, "Chat", &r),
                Err(e) => {
                    hide(app);
                    notify(app, &e);
                }
            }
            return;
        }
        Choice::Notes => {
            hide(app);
            return super::notes::open(app);
        }
        Choice::Paste { entry, action } => {
            let destination = launch.destination();
            return super::clipboard::deliver(app, destination, &entry, action, &mut || {
                yield_keyboard(&window)
            });
        }
        Choice::Import => {
            hide(app);
            return super::import::run(app, None);
        }
        Choice::Export { command } => {
            hide(app);
            return super::export::run(app, command, None);
        }
        Choice::Run {
            id,
            arguments,
            source,
        } => (id, arguments, source),
    };
    let Some(command) = config.command(&id) else {
        return;
    };
    record_recent(app, recents, &id);
    // Antes de leer la key: el diálogo del llavero nunca recibe el ⌘C simulado.
    let pick = source.as_deref().and_then(Marker::from_source);
    let launch = match launch.read(command, pick.as_ref(), &mut || yield_keyboard(&window)) {
        Ok(launch) => launch,
        Err(r) => {
            hide(app);
            return report(app, &command.title, &r);
        }
    };
    super::status_icon::update(app, |m| m.push_recent(&id, &command.title));
    super::BACK_TO_LAUNCHER.store(true, Ordering::Relaxed);
    let r = match run_launch(app, &window, command, launch, arguments, ticket) {
        Ok(r) => r,
        Err(e) => {
            hide(app);
            return notify(app, &e);
        }
    };
    report(app, &command.title, &r);
}

/// Antes de la copia simulada: oculta el panel y espera (hasta `FOCUS_TIMEOUT`) a que
/// ninguna ventana de Zapdos sea la clave (o a que lo sea Notes, si es el destino), para que el
/// ⌘C llegue al destino. `false` si no.
pub(crate) fn yield_keyboard(window: &tauri::WebviewWindow) -> bool {
    let app = window.app_handle();
    hide(app);
    let notes = super::notes::take_keyboard(app);
    let t = Instant::now();
    let settled = || {
        app.webview_windows().iter().all(|(label, w)| {
            w.is_focused().unwrap_or(false) == (notes && label == super::notes::WINDOW)
        })
    };
    while !settled() {
        if t.elapsed() >= FOCUS_TIMEOUT {
            return false;
        }
        std::thread::sleep(FOCUS_POLL);
    }
    true
}

fn record_recent(app: &AppHandle, mut recents: Recents, id: &str) {
    let Some(path) = recents_path(app) else {
        return;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    recents.record(id, now);
    let _ = std::fs::write(path, recents.to_json());
}

fn recents_path(app: &AppHandle) -> Option<PathBuf> {
    Some(config_path(app)?.with_file_name("recents.json"))
}

impl Picker {
    /// Las filas fijas se definen aquí: sus ids viven en esta app y sus atajos en la
    /// configuración.
    fn rows(&self, query: &str) -> Vec<Row> {
        let fixed = |id, title, hotkey: Option<String>, kind| Fixed {
            id,
            title,
            hotkey,
            kind,
        };
        let fixed = [
            fixed(
                NOTES_ROW,
                NOTES_TITLE,
                self.config.notes.hotkey.clone(),
                RowKind::Notes,
            ),
            fixed(
                CLIPBOARD_ROW,
                CLIPBOARD_TITLE,
                self.config.clipboard.hotkey.clone(),
                RowKind::Clipboard,
            ),
            fixed(CREATE_ROW, CREATE_TITLE, None, RowKind::Create),
            fixed(IMPORT_ROW, IMPORT_TITLE, None, RowKind::Import),
            fixed(EXPORT_ROW, EXPORT_TITLE, None, RowKind::Export),
            fixed(
                SETTINGS_ROW,
                SETTINGS_TITLE,
                Some("Cmd+,".into()),
                RowKind::Settings,
            ),
        ];
        rows(
            &self.config.commands,
            &fixed,
            &self.drafts,
            &self.applications,
            &self.recents,
            query,
        )
    }
}

/// El editor de comandos ocupa la ventana: el launcher deja de elegir, sin ocultarla, para
/// que la Invocación deje de estar en vuelo y los atajos de comando sigan funcionando.
#[tauri::command]
pub fn leave_launcher(state: tauri::State<Picking>) {
    EDITING.store(true, Ordering::Relaxed);
    super::editor::forget_form();
    if let Some(p) = state.0.lock().unwrap().take() {
        let _ = p.choice.send(None);
    }
}

#[tauri::command]
pub fn open_launcher(app: AppHandle) {
    open(&app);
}

fn application<'a>(apps: &'a [Application], id: &str) -> Option<&'a Application> {
    apps.get(id.strip_prefix("app:")?.parse::<usize>().ok()?)
}

/// La vista solo puede solicitar iconos por id de esta apertura del launcher.
#[tauri::command]
pub async fn application_icon(
    state: tauri::State<'_, Picking>,
    id: String,
) -> Result<tauri::ipc::Response, ()> {
    let apps = state
        .0
        .lock()
        .unwrap()
        .as_ref()
        .ok_or(())?
        .applications
        .clone();
    let app = application(&apps, &id).ok_or(())?;
    applications::icon(&app.path)
        .map(tauri::ipc::Response::new)
        .ok_or(())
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

#[tauri::command]
pub fn launch(state: tauri::State<Picking>, choice: Choice) {
    if let Some(p) = state.0.lock().unwrap().take() {
        let _ = p.choice.send(Some(choice));
    }
}

/// Ya confirmado en la vista. `async`: rearmar los atajos necesita el hilo principal libre.
#[tauri::command]
pub async fn delete_command(app: AppHandle, id: String, query: String) -> Result<Vec<Row>, String> {
    let written = super::edit_config(&app, |src| zapdos_core::config::delete_command(src, &id));
    let config = match written {
        Ok(written) => written.or_else(|| current_config(&app)),
        Err(e) => {
            // La vista muestra el error en su píldora del pie.
            eprintln!("zapdos: comando sin eliminar: {e}");
            return Err(e);
        }
    };
    eprintln!("zapdos: comando eliminado id={id}");
    Ok(refreshed(&app, &query, |picker| {
        if let Some(config) = config {
            picker.config = config;
        }
    }))
}

#[tauri::command]
pub fn discard_draft(app: AppHandle, key: drafts::Key, query: String) -> Result<Vec<Row>, String> {
    super::editor::try_drafts(&app, "descartar", |s| s.discard(&key))?;
    eprintln!("zapdos: borrador descartado key={key}");
    Ok(refreshed(&app, &query, |picker| {
        picker.drafts.retain(|d| d.key != key)
    }))
}

fn refreshed(app: &AppHandle, query: &str, change: impl FnOnce(&mut Picker)) -> Vec<Row> {
    let state = app.state::<Picking>();
    let mut picking = state.0.lock().unwrap();
    let Some(picker) = picking.as_mut() else {
        return vec![];
    };
    change(picker);
    let rows = picker.rows(query);
    log_rows(&rows);
    rows
}

/// El launcher abierto pasa a la configuración vigente.
pub fn config_changed(app: &AppHandle) {
    let config = current_config(app);
    if let (Some(p), Some(c)) = (app.state::<Picking>().0.lock().unwrap().as_mut(), config) {
        p.config = c;
    }
}

/// Solo en depuración (lo leen los e2e).
fn log_rows(rows: &[Row]) {
    if cfg!(debug_assertions) {
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        eprintln!("zapdos: launcher filas={}", ids.join(","));
    }
}

#[tauri::command]
pub fn close_launcher(app: AppHandle, state: tauri::State<Picking>) {
    if let Some(p) = state.0.lock().unwrap().take() {
        hide(&app);
        let _ = p.choice.send(None);
    }
}
