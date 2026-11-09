//! Launcher (tickets 10 y 02): su atajo solo consulta el destino y muestra la búsqueda; el
//! comando elegido lee lo que piden sus marcadores y sigue en la misma ventana como vista
//! de resultado.

use super::shortcut::{self, Shortcut};
use super::{
    config_path, current_config, hide, notify, present, report, run_launch, spawn_invocation,
};
use crate::hotkey::symbols;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use zapdos_core::config::{Argument, Config, Marker};
use zapdos_core::drafts;
use zapdos_core::in_flight::Ticket;
use zapdos_core::invocation::{FOCUS_POLL, FOCUS_TIMEOUT};
use zapdos_core::invocation::{Launch, Outcome};
use zapdos_core::launcher::{Choice, Hit, Recents, RowKind, rank, suggestions, uses};
use zapdos_platform::macos::ports;

/// La fila fija «Ajustes»: Enter la abre como ⌘,.
const SETTINGS_ROW: &str = "zapdos:ajustes";
const SETTINGS_TITLE: &str = "Ajustes";
/// La fila fija «Zapdos Notes»: abre la ventana de notas.
const NOTES_ROW: &str = "zapdos:notas";
const NOTES_TITLE: &str = "Zapdos Notes";
/// La fila fija «Historial del portapapeles»: la vista del historial, dentro del launcher.
pub const CLIPBOARD_ROW: &str = "zapdos:portapapeles";
const CLIPBOARD_TITLE: &str = "Historial del portapapeles";
/// La fila fija «Crear comando»: abre el editor vacío.
const CREATE_ROW: &str = "zapdos:crear";
const CREATE_TITLE: &str = "Crear comando";
/// La fila fija «Importar comandos»: el panel de abrir archivo (`app::import`).
const IMPORT_ROW: &str = "zapdos:importar";
const IMPORT_TITLE: &str = "Importar comandos";
/// La fila fija «Exportar comandos»: el panel de guardar (`app::export`).
const EXPORT_ROW: &str = "zapdos:exportar";
const EXPORT_TITLE: &str = "Exportar comandos";

/// El launcher abierto: lo que necesita la búsqueda y el canal por el que llega la elección
/// (`None` = cerrar sin ejecutar).
#[derive(Default)]
pub struct Picking(Mutex<Option<Picker>>);

struct Picker {
    config: Arc<Config>,
    recents: Recents,
    /// Los Borradores al abrir el launcher, del último guardado al primero.
    drafts: Vec<drafts::Entry>,
    choice: mpsc::Sender<Option<Choice>>,
}

/// Lo que recibe la vista al abrirse: las filas y, si lo abrió el atajo de un comando con
/// argumentos, ese comando resaltado con el foco en su primer campo. `clipboard`: lo abrió el
/// atajo del historial, que se muestra directamente. `target`: el nombre del destino («Pegar en
/// Notas»).
#[derive(Clone, Serialize)]
struct Opened {
    rows: Vec<Row>,
    highlight: Option<String>,
    clipboard: bool,
    target: Option<String>,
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
    /// Los tipos de entrada que usa (`selection`, `clipboard`, `either`, `argument`); vacío si ninguno.
    uses: Vec<&'static str>,
    /// Las fuentes entre las que elige el usuario (radios); vacío si el prompt no tiene `{a|b}`.
    sources: Vec<&'static str>,
    /// El encabezado que va sobre esta fila («Sugerencias», «Comandos»); solo la primera de
    /// cada sección, y solo con la búsqueda vacía y algún comando ya usado (o algún Borrador).
    section: Option<&'static str>,
    /// La clave del Borrador (`drafts::Entry::key`) si la fila es uno; Enter lo abre en el editor.
    draft: Option<String>,
    /// La clase de la fila: de ella decide la UI qué hace Enter.
    kind: RowKind,
    /// La etiqueta de la acción de Enter («Ejecutar», «Abrir borrador»…).
    enter: &'static str,
}

/// Registra el atajo de `[launcher]` (`hotkey_macos` manda sobre `hotkey`).
pub fn register(app: &AppHandle, config: Arc<Config>) {
    let hotkey = config.launcher.effective_hotkey().to_string();
    super::bind(app, &hotkey, "launcher", move |app| {
        toggle(app, config.clone(), Instant::now())
    });
}

/// El atajo del launcher (y «Abrir launcher» del icono): lo decide `shortcut::decide`.
pub fn toggle(app: &AppHandle, config: Arc<Config>, pressed: Instant) {
    shortcut::press(app, Shortcut::Launcher, Some(config), pressed);
}

/// El editor de comandos ocupa la ventana (desde `leave_launcher` hasta la siguiente
/// Invocación, que también es la que reabre el launcher al guardar o volver).
pub static EDITING: AtomicBool = AtomicBool::new(false);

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
    };
    let _ = window.emit("launcher://open", opened);
    present(&window);
    eprintln!(
        "zapdos: launcher visible_ms={:.1}{highlighted}",
        pressed.elapsed().as_secs_f64() * 1e3
    );
    // Cerrar sin elegir suelta `launch`, que no leyó nada.
    let Ok(Some(choice)) = choice.recv() else {
        return;
    };
    let (id, arguments, source) = match choice {
        Choice::Chat => {
            super::BACK_TO_LAUNCHER.store(true, Ordering::Relaxed);
            match super::run_chat(app, &window, launch, ticket) {
                Ok(r) => report(app, &window, "Chat", &r),
                Err(e) => {
                    hide(app);
                    notify(app, &e);
                }
            }
            return;
        }
        Choice::Notes => {
            hide(app);
            return super::notes::toggle(app);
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
        // La UI las resuelve sin pasar por aquí (editor, Ajustes): el launcher no ejecuta nada.
        Choice::Create | Choice::Settings | Choice::Draft { .. } => return,
        Choice::Run {
            id,
            arguments,
            source,
        } => (id, arguments, source),
    };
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
    let pick = source.as_deref().and_then(Marker::from_source);
    let launch = match launch.read(command, pick.as_ref(), &mut || yield_keyboard(&window)) {
        Ok(launch) => launch,
        Err(r) => {
            hide(app);
            return report(app, &window, &command.title, &r);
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
    report(app, &window, &command.title, &r);
}

/// Antes de la copia simulada: oculta el panel y espera (hasta `FOCUS_TIMEOUT`) a que
/// ninguna ventana de Zapdos sea la clave, para que el ⌘C llegue al destino. `false` si no.
pub(crate) fn yield_keyboard(window: &tauri::WebviewWindow) -> bool {
    hide(window.app_handle());
    let t = Instant::now();
    let windows = || window.app_handle().webview_windows().into_values();
    while windows().any(|w| w.is_focused().unwrap_or(false)) {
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
        // Las filas fijas: con la búsqueda vacía, en este orden tras los comandos.
        let notes = self.config.notes.hotkey.as_deref().map(symbols);
        let clipboard = self.config.clipboard.hotkey.as_deref().map(symbols);
        let fixed = [
            (NOTES_ROW, NOTES_TITLE, notes, RowKind::Notes),
            (
                CLIPBOARD_ROW,
                CLIPBOARD_TITLE,
                clipboard,
                RowKind::Clipboard,
            ),
            (CREATE_ROW, CREATE_TITLE, None, RowKind::Create),
            (IMPORT_ROW, IMPORT_TITLE, None, RowKind::Import),
            (EXPORT_ROW, EXPORT_TITLE, None, RowKind::Export),
            (
                SETTINGS_ROW,
                SETTINGS_TITLE,
                Some("⌘,".to_string()),
                RowKind::Settings,
            ),
        ];
        let searching = !query.trim().is_empty();
        // Con la búsqueda vacía los Borradores van aparte, primero y en su sección; al buscar se
        // rankean por título junto con las filas fijas.
        let ranked: &[drafts::Entry] = if searching { &self.drafts } else { &[] };
        let titles: Vec<&str> = (fixed.iter().map(|(_, title, ..)| *title))
            .chain(ranked.iter().map(|d| d.title.as_str()))
            .collect();
        let hits = rank(commands, &titles, query, &self.recents);
        // Sin escribir nada: «Sugerencias» (los 5 usados más recientes) y luego «Comandos».
        let suggested = if searching {
            0
        } else {
            suggestions(commands, &hits, &self.recents)
        };
        let draft_row = |d: &drafts::Entry, section| Row {
            id: format!("borrador:{}", d.key),
            title: d.title.clone(),
            hotkey: None,
            provider: String::new(),
            model: String::new(),
            arguments: vec![],
            uses: vec![],
            sources: vec![],
            section,
            draft: Some(d.key.clone()),
            kind: RowKind::Draft,
            enter: RowKind::Draft.enter_label(),
        };
        let leading = if searching { &[][..] } else { &self.drafts[..] };
        let mut rows: Vec<Row> = leading
            .iter()
            .enumerate()
            .map(|(n, d)| draft_row(d, (n == 0).then_some("Borradores")))
            .collect();
        rows.extend(hits.into_iter().enumerate().map(|(n, hit)| {
            let section = match n {
                _ if suggested == 0 => None,
                0 => Some("Sugerencias"),
                n if n == suggested => Some("Comandos"),
                _ => None,
            };
            match hit {
                Hit::Command(i) => {
                    let c = &commands[i];
                    Row {
                        id: c.id.get_ref().clone(),
                        title: c.title.clone(),
                        hotkey: c.hotkey.as_deref().map(symbols),
                        provider: c.registry_model().provider.to_string(),
                        model: c.registry_model().id.to_string(),
                        arguments: c.arguments(),
                        uses: uses(c),
                        sources: c.sources(),
                        section,
                        draft: None,
                        kind: RowKind::Command,
                        enter: RowKind::Command.enter_label(),
                    }
                }
                Hit::Fixed(i) if i < fixed.len() => {
                    let (id, title, hotkey, kind) = fixed[i].clone();
                    Row {
                        id: id.into(),
                        title: title.into(),
                        hotkey,
                        provider: String::new(),
                        model: String::new(),
                        arguments: vec![],
                        uses: vec![],
                        sources: vec![],
                        section,
                        draft: None,
                        kind,
                        enter: kind.enter_label(),
                    }
                }
                Hit::Fixed(i) => draft_row(&ranked[i - fixed.len()], section),
            }
        }));
        rows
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

/// Enter (o ⌘Enter: la vista no ofrece la acción primaria) sobre una fila: lo elegido, tipado.
#[tauri::command]
pub fn launch(state: tauri::State<Picking>, choice: Choice) {
    if let Some(p) = state.0.lock().unwrap().take() {
        let _ = p.choice.send(Some(choice));
    }
}

/// ⌘K → Eliminar, ya confirmado: borra el comando del toml (su atajo se suelta al rearmar) y
/// devuelve las filas de `query` sin él; el launcher sigue abierto. `async`: rearmar los
/// atajos necesita el hilo principal libre.
#[tauri::command]
pub async fn delete_command(app: AppHandle, id: String, query: String) -> Result<Vec<Row>, String> {
    let written = super::edit_config(&app, |src| zapdos_core::config::delete_command(src, &id));
    let config = match written {
        Ok(written) => written.or_else(|| current_config(&app)),
        Err(e) => {
            eprintln!("zapdos: comando sin eliminar: {e}");
            notify(&app, &format!("No se pudo eliminar el comando: {e}"));
            return Err(e);
        }
    };
    eprintln!("zapdos: comando eliminado id={id}");
    let state = app.state::<Picking>();
    let mut picking = state.0.lock().unwrap();
    let Some(picker) = picking.as_mut() else {
        return Ok(vec![]);
    };
    if let Some(config) = config {
        picker.config = config;
    }
    let rows = picker.rows(&query);
    log_rows(&rows);
    Ok(rows)
}

/// ⌘K → Descartar borrador: quita el Borrador `key` del disco y devuelve las filas de `query`
/// sin él; el launcher sigue abierto.
#[tauri::command]
pub fn discard_draft(app: AppHandle, key: String, query: String) -> Result<Vec<Row>, String> {
    super::editor::with_drafts(&app, |s| s.discard(&key))
        .ok_or("No se encontró la carpeta de configuración")?
        .map_err(|e| {
            eprintln!("zapdos: borrador sin descartar: {e}");
            format!("No se pudo descartar el borrador: {e}")
        })?;
    eprintln!("zapdos: borrador descartado key={key}");
    let state = app.state::<Picking>();
    let mut picking = state.0.lock().unwrap();
    let Some(picker) = picking.as_mut() else {
        return Ok(vec![]);
    };
    picker.drafts.retain(|d| d.key != key);
    let rows = picker.rows(&query);
    log_rows(&rows);
    Ok(rows)
}

/// Solo en depuración (e2e): las filas que muestra el launcher, al abrirse y al eliminar.
fn log_rows(rows: &[Row]) {
    if cfg!(debug_assertions) {
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        eprintln!("zapdos: launcher filas={}", ids.join(","));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn picker() -> Picker {
        let config = Config::parse(
            "[[command]]\nid = \"fix\"\ntitle = \"Corregir\"\nprompt = \"{selection}\"\n",
        )
        .unwrap();
        let draft = drafts::Entry {
            key: "fix".into(),
            title: "Corregir v2".into(),
            draft: Default::default(),
        };
        Picker {
            config: Arc::new(config),
            recents: Recents::default(),
            drafts: vec![draft],
            choice: mpsc::channel().0,
        }
    }

    #[test]
    fn cada_fila_lleva_su_clase_y_la_etiqueta_de_su_enter() {
        let got: Vec<_> = (picker().rows("").iter())
            .map(|r| (r.kind, r.enter))
            .collect();
        assert_eq!(
            got,
            [
                (RowKind::Draft, "Abrir borrador"),
                (RowKind::Command, "Ejecutar"),
                (RowKind::Notes, "Abrir Notes"),
                (RowKind::Clipboard, "Abrir historial"),
                (RowKind::Create, "Crear comando"),
                (RowKind::Import, "Importar"),
                (RowKind::Export, "Exportar"),
                (RowKind::Settings, "Abrir Ajustes"),
            ]
        );
    }
}
