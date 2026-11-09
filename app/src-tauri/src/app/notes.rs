use super::{config_path, present};
use serde::Serialize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use zapdos_core::notes::{Store, Summary};
use zapdos_core::ports::ClipboardStore;
use zapdos_platform::macos::{MacOs, float_over_fullscreen, order_front};

const WINDOW: &str = "notes";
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
    let dir = config_path(app)
        .ok_or("No se encontró la carpeta de configuración")?
        .with_file_name("notes");
    let _lock = FILES.lock().unwrap_or_else(|e| e.into_inner());
    f(&Store::new(dir)).map_err(|e| {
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
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let window = match handle.get_webview_window(WINDOW) {
            Some(w) if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) => {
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
        b.title("Zapdos Notes")
            .inner_size(560.0, 400.0)
            .min_inner_size(320.0, 180.0)
            .center()
            .resizable(true)
    })?;
    // SAFETY: hilo principal (`toggle`) y ventana recién creada.
    unsafe { float_over_fullscreen(window.ns_window()?) };
    eprintln!("zapdos: notas creadas");
    Ok(window)
}

/// Notes se apartó para que la ventana main la tape (`park`) y debe volver cuando esta se oculte.
static PARKED: AtomicBool = AtomicBool::new(false);

/// La ventana main va a mostrarse: Notes se oculta. Si quedara visible, al ocultarse la main
/// AppKit le daría la ventana clave y el ⌘V simulado se pegaría en la nota.
pub fn park(app: &AppHandle) {
    if super::hide_if_visible(app, WINDOW) {
        PARKED.store(true, Ordering::Relaxed);
        eprintln!("zapdos: notas apartadas");
    }
}

/// La main dejó de ser clave (se ocultó): Notes vuelve al frente sin quitarle el teclado a nadie.
/// En el hilo principal (evento de ventana).
pub fn unpark(app: &AppHandle) {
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
