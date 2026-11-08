//! Historial del portapapeles: un hilo vigila el clipboard y guarda cada copia del usuario con
//! `zapdos_core::clipboard`, en la carpeta `clipboard/` junto a `commands.toml`. La vista vive
//! en el launcher: pega en el destino que este capturó al abrirse.

use super::{config_path, current_config, hide, notify};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use zapdos_core::clipboard::{self, Entry, Store};
use zapdos_core::invocation::Outcome;
use zapdos_core::paste::{self, Payload};
use zapdos_core::ports::{ClipboardStore, Destination, FocusTracker};
use zapdos_platform::macos::{MacOs, file_path, own_change, png, ports};

/// Cada cuánto se mira el `changeCount` del clipboard.
// ponytail: sondeo como Maccy o Raycast (macOS no avisa de los cambios del clipboard); una copia
// sustituida antes de `POLL` no llega al historial.
const POLL: Duration = Duration::from_millis(500);
/// La vista recarga la lista al llegar una copia nueva.
const CHANGED: &str = "clipboard://changed";
/// Una operación de archivos a la vez: el vigilante y la vista reescriben el mismo índice.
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
        .with_file_name("clipboard");
    let _lock = FILES.lock().unwrap_or_else(|e| e.into_inner());
    f(&Store::new(dir)).map_err(|e| {
        eprintln!("zapdos: portapapeles: {e}");
        format!("No se pudo acceder al historial: {e}")
    })
}

/// Arranca el vigilante: poda lo caducado y guarda cada copia nueva que no sea de Zapdos.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = with_store(&app, |s| s.tidy(now()));
        // Lo que ya estaba en el clipboard al arrancar no es una copia nueva.
        let mut seen = MacOs.change_token();
        loop {
            std::thread::sleep(POLL);
            let count = MacOs.change_token();
            if count != seen {
                seen = count;
                if !own_change(count) {
                    record(&app);
                }
            }
        }
    });
}

/// Nunca registra el contenido: solo el id y el tipo.
fn record(app: &AppHandle) {
    let snapshot = MacOs.snapshot();
    if clipboard::skip(&snapshot) {
        return;
    }
    let Some(content) = clipboard::content(&snapshot, &png, &file_path) else {
        return;
    };
    let source = MacOs.capture().and_then(|d| d.name);
    match with_store(app, |s| s.add(&snapshot, &content, source, now())) {
        Ok(Some(e)) => {
            eprintln!("zapdos: portapapeles entrada={} tipo={:?}", e.id, e.kind);
            let _ = app.emit(CHANGED, ());
        }
        Ok(None) => eprintln!("zapdos: portapapeles: copia demasiado grande, no se guarda"),
        Err(_) => {}
    }
}

/// El atajo de `[clipboard]`: abre el launcher directamente en el historial, o lo oculta.
pub fn toggle(app: &AppHandle) {
    let window = app.get_webview_window("main").expect("ventana main");
    if window.is_visible().unwrap_or(false) {
        super::launcher::close_launcher(app.clone(), app.state());
        return hide(app);
    }
    let editing = super::launcher::EDITING.load(Ordering::Relaxed);
    if editing && super::launcher::UNSAVED.load(Ordering::Relaxed) {
        return notify(
            app,
            "Guarda o descarta los cambios del editor antes de abrir el historial",
        );
    }
    if let Some(config) = current_config(app) {
        let row = super::launcher::CLIPBOARD_ROW.to_string();
        super::launcher::start(app, config, Instant::now(), Some(row));
    }
}

/// Enter (pegar), ⇧Enter (pegar como texto plano) o ⌘Enter (copiar) sobre una entrada.
/// `yield_keyboard` oculta la ventana y dice si soltó el teclado. Como en Raycast, lo pegado se
/// queda en el clipboard y la entrada sube a la primera.
pub fn deliver(
    app: &AppHandle,
    destination: &Destination,
    args: &HashMap<String, String>,
    yield_keyboard: &mut dyn FnMut() -> bool,
) {
    let Some(id) = args.get("entry") else {
        yield_keyboard();
        return;
    };
    let action = args.get("action").map_or("paste", String::as_str);
    let plain = action == "plain";
    let read = with_store(app, |s| {
        let snapshot = s.snapshot(id)?;
        // El texto plano lo guarda el vigilante como una copia más (y la sube él).
        if !plain {
            s.touch(id, now())?;
        }
        Ok(snapshot)
    });
    let Ok(snapshot) = read else {
        yield_keyboard();
        return notify(app, "La entrada ya no está en el historial");
    };
    let text = plain.then(|| clipboard::plain_text(&snapshot));
    let outcome = match &text {
        Some(None) => {
            yield_keyboard();
            Outcome::ClipboardWriteFailed
        }
        _ if action == "copy" => {
            yield_keyboard();
            match ClipboardStore::restore(&MacOs, &snapshot) {
                true => Outcome::Copied,
                false => Outcome::ClipboardWriteFailed,
            }
        }
        Some(Some(t)) => {
            paste::to_destination(&ports(), destination, Payload::Text(t), yield_keyboard).outcome
        }
        None => {
            paste::to_destination(
                &ports(),
                destination,
                Payload::Snapshot(&snapshot),
                yield_keyboard,
            )
            .outcome
        }
    };
    eprintln!("zapdos: portapapeles {action} entrada={id} resultado={outcome:?}");
    match outcome {
        Outcome::Protected => notify(app, super::PROTECTED),
        Outcome::CopiedFocusLost | Outcome::CopiedModifiersHeld => {
            notify(app, "Copiado al portapapeles")
        }
        Outcome::ClipboardWriteFailed => notify(app, "No se pudo escribir en el portapapeles"),
        Outcome::PasteFailed => notify(app, "No se pudo pegar"),
        _ => {}
    }
}

#[tauri::command]
pub async fn clipboard_list(app: AppHandle) -> Result<Vec<Entry>, String> {
    with_store(&app, |s| Ok(s.list()))
}

/// El PNG de una imagen, en bytes (la vista lo muestra con un `blob:`).
#[tauri::command]
pub async fn clipboard_image(app: AppHandle, id: String) -> Result<tauri::ipc::Response, String> {
    let bytes = with_store(&app, |s| std::fs::read(s.image(&id)?))?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn clipboard_pin(app: AppHandle, id: String, pinned: bool) -> Result<(), String> {
    with_store(&app, |s| s.pin(&id, pinned))
}

#[tauri::command]
pub async fn clipboard_delete(app: AppHandle, id: String) -> Result<(), String> {
    with_store(&app, |s| s.delete(&id))
}

/// Borra todo salvo las fijadas.
#[tauri::command]
pub async fn clipboard_delete_all(app: AppHandle) -> Result<(), String> {
    with_store(&app, |s| s.delete_all())
}

/// Quick Look (⌘Y) o Mostrar en Finder (⇧⌘O) de una imagen o un archivo. La ventana se cierra:
/// Quick Look quedaría debajo del panel, que está siempre al frente.
#[tauri::command]
pub async fn clipboard_open(app: AppHandle, id: String, quick_look: bool) -> Result<(), String> {
    let path = with_store(&app, |s| {
        let e = s.get(&id)?;
        Ok(match e.kind {
            clipboard::Kind::Image => Some(s.image(&id)?),
            clipboard::Kind::File => e
                .text
                .as_deref()
                .and_then(|t| t.lines().next())
                .map(Into::into),
            _ => None,
        })
    })?
    .ok_or("Esta entrada no es una imagen ni un archivo")?;
    super::launcher::close_launcher(app.clone(), app.state());
    let (program, flag) = if quick_look {
        ("qlmanage", "-p")
    } else {
        ("open", "-R")
    };
    let mut child = std::process::Command::new(program)
        .arg(flag)
        .arg(&path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo abrir: {e}"))?;
    std::thread::spawn(move || child.wait()); // sin procesos zombi
    Ok(())
}
