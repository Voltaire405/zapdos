use super::{config_path, present};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};
use zapdos_core::notes::{Store, Summary};
use zapdos_core::ports::ClipboardStore;
use zapdos_platform::macos::{KEY_PANEL, MacOs, float_over_fullscreen, order_front};

pub const WINDOW: &str = "notes";
const TITLE: &str = "Zapdos Notes";
/// Una operación de archivos a la vez: el índice se lee y se reescribe entero.
static FILES: Mutex<()> = Mutex::new(());

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn with_store<T>(
    app: &AppHandle,
    f: impl FnOnce(&Store) -> std::io::Result<T>,
) -> Result<T, String> {
    static STORE: OnceLock<Store> = OnceLock::new();
    let dir = config_path(app)
        .ok_or("No se encontró la carpeta de configuración")?
        .with_file_name("notes");
    let _lock = FILES.lock().unwrap_or_else(|e| e.into_inner());
    f(STORE.get_or_init(|| Store::new(dir))).map_err(|e| {
        eprintln!("zapdos: notas: {e}");
        format!("No se pudo acceder a las notas: {e}")
    })
}

#[derive(Serialize)]
pub struct Opened {
    id: String,
    text: String,
    pinned: bool,
}

impl Opened {
    fn new(s: &Store, id: String, text: String) -> Opened {
        Opened {
            pinned: s.is_pinned(&id),
            id,
            text,
        }
    }
}

#[tauri::command]
pub async fn notes_open(app: AppHandle, id: Option<String>) -> Result<Opened, String> {
    with_store(&app, |s| {
        let id = match id
            .or_else(|| s.current())
            .or_else(|| s.list().first().map(|n| n.id.clone()))
        {
            Some(id) => id,
            None => s.create(now())?,
        };
        Ok(Opened::new(s, id.clone(), s.open(&id, now())?))
    })
}

/// Si la vigente está vacía se reutiliza: no se acumulan notas vacías.
#[tauri::command]
pub async fn notes_create(app: AppHandle) -> Result<Opened, String> {
    with_store(&app, |s| {
        let empty = match s.current() {
            Some(id) if s.open(&id, now())?.is_empty() => id,
            _ => s.create(now())?,
        };
        Ok(Opened::new(s, empty, String::new()))
    })
}

#[tauri::command]
pub async fn notes_save(app: AppHandle, id: String, text: String) -> Result<(), String> {
    with_store(&app, |s| s.save(&id, &text))
}

#[tauri::command]
pub async fn notes_list(app: AppHandle) -> Result<Vec<Summary>, String> {
    with_store(&app, |s| Ok(s.list()))
}

#[tauri::command]
pub async fn notes_trash(app: AppHandle) -> Result<Vec<Summary>, String> {
    with_store(&app, |s| s.trash(now()))
}

#[tauri::command]
pub async fn notes_pin(app: AppHandle, id: String, pinned: bool) -> Result<(), String> {
    with_store(&app, |s| s.set_pinned(&id, pinned))
}

#[tauri::command]
pub async fn notes_delete(app: AppHandle, id: String) -> Result<(), String> {
    with_store(&app, |s| s.delete(&id, now()))
}

#[tauri::command]
pub async fn notes_delete_all(app: AppHandle) -> Result<(), String> {
    with_store(&app, |s| s.delete_all(now()))
}

#[tauri::command]
pub async fn notes_restore(app: AppHandle, id: String) -> Result<Opened, String> {
    with_store(&app, |s| {
        Ok(Opened::new(s, id.clone(), s.restore(&id, now())?))
    })
}

/// Sin marca transitoria: es una copia del usuario y el historial la guarda.
#[tauri::command]
pub fn notes_copy(text: String) -> Result<(), String> {
    MacOs
        .copy_text(&text)
        .then_some(())
        .ok_or_else(|| "No se pudo copiar".into())
}

/// En la pestaña de atajos: ahí está el de Notes.
#[tauri::command]
pub fn notes_settings(app: AppHandle) {
    super::settings::open(&app, Some("atajos"));
}

/// Seguro desde cualquier hilo.
pub fn toggle(app: &AppHandle) {
    show(app, true);
}

/// Desde el launcher, que puede estar sobre Notes: elegirla nunca la oculta.
pub fn open(app: &AppHandle) {
    show(app, false);
}

fn show(app: &AppHandle, hide_if_key: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let window = match handle.get_webview_window(WINDOW) {
            Some(w) if hide_if_key && is_key(&w) => {
                let _ = w.hide();
                return eprintln!("zapdos: notas ocultas");
            }
            Some(w) => w,
            None => match create(&handle) {
                Ok(w) => w,
                Err(e) => return eprintln!("zapdos: no se pudo abrir Notes: {e}"),
            },
        };
        PARKED.store(false, Ordering::Relaxed);
        let _ = window.emit("notes://open", ());
        present(&window);
        eprintln!("zapdos: notas abiertas");
    });
}

/// Sin barra de título: se arrastra por su cabecera.
fn create(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window = super::floating_panel(app, WINDOW, "index.html#notes", |b| {
        b.title(TITLE)
            .inner_size(560.0, 400.0)
            .min_inner_size(320.0, 180.0)
            .center()
            .resizable(true)
    })?;
    // SAFETY: hilo principal (`toggle`) y ventana recién creada.
    unsafe { float_over_fullscreen(window.ns_window()?) };
    let app = app.clone();
    window.on_window_event(move |e| match e {
        WindowEvent::Focused(true) => set_destination(true),
        // La main encima no le quita el destino: volver de un resultado al launcher captura
        // el destino con la main aún a la vista.
        WindowEvent::Focused(false) if !main_visible(&app) => set_destination(false),
        _ => {}
    });
    eprintln!("zapdos: notas creadas");
    Ok(window)
}

fn main_visible(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false))
}

fn set_destination(notes: bool) {
    *KEY_PANEL.lock().unwrap_or_else(|e| e.into_inner()) = notes.then_some(TITLE);
}

/// La main se ocultó: Notes solo sigue de destino si el teclado volvió a ella.
/// En el hilo principal (evento de ventana).
pub fn main_hidden(app: &AppHandle) {
    if !app.get_webview_window(WINDOW).is_some_and(|w| is_key(&w)) {
        set_destination(false);
    }
    unpark(app);
}

fn is_key(window: &WebviewWindow) -> bool {
    window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false)
}

/// Notes solo sigue a la vista bajo la main si es el destino (`park`): recupera el teclado para
/// recibir el ⌘C o el ⌘V simulado. `false` si no está a la vista.
pub fn take_keyboard(app: &AppHandle) -> bool {
    let visible = app
        .get_webview_window(WINDOW)
        .filter(|w| w.is_visible().unwrap_or(false));
    visible.is_some_and(|w| w.show().is_ok())
}

/// Notes se apartó para que la ventana main la tape (`park`) y debe volver cuando esta se oculte.
static PARKED: AtomicBool = AtomicBool::new(false);

/// La ventana main va a mostrarse: Notes se oculta, salvo que tenga el teclado, que entonces es
/// el destino. Si quedara visible sin serlo, al ocultarse la main AppKit le daría la ventana
/// clave y el ⌘V simulado se pegaría en la nota.
pub fn park(app: &AppHandle) {
    if app.get_webview_window(WINDOW).is_some_and(|w| is_key(&w)) {
        return eprintln!("zapdos: notas como destino");
    }
    if super::hide_if_visible(app, WINDOW) {
        PARKED.store(true, Ordering::Relaxed);
        eprintln!("zapdos: notas apartadas");
    }
}

/// La main dejó de ser clave (se ocultó): Notes vuelve al frente sin quitarle el teclado a nadie.
fn unpark(app: &AppHandle) {
    if !PARKED.swap(false, Ordering::Relaxed) {
        return;
    }
    if let Some(w) = app.get_webview_window(WINDOW)
        && let Ok(ns) = w.ns_window()
    {
        // SAFETY: hilo principal y ventana viva.
        unsafe { order_front(ns) };
        eprintln!("zapdos: notas de vuelta");
    }
}
