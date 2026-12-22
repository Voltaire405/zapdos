//! El WebView manda una key para guardarla, pero nunca la recibe: solo `has_key`.

use super::status_icon;
use super::{config_path, current_config, edit_config, hide};
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;
use zapdos_core::config::{set_default_effort, set_default_model, set_status_icon_visible};
use zapdos_core::debug_env;
use zapdos_core::llm::{KeyCheck, anthropic, check_key};
use zapdos_core::models::{self, DEFAULT_EFFORT};
use zapdos_core::ports::Permissions;
use zapdos_core::settings::Settings;
use zapdos_platform::keychain::{account, has_key};
use zapdos_platform::macos::MacOs;

const WINDOW: &str = "settings";
/// El icono debe pasar a `attention` en ≤ 5 s.
const AX_POLL: Duration = Duration::from_secs(2);
const AX_PANE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
const KEY_PAGE: &str = "https://platform.claude.com/keys/api-keys";
/// Solo en depuración: archivo cuyo contenido («1»/«0») sustituye a `AXIsProcessTrusted`
/// para que el e2e pueda conceder y revocar el permiso.
const AX_FILE_ENV: &str = "ZAPDOS_AX_FILE";

/// Cada Invocación los lee al empezar: los cambios valen sin reiniciar.
#[derive(Default)]
pub struct Current(Mutex<Settings>);

pub fn get(app: &AppHandle) -> Settings {
    *app.state::<Current>().0.lock().unwrap()
}

fn path(app: &AppHandle) -> Option<std::path::PathBuf> {
    Some(config_path(app)?.with_file_name("settings.json"))
}

pub fn load(app: &AppHandle) {
    let json = path(app).and_then(|p| std::fs::read_to_string(p).ok());
    let s = Settings::parse(json.as_deref().unwrap_or(""));
    app.manage(Current(Mutex::new(s)));
}

/// Sin campo para la key: solo si existe.
#[derive(Serialize)]
pub struct View {
    /// Account del llavero (`anthropic`, o la del gancho de depuración).
    account: String,
    has_key: bool,
    models: Vec<ModelRow>,
    default_model: &'static str,
    /// Los que admite el Modelo predeterminado y el que usa; vacío y `None` si ninguno.
    efforts: &'static [&'static str],
    default_effort: Option<&'static str>,
    config_path: String,
    settings: Settings,
    trusted: bool,
    /// `[tray] visible` de la configuración vigente.
    visible: bool,
    autostart: bool,
    /// Versión de la app (la del workspace), para «Acerca de».
    version: &'static str,
}

#[derive(Serialize)]
struct ModelRow {
    id: &'static str,
    name: &'static str,
}

pub const PROVIDER: &str = "anthropic";

fn trusted() -> bool {
    match debug_env(AX_FILE_ENV) {
        Some(file) => std::fs::read_to_string(file).is_ok_and(|s| s.trim() == "1"),
        None => MacOs.accessibility_trusted(false),
    }
}

#[tauri::command]
pub fn settings_state(app: AppHandle) -> View {
    let config = current_config(&app);
    let visible = config.as_ref().is_none_or(|c| c.status_icon.visible);
    let default_model = config.as_ref().map_or_else(
        || models::current().default_model(),
        |c| c.registry_default(),
    );
    let default_effort = (config.as_ref()).map_or(DEFAULT_EFFORT, |c| c.default_effort());
    let view = View {
        account: account(PROVIDER),
        has_key: has_key(PROVIDER),
        models: (models::current().choices(Some(default_model)).into_iter())
            .map(|m| ModelRow {
                id: m.id,
                name: m.name,
            })
            .collect(),
        default_model: default_model.id,
        efforts: default_model.efforts,
        default_effort: default_model.effort(default_effort),
        config_path: config_path(&app).map_or_else(String::new, |p| p.display().to_string()),
        settings: get(&app),
        trusted: trusted(),
        visible,
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        version: env!("CARGO_PKG_VERSION"),
    };
    if cfg!(debug_assertions) {
        // Resumen para el e2e (key, modelo y permiso), en el orden de los campos: `json!`
        // los ordenaría.
        #[derive(Serialize)]
        struct Summary<'a> {
            account: &'a str,
            has_key: bool,
            default_model: &'a str,
            trusted: bool,
            visible: bool,
            autostart: bool,
        }
        let summary = Summary {
            account: &view.account,
            has_key: view.has_key,
            default_model: view.default_model,
            trusted: view.trusted,
            visible: view.visible,
            autostart: view.autostart,
        };
        let json = serde_json::to_string(&summary).unwrap_or_default();
        eprintln!("zapdos: ajustes payload={json}");
    }
    view
}

/// Solo una key inválida (401 en `GET /v1/models`) no se guarda; sin red se guarda igual.
/// Devuelve el mensaje para el usuario, nunca la key. Fuera del hilo principal: la petición
/// bloquea hasta el timeout.
#[tauri::command]
pub async fn save_key(app: AppHandle, key: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || check_and_save(&app, &key))
        .await
        .map_err(|e| e.to_string())?
}

fn check_and_save(app: &AppHandle, key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("la key está vacía".into());
    }
    let check = check_key(&anthropic::base_url(), key, get(app).timeouts());
    let r = match check {
        KeyCheck::Invalid => Err(check.message()),
        _ => zapdos_platform::keychain::save_key(PROVIDER, key).map(|()| check.message()),
    };
    eprintln!(
        "zapdos: guardar key {}: {}",
        account(PROVIDER),
        r.as_ref().unwrap_or_else(|e| e)
    );
    if r.is_ok() {
        super::models::request(app);
    }
    r
}

#[tauri::command]
pub fn delete_key() -> Result<(), String> {
    zapdos_platform::keychain::delete_key(PROVIDER)?;
    eprintln!("zapdos: key borrada de {}", account(PROVIDER));
    Ok(())
}

/// `async`: rearmar los atajos necesita el hilo principal libre.
#[tauri::command]
pub async fn save_default_model(app: AppHandle, model: String) -> Result<(), String> {
    edit_config(&app, |src| set_default_model(src, &model))
        .map_err(|e| format!("No se pudo guardar commands.toml: {e}"))?;
    eprintln!("zapdos: modelo predeterminado {model}");
    Ok(())
}

/// `async`: rearmar los atajos necesita el hilo principal libre.
#[tauri::command]
pub async fn save_default_effort(app: AppHandle, effort: String) -> Result<(), String> {
    edit_config(&app, |src| set_default_effort(src, &effort))
        .map_err(|e| format!("No se pudo guardar commands.toml: {e}"))?;
    eprintln!("zapdos: esfuerzo predeterminado {effort}");
    Ok(())
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    let s = settings.clamped();
    if let Some(p) = path(&app) {
        std::fs::write(p, s.to_json()).map_err(|e| format!("no se pudo guardar: {e}"))?;
    }
    *app.state::<Current>().0.lock().unwrap() = s;
    eprintln!(
        "zapdos: ajustes guardados restore_ms={} connect_s={} idle_s={} chat_min={}",
        s.restore_delay_ms, s.connect_s, s.idle_s, s.chat_ttl_min
    );
    Ok(s)
}

/// En `attention` el icono se sigue viendo. `async`: rearmar los atajos necesita el hilo
/// principal libre.
#[tauri::command]
pub async fn set_menu_bar_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    edit_config(&app, |src| set_status_icon_visible(src, visible))
        .map_err(|e| format!("No se pudo guardar commands.toml: {e}"))?;
    eprintln!("zapdos: ajustes visible={visible}");
    Ok(())
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, on: bool) -> bool {
    status_icon::set_autostart(&app, on)
}

/// Ajustes, si está creada, vuelve a leer su estado (cambios desde el menú o el sistema).
pub fn refresh(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.emit("settings://open", "");
    }
}

#[tauri::command]
pub fn open_config(app: AppHandle) {
    status_icon::on_menu(&app, "open-config");
}

/// Abre *Privacidad y seguridad → Accesibilidad*.
#[tauri::command]
pub fn open_accessibility(app: AppHandle) {
    // Con prompt, macOS añade Zapdos a la lista (y muestra su propio aviso).
    if debug_env(AX_FILE_ENV).is_none() {
        MacOs.accessibility_trusted(true);
    }
    eprintln!("zapdos: abriendo {AX_PANE}");
    if let Err(e) = app.opener().open_url(AX_PANE, None::<&str>) {
        eprintln!("zapdos: no se pudo abrir Ajustes del Sistema: {e}");
    }
}

/// La página de Claude Console donde se crea la key.
#[tauri::command]
pub fn open_key_page(app: AppHandle) {
    eprintln!("zapdos: abriendo {KEY_PAGE}");
    if let Err(e) = app.opener().open_url(KEY_PAGE, None::<&str>) {
        eprintln!("zapdos: no se pudo abrir Claude Console: {e}");
    }
}

/// `section`: `permisos`, `atajos`, …. Seguro desde cualquier hilo. Al crear la ventana, la
/// sección va en la URL: su WebView aún no escucha eventos.
pub fn open(app: &AppHandle, section: Option<&str>) {
    super::recorder::refresh_system();
    let section = section.unwrap_or("").to_string();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let window = match handle.get_webview_window(WINDOW) {
            Some(w) => {
                let _ = w.emit("settings://open", &section);
                w
            }
            None => {
                let url = format!("index.html#settings:{section}");
                match super::floating_panel(&handle, WINDOW, &url, |b| {
                    b.title("Ajustes de Zapdos").inner_size(600.0, 640.0)
                }) {
                    Ok(w) => {
                        keep_alive(&handle, &w);
                        eprintln!("zapdos: ajustes creados");
                        w
                    }
                    Err(e) => return eprintln!("zapdos: no se pudo abrir Ajustes: {e}"),
                }
            }
        };
        super::present(&window);
        // Ajustes, siempre al frente y con el teclado (activa Zapdos; Notes no debe).
        let _ = window.set_focus();
        eprintln!("zapdos: ajustes abiertos sección={section}");
    });
}

pub fn hide_settings(app: &AppHandle) {
    if super::hide_if_visible(app, WINDOW) {
        eprintln!("zapdos: ajustes ocultos");
    }
}

/// Cerrar (Esc, ⌘W) ya la oculta (`floating_panel`); cerrarla o dejarla suelta el grabador.
fn keep_alive(app: &AppHandle, window: &WebviewWindow) {
    let app = app.clone();
    window.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { .. } = e {
            eprintln!("zapdos: ajustes ocultos");
        }
        if matches!(
            e,
            WindowEvent::CloseRequested { .. } | WindowEvent::Focused(false)
        ) {
            super::recorder::release(&app);
        }
    });
}

/// Cerrar el launcher suelta su guard, que restaura el clipboard.
#[tauri::command]
pub fn open_settings(app: AppHandle, section: Option<String>) {
    super::launcher::close_launcher(app.clone(), app.state());
    hide(&app);
    open(&app, section.as_deref());
}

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
    refresh(app);
    now
}

/// Solo en depuración (`zapdos --settings=<orden>`, reenviado por single-instance): el e2e
/// conduce Ajustes sin teclado. Órdenes: `open[:sección]`, `save_key:<key>`, `delete_key`,
/// `default_model:<id>`, `default_effort:<nivel>`, `timings:<ms>:<connect_s>:<idle_s>`,
/// `open_accessibility`, `close` (como Esc o ⌘W), `visible:<0|1>` y `autostart:<0|1>` (los
/// interruptores de General).
pub fn debug(app: &AppHandle, order: &str) {
    let mut parts = order.splitn(3, ':');
    let (cmd, a, b) = (parts.next(), parts.next(), parts.next());
    let app = app.clone();
    match (cmd, a, b) {
        (Some("open"), section, _) => open(&app, section),
        (Some("save_key"), Some(key), _) => {
            let key = key.to_string();
            std::thread::spawn(move || check_and_save(&app, &key));
        }
        (Some("delete_key"), _, _) => {
            if let Err(e) = delete_key() {
                eprintln!("zapdos: borrar key: {e}");
            }
        }
        (Some("default_model"), Some(model), _) => {
            let model = model.to_string();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = save_default_model(app, model).await {
                    eprintln!("zapdos: modelo predeterminado: {e}");
                }
            });
        }
        (Some("default_effort"), Some(effort), _) => {
            let effort = effort.to_string();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = save_default_effort(app, effort).await {
                    eprintln!("zapdos: esfuerzo predeterminado: {e}");
                }
            });
        }
        (Some("timings"), Some(ms), Some(rest)) => {
            let (c, i) = rest.split_once(':').unwrap_or((rest, ""));
            let d = Settings::default();
            let s = Settings {
                restore_delay_ms: ms.parse().unwrap_or(d.restore_delay_ms),
                connect_s: c.parse().unwrap_or(d.connect_s),
                idle_s: i.parse().unwrap_or(d.idle_s),
                ..d
            };
            let _ = save_settings(app, s);
        }
        (Some("open_accessibility"), _, _) => open_accessibility(app),
        (Some("visible"), Some(on), _) => {
            let on = on == "1";
            tauri::async_runtime::spawn(async move {
                if let Err(e) = set_menu_bar_visible(app, on).await {
                    eprintln!("zapdos: ajustes visible: {e}");
                }
            });
        }
        (Some("autostart"), Some(on), _) => {
            set_autostart(app, on == "1");
        }
        (Some("close"), _, _) => {
            if let Some(w) = app.get_webview_window(WINDOW) {
                let _ = w.close();
            }
        }
        // Solo el nombre: los argumentos pueden llevar una key.
        _ => eprintln!(
            "zapdos: orden de ajustes desconocida: {}",
            cmd.unwrap_or("")
        ),
    }
}
