//! Grabador de atajos (ticket 14): comandos para la sección «Atajos» de Ajustes y la
//! comprobación de conflictos tras cada carga de `commands.toml`. Las reglas viven en
//! `crate::hotkey`; la escritura que conserva el formato, en `zapdos_core::config`.

use super::{applied, current_config, rearm_shortcuts, status_icon};
use crate::hotkey::symbols;
use crate::hotkey::{Verdict, check, system_hotkeys};
use serde::Serialize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
use tauri_plugin_opener::OpenerExt;
use zapdos_core::config::{Config, ConfigHandle, HotkeyOwner, set_hotkey};

/// El grabador tiene el foco: los atajos globales están desregistrados para que la
/// combinación llegue al WebView (y la recarga no los vuelve a registrar).
static RECORDING: AtomicBool = AtomicBool::new(false);
/// La primera comprobación ya se hizo (el arranque abre Ajustes si falla el launcher).
static STARTED: AtomicBool = AtomicBool::new(false);
/// Solo en depuración: JSON de `com.apple.symbolichotkeys` en vez del real (e2e).
const SYMBOLIC_ENV: &str = "ZAPDOS_SYMBOLIC_HOTKEYS";
const LAUNCHER: &str = "launcher";
const NOTES: &str = "notes";
const CLIPBOARD: &str = "clipboard";

/// El dueño del atajo que nombra `target` (como lo manda el grabador de Ajustes).
fn owner(target: &str) -> HotkeyOwner<'_> {
    match target {
        LAUNCHER => HotkeyOwner::Launcher,
        NOTES => HotkeyOwner::Notes,
        CLIPBOARD => HotkeyOwner::Clipboard,
        id => HotkeyOwner::Command(id),
    }
}

pub fn recording() -> bool {
    RECORDING.load(Ordering::Relaxed)
}

#[derive(Serialize)]
pub struct Entry {
    target: String,
    title: String,
    /// Tal como está en `commands.toml` (`Ctrl+Alt+U`).
    hotkey: Option<String>,
    /// El atajo con los símbolos de macOS (`⌃⌥U`), para mostrarlo.
    label: Option<String>,
}

impl Entry {
    fn new(target: String, title: String, hotkey: Option<String>) -> Entry {
        let label = hotkey.as_deref().map(symbols);
        Entry {
            target,
            title,
            hotkey,
            label,
        }
    }
}

/// Resultado de guardar: `ok`, `unchanged`, `spotlight` (mostrar la guía) o `rejected`.
#[derive(Serialize)]
pub struct Applied {
    status: &'static str,
    message: String,
}

/// El launcher, Zapdos Notes, el historial del portapapeles y cada comando, con su atajo actual.
fn entries(config: &Config) -> Vec<Entry> {
    let launcher = Entry::new(
        LAUNCHER.into(),
        "Launcher".into(),
        Some(config.launcher.effective_hotkey().to_string()),
    );
    let notes = Entry::new(
        NOTES.into(),
        "Zapdos Notes".into(),
        config.notes.hotkey.clone(),
    );
    let commands = config
        .commands
        .iter()
        .map(|c| Entry::new(c.id.get_ref().clone(), c.title.clone(), c.hotkey.clone()));
    let clipboard = Entry::new(
        CLIPBOARD.into(),
        "Historial del portapapeles".into(),
        config.clipboard.hotkey.clone(),
    );
    [launcher, notes, clipboard]
        .into_iter()
        .chain(commands)
        .collect()
}

/// Los atajos del sistema (Spotlight, fuente de entrada), leídos la primera vez y tras
/// `refresh_system`: lanzar `defaults` en cada recarga de la config sobra.
fn system() -> Vec<(Shortcut, &'static str)> {
    SYSTEM
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(read_system)
        .clone()
}

/// Olvida los atajos del sistema leídos: al abrir Ajustes o antes de aplicar un atajo, el
/// usuario puede haber cambiado los de macOS.
pub fn refresh_system() {
    *SYSTEM.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

static SYSTEM: Mutex<Option<Vec<(Shortcut, &'static str)>>> = Mutex::new(None);

fn read_system() -> Vec<(Shortcut, &'static str)> {
    let json = match zapdos_core::debug_env(SYMBOLIC_ENV) {
        Some(path) => std::fs::read_to_string(path).unwrap_or_default(),
        // `defaults` pasa por cfprefsd: el archivo en disco puede ir por detrás.
        None => std::process::Command::new("sh")
            .args([
                "-c",
                "defaults export com.apple.symbolichotkeys - | plutil -convert json -o - -",
            ])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default(),
    };
    system_hotkeys(&json)
}

fn conflict(app: &AppHandle, hotkey: &str) -> String {
    let reason = format!("Atajo {} en uso por otra app", symbols(hotkey));
    status_icon::update(app, |m| m.alert("atajo", Some(reason.clone())));
    reason
}

/// Valida, escribe `commands.toml` y recarga al instante. Si no vale o macOS no lo deja
/// registrar, el archivo no se toca y sigue el atajo anterior.
pub fn apply(app: &AppHandle, target: &str, hotkey: &str) -> Applied {
    let result = |status, message: String| {
        eprintln!("zapdos: atajo {target} = {hotkey}: {status} {message}");
        Applied { status, message }
    };
    let Some(config) = current_config(app) else {
        return result("rejected", "No hay una configuración válida".into());
    };
    let owner = owner(target);
    if let HotkeyOwner::Command(id) = owner
        && config.command(id).is_none()
    {
        return result("rejected", format!("El comando `{id}` no existe"));
    }
    if config.hotkey_of(owner).is_some_and(|c| same(c, hotkey)) {
        return result("unchanged", format!("{} sin cambios", symbols(hotkey)));
    }
    if let Err((status, message)) = validate(app, &config, target, hotkey) {
        return result(status, message);
    }
    // `edit` escribe y recarga bajo el lock del sondeo: el watcher no ve el archivo a medias
    // ni vuelve a registrar. Los atajos se rearman ya sin el lock.
    let written = app
        .state::<ConfigHandle>()
        .edit(|src| set_hotkey(src, owner, hotkey));
    let config = match written {
        Ok(config) => config,
        Err(e) => return result("rejected", format!("No se pudo guardar commands.toml: {e}")),
    };
    status_icon::update(app, |m| m.alert("atajo", None));
    if let Some(config) = config {
        applied(app, &config);
    }
    result("ok", format!("{} guardado", symbols(hotkey)))
}

fn same(a: &str, b: &str) -> bool {
    matches!((a.parse::<Shortcut>(), b.parse::<Shortcut>()), (Ok(a), Ok(b)) if a.id() == b.id())
}

/// Si `hotkey` vale para `target` (`launcher`, el id de un comando o `""` si es nuevo): no
/// choca con otro atajo de Zapdos ni con el sistema y macOS lo deja registrar.
fn validate(
    app: &AppHandle,
    config: &Config,
    target: &str,
    hotkey: &str,
) -> Result<(), (&'static str, String)> {
    let others: Vec<(String, String)> = entries(config)
        .into_iter()
        .filter(|e| e.target != target)
        .filter_map(|e| Some((e.title, e.hotkey?)))
        .collect();
    refresh_system();
    let shortcut = match check(hotkey, &others, &system()) {
        Verdict::Valid(s) => s,
        Verdict::Spotlight => return Err(("spotlight", "Spotlight usa ⌘Space".into())),
        Verdict::Rejected {
            reason,
            conflict: c,
        } => {
            if c {
                conflict(app, hotkey);
            }
            return Err(("rejected", reason));
        }
    };
    // ponytail: macOS acepta un atajo que ya tiene otra app (RegisterEventHotKey no falla),
    // así que esto solo atrapa los fallos que sí informa; los conocidos van por `system()`.
    let shortcuts = app.global_shortcut();
    if shortcuts.register(shortcut).is_err() {
        conflict(app, hotkey);
        return Err((
            "rejected",
            format!("{} en uso por otra aplicación", symbols(hotkey)),
        ));
    }
    let _ = shortcuts.unregister(shortcut);
    Ok(())
}

/// El editor de comandos: el atajo de un comando (`target` vacío si es nuevo) antes de
/// guardarlo. El mismo que ya tiene vale sin comprobarlo.
pub fn validate_command(
    app: &AppHandle,
    config: &Config,
    target: &str,
    hotkey: &str,
) -> Result<(), String> {
    let current = config.command(target).and_then(|c| c.hotkey.as_deref());
    if current.is_some_and(|c| same(c, hotkey)) {
        return Ok(());
    }
    validate(app, config, target, hotkey).map_err(|(_, message)| message)
}

/// El grabador del editor: comprueba el atajo sin guardarlo. Con `ok`, `message` es el
/// atajo con los símbolos de macOS, para mostrarlo.
#[tauri::command]
pub async fn check_hotkey(app: AppHandle, target: String, hotkey: String) -> Applied {
    let Some(config) = current_config(&app) else {
        return Applied {
            status: "rejected",
            message: "No hay una configuración válida".into(),
        };
    };
    match validate_command(&app, &config, &target, &hotkey) {
        Ok(()) => Applied {
            status: "ok",
            message: symbols(&hotkey),
        },
        Err(message) => Applied {
            status: "rejected",
            message,
        },
    }
}

/// Tras registrar los atajos de `config`: avisa en el icono del primero que choca con el
/// sistema o que no quedó registrado. En el arranque, si es el del launcher, abre Ajustes con
/// su grabador enfocado.
pub fn audit(app: &AppHandle, config: &Config) {
    let first = !STARTED.swap(true, Ordering::Relaxed);
    let system = system();
    let registered = !status_icon::paused(app) && !recording();
    let failing = entries(config).into_iter().find(|e| {
        let Some(Ok(s)) = e.hotkey.as_deref().map(str::parse::<Shortcut>) else {
            return false;
        };
        system.iter().any(|(sys, _)| sys.id() == s.id())
            || (registered && !app.global_shortcut().is_registered(s))
    });
    let Some(entry) = failing else {
        return status_icon::update(app, |m| m.alert("atajo", None));
    };
    let hotkey = entry.hotkey.unwrap_or_default();
    eprintln!("zapdos: {} ({})", conflict(app, &hotkey), entry.target);
    if first && entry.target == LAUNCHER {
        // La sección enfoca el grabador del launcher (el primero).
        super::settings::open(app, Some("atajos"));
    }
}

#[tauri::command]
pub async fn hotkeys(app: AppHandle) -> Vec<Entry> {
    current_config(&app).map_or_else(Vec::new, |c| entries(&c))
}

#[tauri::command]
pub async fn save_hotkey(app: AppHandle, target: String, hotkey: String) -> Applied {
    apply(&app, &target, &hotkey)
}

/// El grabador toma o suelta el foco. Al soltarlo vuelven los atajos de la config vigente.
/// `async`: fuera del hilo principal, que el plugin de atajos necesita libre.
#[tauri::command]
pub async fn record(app: AppHandle, on: bool) {
    set_recording(&app, on);
}

/// Ajustes se ocultó o perdió el foco mientras grababa (el blur del DOM no siempre llega):
/// vuelven los atajos. Desde otro hilo: el evento llega en el principal.
pub fn release(app: &AppHandle) {
    if recording() {
        let app = app.clone();
        std::thread::spawn(move || set_recording(&app, false));
    }
}

fn set_recording(app: &AppHandle, on: bool) {
    eprintln!("zapdos: grabador {}", if on { "on" } else { "off" });
    RECORDING.store(on, Ordering::Relaxed);
    rearm_shortcuts(app);
}

/// System Settings → Keyboard (ahí está «Keyboard Shortcuts… → Spotlight»).
#[tauri::command]
pub fn open_keyboard_settings(app: AppHandle) {
    let url = "x-apple.systempreferences:com.apple.Keyboard-Settings.extension";
    if let Err(e) = app.opener().open_url(url, None::<&str>) {
        eprintln!("zapdos: no se pudo abrir los ajustes de Teclado: {e}");
    }
}
