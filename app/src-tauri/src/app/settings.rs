//! Ajustes (ticket 13): la ventana `settings`, las keys en el llavero, los tiempos de la
//! Invocación y el permiso de Accesibilidad. El WebView manda una key para guardarla, pero
//! nunca la recibe: solo `has_key`.

use super::status_icon::{self, Tray};
use super::{config_path, hide};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;
use zapdos_core::config::{Config, Provider, ProviderKind};
use zapdos_core::llm::probe;
use zapdos_core::ports::Permissions;
use zapdos_core::settings::Settings;
use zapdos_platform::macos::MacOs;

/// Llavero: service `zapdos`, account = id del proveedor.
pub const SERVICE: &str = "zapdos";
const WINDOW: &str = "settings";
/// Cada cuánto se comprueba el permiso (el icono pasa a `attention` en ≤ 5 s).
const AX_POLL: Duration = Duration::from_secs(2);
const AX_PANE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
/// Solo en depuración: archivo cuyo contenido («1»/«0») sustituye a `AXIsProcessTrusted`
/// para que el e2e pueda conceder y revocar el permiso.
const AX_FILE_ENV: &str = "ZAPDOS_AX_FILE";

/// Los ajustes vigentes; cada Invocación los lee al empezar (sin reiniciar).
#[derive(Default)]
pub struct Current(Mutex<Settings>);

pub fn get(app: &AppHandle) -> Settings {
    *app.state::<Current>().0.lock().unwrap()
}

/// `settings.json` junto a `commands.toml`, como `recents.json`.
fn path(app: &AppHandle) -> Option<std::path::PathBuf> {
    Some(config_path(app)?.with_file_name("settings.json"))
}

/// Lee `settings.json` (en `setup`).
pub fn load(app: &AppHandle) {
    let json = path(app).and_then(|p| std::fs::read_to_string(p).ok());
    let s = Settings::parse(json.as_deref().unwrap_or(""));
    app.manage(Current(Mutex::new(s)));
}

/// Lo que ve el WebView. Sin campo para la key: solo si existe.
#[derive(Serialize)]
pub struct View {
    providers: Vec<ProviderRow>,
    config_path: String,
    settings: Settings,
    trusted: bool,
}

#[derive(Serialize)]
struct ProviderRow {
    id: String,
    kind: &'static str,
    base_url: String,
    requires_key: bool,
    has_key: bool,
}

/// Si hay key en el llavero, sin leer su valor: la búsqueda solo carga atributos, así no
/// abre el diálogo del llavero para las keys guardadas con `security`.
fn has_key(id: &str) -> bool {
    if keyring::Entry::store_status().is_err() {
        return false;
    }
    let spec = HashMap::from([("service", SERVICE), ("user", id)]);
    keyring_core::Entry::search(&spec).is_ok_and(|found| !found.is_empty())
}

/// La última configuración válida, si tiene el proveedor `id`.
fn with_provider(app: &AppHandle, id: &str) -> Result<Arc<Config>, String> {
    let config = app.state::<Tray>().config.lock().unwrap().clone();
    config
        .filter(|c| c.provider(id).is_some())
        .ok_or_else(|| format!("no hay ningún proveedor `{id}` en commands.toml"))
}

/// La key del proveedor si la requiere (`None` si no hay). Leerla puede abrir el diálogo
/// del llavero.
pub fn read_key(p: &Provider) -> Result<Option<String>, String> {
    let id = p.id.get_ref();
    if !p.requires_key {
        return Ok(None);
    }
    // Solo en depuración: los e2e pasan la key en un archivo 0600 (`<dir>/<id>`) porque cada
    // compilación cambia el cdhash y el llavero volvería a pedir la contraseña.
    // Si el proveedor no tiene archivo, se sigue con el llavero.
    if let (true, Ok(dir)) = (cfg!(debug_assertions), std::env::var(TEST_KEYS_ENV))
        && let Some(key) = key_from_test_dir(std::path::Path::new(&dir), id)
    {
        return Ok(Some(key));
    }
    match keyring::Entry::new(SERVICE, id).and_then(|e| e.get_password()) {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("no se pudo leer la key de `{id}`: {e}")),
    }
}

/// Directorio con una key de prueba por proveedor (solo builds de depuración).
const TEST_KEYS_ENV: &str = "ZAPDOS_TEST_KEYS_DIR";

fn key_from_test_dir(dir: &std::path::Path, id: &str) -> Option<String> {
    let key = std::fs::read_to_string(dir.join(id)).ok()?;
    Some(key.trim().to_string()).filter(|k| !k.is_empty())
}

#[cfg(test)]
mod test_keys {
    #[test]
    fn la_key_de_prueba_se_lee_de_un_archivo_por_proveedor() {
        let dir = std::env::temp_dir().join(format!("zapdos-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("anthropic"), "sk-ant-FAKE\n").unwrap();
        std::fs::write(dir.join("vacia"), "\n").unwrap();
        assert_eq!(
            super::key_from_test_dir(&dir, "anthropic").as_deref(),
            Some("sk-ant-FAKE")
        );
        assert_eq!(super::key_from_test_dir(&dir, "vacia"), None);
        assert_eq!(super::key_from_test_dir(&dir, "openai"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

fn trusted() -> bool {
    match std::env::var(AX_FILE_ENV) {
        Ok(file) if cfg!(debug_assertions) => {
            std::fs::read_to_string(file).is_ok_and(|s| s.trim() == "1")
        }
        _ => MacOs.accessibility_trusted(false),
    }
}

#[tauri::command]
pub fn settings_state(app: AppHandle) -> View {
    let config = app.state::<Tray>().config.lock().unwrap().clone();
    let providers = config.map_or_else(Vec::new, |c| {
        c.providers
            .iter()
            .map(|p| ProviderRow {
                id: p.id.get_ref().clone(),
                kind: match p.kind {
                    ProviderKind::Anthropic => "anthropic",
                    ProviderKind::OpenaiCompat => "openai_compat",
                },
                base_url: p.base_url().to_string(),
                requires_key: p.requires_key,
                has_key: has_key(p.id.get_ref()),
            })
            .collect()
    });
    let view = View {
        providers,
        config_path: config_path(&app).map_or_else(String::new, |p| p.display().to_string()),
        settings: get(&app),
        trusted: trusted(),
    };
    if cfg!(debug_assertions) {
        let json = serde_json::to_string(&view).unwrap_or_default();
        eprintln!("zapdos: ajustes payload={json}");
    }
    view
}

/// Guarda la key en el llavero. Solo para proveedores de `commands.toml`.
#[tauri::command]
pub fn save_key(app: AppHandle, id: String, key: String) -> Result<(), String> {
    with_provider(&app, &id)?;
    let key = key.trim();
    if key.is_empty() {
        return Err("la key está vacía".into());
    }
    keyring::Entry::new(SERVICE, &id)
        .and_then(|e| e.set_password(key))
        .map_err(|e| format!("no se pudo guardar en el llavero: {e}"))?;
    eprintln!("zapdos: key guardada para {id}");
    Ok(())
}

/// «Probar»: lista los modelos con la key del llavero y los timeouts vigentes. Fuera del
/// hilo principal: la petición bloquea hasta el timeout.
#[tauri::command]
pub async fn test_key(app: AppHandle, id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || probe_key(&app, &id))
        .await
        .map_err(|e| e.to_string())?
}

fn probe_key(app: &AppHandle, id: &str) -> Result<String, String> {
    let config = with_provider(app, id)?;
    let p = config.provider(id).expect("comprobado");
    let key = read_key(p)?;
    let r = probe(p, key, get(app).timeouts()).map(|()| "Conexión correcta".to_string());
    eprintln!("zapdos: probar {id}: {}", r.as_ref().unwrap_or_else(|e| e));
    r
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    let s = settings.clamped();
    if let Some(p) = path(&app) {
        std::fs::write(p, s.to_json()).map_err(|e| format!("no se pudo guardar: {e}"))?;
    }
    *app.state::<Current>().0.lock().unwrap() = s;
    eprintln!(
        "zapdos: ajustes guardados restore_ms={} connect_s={} idle_s={}",
        s.restore_delay_ms, s.connect_s, s.idle_s
    );
    Ok(s)
}

#[tauri::command]
pub fn open_config(app: AppHandle) {
    status_icon::on_menu(&app, "open-config");
}

/// El botón del onboarding: *Privacidad y seguridad → Accesibilidad*.
#[tauri::command]
pub fn open_accessibility(app: AppHandle) {
    // Con prompt, macOS añade Zapdos a la lista (y muestra su propio aviso).
    if std::env::var_os(AX_FILE_ENV).is_none() {
        MacOs.accessibility_trusted(true);
    }
    eprintln!("zapdos: abriendo {AX_PANE}");
    if let Err(e) = app.opener().open_url(AX_PANE, None::<&str>) {
        eprintln!("zapdos: no se pudo abrir Ajustes del Sistema: {e}");
    }
}

/// Muestra Ajustes en `section` (`permisos`, `atajos`, …). Seguro desde cualquier hilo.
pub fn open(app: &AppHandle, section: Option<&str>) {
    let section = section.unwrap_or("").to_string();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let window = match handle.get_webview_window(WINDOW) {
            Some(w) => {
                let _ = w.emit("settings://open", &section);
                w
            }
            None => {
                let url = WebviewUrl::App(format!("index.html#settings:{section}").into());
                match WebviewWindowBuilder::new(&handle, WINDOW, url)
                    .title("Ajustes de Zapdos")
                    .inner_size(600.0, 640.0)
                    .build()
                {
                    // Como el launcher: recibe el teclado sin activar Zapdos (ticket 17).
                    // ponytail: la TaoWindow cambiada no libera sus ivars al cerrarse; una
                    // pequeña fuga por apertura, volver a la clase original si importa.
                    // SAFETY: hilo principal y ventana recién creada.
                    Ok(w) => match w.ns_window() {
                        Ok(ns) => {
                            unsafe { zapdos_platform::macos::into_panel(ns) };
                            w
                        }
                        Err(_) => w,
                    },
                    Err(e) => return eprintln!("zapdos: no se pudo abrir Ajustes: {e}"),
                }
            }
        };
        let _ = window.show(); // sin `handle.show()` ni `set_focus()`: piden activar la app
        eprintln!("zapdos: ajustes abiertos sección={section}");
        if cfg!(debug_assertions) {
            let key = window.is_focused().unwrap_or(false);
            eprintln!("zapdos: ajustes key={key}");
        }
    });
}

/// ⌘, en el launcher: lo cierra (el guard restaura el clipboard) y abre Ajustes.
#[tauri::command]
pub fn open_settings(app: AppHandle) {
    super::launcher::close_launcher(app.clone(), app.state());
    hide(&app);
    open(&app, None);
}

/// Sondea el permiso cada `AX_POLL`: sin él, `attention` en el icono; al arrancar sin él,
/// el onboarding (Ajustes en la sección de permisos).
pub fn watch_permission(app: &AppHandle) {
    // La primera comprobación, en `setup`: el log y el icono la tienen antes de `residente`.
    let mut last = permission_changed(app, None);
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(AX_POLL);
            last = permission_changed(&app, Some(last));
        }
    });
}

/// Comprueba el permiso y, si cambió respecto a `last`, lo avisa en el log, el icono y Ajustes.
fn permission_changed(app: &AppHandle, last: Option<bool>) -> bool {
    let now = trusted();
    if last == Some(now) {
        return now;
    }
    if now {
        eprintln!("zapdos: permiso de Accesibilidad concedido");
    } else {
        eprintln!("zapdos: falta el permiso de Accesibilidad");
    }
    let reason = (!now).then(|| "Falta el permiso de Accesibilidad".to_string());
    status_icon::update(app, |m| m.alert("permiso", reason));
    if last.is_none() && !now {
        open(app, Some("permisos"));
    }
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.emit("settings://open", "");
    }
    now
}

/// Solo en depuración (`zapdos --settings=<orden>`, reenviado por single-instance): el e2e
/// conduce Ajustes sin teclado. Órdenes: `open[:sección]`, `save_key:<id>:<key>`,
/// `test_key:<id>`, `timings:<ms>:<connect_s>:<idle_s>`, `open_accessibility`.
pub fn debug(app: &AppHandle, order: &str) {
    let mut parts = order.splitn(3, ':');
    let (cmd, a, b) = (parts.next(), parts.next(), parts.next());
    let app = app.clone();
    match (cmd, a, b) {
        (Some("open"), section, _) => open(&app, section),
        (Some("save_key"), Some(id), Some(key)) => {
            if let Err(e) = save_key(app, id.into(), key.into()) {
                eprintln!("zapdos: guardar key {id}: {e}");
            }
        }
        (Some("test_key"), Some(id), _) => {
            let id = id.to_string();
            std::thread::spawn(move || probe_key(&app, &id));
        }
        (Some("timings"), Some(ms), Some(rest)) => {
            let (c, i) = rest.split_once(':').unwrap_or((rest, "60"));
            let s = Settings {
                restore_delay_ms: ms.parse().unwrap_or(300),
                connect_s: c.parse().unwrap_or(10),
                idle_s: i.parse().unwrap_or(60),
            };
            let _ = save_settings(app, s);
        }
        (Some("open_accessibility"), _, _) => open_accessibility(app),
        _ => eprintln!("zapdos: orden de ajustes desconocida: {order}"),
    }
}
