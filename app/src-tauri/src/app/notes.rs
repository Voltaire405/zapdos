use super::{config_path, present};
use serde::Serialize;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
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

/// Zapdos Notes, HU-01 (1, 6). Solo el panel nativo decide dónde escribir.
#[tauri::command]
pub async fn notes_export_pdf(app: AppHandle, title: String, html: String) -> Result<bool, String> {
    use zapdos_platform::{dialogs, pdf};
    static EXPORT: Mutex<()> = Mutex::new(());
    let _guard = EXPORT
        .try_lock()
        .map_err(|_| "Ya hay una exportación en curso")?;
    let name = pdf_name(&title);
    let path = super::on_main(&app, move || dialogs::save_pdf(&name))
        .ok_or("No se pudo abrir el diálogo de guardado")?;
    write_pdf(path, |temp| {
        super::on_main(&app, move || pdf::print_note(&html, &temp))
            .ok_or("No se pudo iniciar la impresión")?
    })
}

fn pdf_name(title: &str) -> String {
    let mut name = title.replace(['/', ':', '\0'], "-");
    name.truncate(name.floor_char_boundary(240));
    let stem = name.trim_start_matches('.').trim_end_matches(".pdf");
    format!(
        "{}.pdf",
        if stem.is_empty() {
            zapdos_core::notes::UNTITLED
        } else {
            stem
        }
    )
}

fn write_pdf(
    path: Option<PathBuf>,
    print: impl FnOnce(PathBuf) -> Result<(), &'static str>,
) -> Result<bool, String> {
    let Some(path) = path else { return Ok(false) };
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        return Err("Se esperaba un archivo PDF".into());
    }
    // El archivo se imprime en una carpeta privada del mismo volumen. Solo se sustituye
    // el anterior al terminar, conservando sus permisos de lectura y escritura.
    let dir = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(path.parent().ok_or("Ubicación inválida")?)
        .map_err(|_| "No se pudo crear la carpeta temporal en el destino")?;
    let temp = dir.path().join("nota.pdf");
    print(temp.clone())?;
    replace_pdf(&temp, &path).map_err(|e| format!("No se pudo guardar el PDF: {e}"))?;
    Ok(true)
}

fn replace_pdf(temp: &Path, path: &Path) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind, Read};
    let mut header = [0; 5];
    std::fs::File::open(temp)?.read_exact(&mut header)?;
    if &header != b"%PDF-" {
        return Err(Error::new(ErrorKind::InvalidData, "PDF inválido"));
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => {
            let mode = meta.permissions().mode() & 0o666;
            std::fs::set_permissions(temp, std::fs::Permissions::from_mode(mode))?;
        }
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::rename(temp, path)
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

#[cfg(test)]
mod pdf_tests {
    use super::*;

    #[test]
    fn suggested_name() {
        assert_eq!(pdf_name("Plan: 1/2.pdf"), "Plan- 1-2.pdf");
        assert_eq!(pdf_name("..."), "Sin título.pdf");
        assert!(pdf_name(&"🌎".repeat(120)).len() <= 255);
    }

    #[test]
    fn save_or_cancel() {
        // Zapdos Notes, HU-01 (6, 7).
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Nota.pdf");
        let print = |p| std::fs::write(p, b"%PDF-1.3").map_err(|_| "Error de prueba");
        std::fs::write(&path, b"anterior").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        assert!(!write_pdf(None, |_| panic!("No debe imprimir")).unwrap());
        assert!(write_pdf(Some(path.clone()), |_| Err("Fallo de impresión")).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"anterior");
        assert!(write_pdf(Some(path.clone()), print).unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), b"%PDF-1.3");
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o640);
        assert!(write_pdf(Some(dir.path().join("Nota.md")), print).is_err());
        assert!(write_pdf(Some(dir.path().join("falta/Nota.pdf")), print).is_err());
    }
}
