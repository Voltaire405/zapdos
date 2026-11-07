//! Ajustes (ticket 13): la ventana `settings`, las keys en el llavero, los tiempos de la
//! Invocación y el permiso de Accesibilidad. El WebView manda una key para guardarla, pero
//! nunca la recibe: solo `has_key`.

use super::status_icon;
use super::{applied, config_path, current_config, hide};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;
use zapdos_core::config::{Config, ConfigHandle, ProviderKind, set_status_icon_visible};
use zapdos_core::debug_env;
use zapdos_core::llm::probe;
use zapdos_core::ports::Permissions;
use zapdos_core::settings::Settings;
use zapdos_platform::keychain::{has_key, read_key};
use zapdos_platform::macos::MacOs;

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
    /// `[tray] visible` de la configuración vigente.
    visible: bool,
    autostart: bool,
}

#[derive(Serialize)]
struct ProviderRow {
    id: String,
    kind: &'static str,
    base_url: String,
    requires_key: bool,
    has_key: bool,
}

/// La última configuración válida, si tiene el proveedor `id`.
fn with_provider(app: &AppHandle, id: &str) -> Result<Arc<Config>, String> {
    current_config(app)
        .filter(|c| c.provider(id).is_some())
        .ok_or_else(|| format!("no hay ningún proveedor `{id}` en commands.toml"))
}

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
        visible,
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
    };
    if cfg!(debug_assertions) {
        // Resumen para el e2e (qué proveedores tienen key y el permiso), en el orden de
        // los campos: `json!` los ordenaría.
        #[derive(Serialize)]
        struct Key<'a> {
            id: &'a str,
            has_key: bool,
        }
        #[derive(Serialize)]
        struct Summary<'a> {
            providers: Vec<Key<'a>>,
            trusted: bool,
            visible: bool,
            autostart: bool,
        }
        let summary = Summary {
            providers: (view.providers.iter())
                .map(|p| Key {
                    id: &p.id,
                    has_key: p.has_key,
                })
                .collect(),
            trusted: view.trusted,
            visible: view.visible,
            autostart: view.autostart,
        };
        let json = serde_json::to_string(&summary).unwrap_or_default();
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
    zapdos_platform::keychain::save_key(&id, key)?;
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

/// General → «Mostrar en la barra de menús»: escribe `[tray] visible` y lo aplica al
/// instante (en `attention` el icono se sigue viendo). `async`: rearmar los atajos necesita
/// el hilo principal libre.
#[tauri::command]
pub async fn set_menu_bar_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    let config = app
        .try_state::<ConfigHandle>()
        .ok_or("No se encontró commands.toml")?
        .edit(|src| set_status_icon_visible(src, visible))
        .map_err(|e| format!("No se pudo guardar commands.toml: {e}"))?;
    if let Some(config) = config {
        applied(&app, &config);
    }
    eprintln!("zapdos: ajustes visible={visible}");
    Ok(())
}

/// General → «Iniciar con la sesión»: el mismo interruptor que el del menú.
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

/// El botón del onboarding: *Privacidad y seguridad → Accesibilidad*.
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

/// Muestra Ajustes en `section` (`permisos`, `atajos`, …). Seguro desde cualquier hilo.
/// La ventana se crea la primera vez (con la sección en la URL, antes de que su WebView
/// escuche eventos) y después solo se oculta y se vuelve a mostrar.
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
                let url = WebviewUrl::App(format!("index.html#settings:{section}").into());
                match WebviewWindowBuilder::new(&handle, WINDOW, url)
                    .title("Ajustes de Zapdos")
                    .inner_size(600.0, 640.0)
                    // Material translúcido como el launcher; `active`: Zapdos nunca es la app
                    // activa y el material inactivo es plano. Sin barra ni semáforo, como
                    // Raycast: se cierra con Esc o ⌘W y se arrastra por su franja superior.
                    .transparent(true)
                    .effects(
                        EffectsBuilder::new()
                            .effect(Effect::HudWindow)
                            .state(EffectState::Active)
                            .build(),
                    )
                    .decorations(false)
                    .build()
                {
                    Ok(w) => {
                        // Como el launcher: recibe el teclado sin activar Zapdos (ticket 17).
                        // SAFETY: hilo principal y ventana recién creada.
                        if let Ok(ns) = w.ns_window() {
                            unsafe { zapdos_platform::macos::into_panel(ns) };
                        }
                        keep_alive(&handle, &w);
                        eprintln!("zapdos: ajustes creados");
                        w
                    }
                    Err(e) => return eprintln!("zapdos: no se pudo abrir Ajustes: {e}"),
                }
            }
        };
        super::present(&window);
        eprintln!("zapdos: ajustes abiertos sección={section}");
    });
}

/// Cerrar (Esc, ⌘W) solo oculta la ventana; cerrarla o dejarla suelta el grabador.
fn keep_alive(app: &AppHandle, window: &WebviewWindow) {
    let (app, hidden) = (app.clone(), window.clone());
    window.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            let _ = hidden.hide();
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
    refresh(app);
    now
}

/// Solo en depuración (`zapdos --settings=<orden>`, reenviado por single-instance): el e2e
/// conduce Ajustes sin teclado. Órdenes: `open[:sección]`, `save_key:<id>:<key>`,
/// `test_key:<id>`, `timings:<ms>:<connect_s>:<idle_s>`, `open_accessibility`, `close`
/// (como Esc o ⌘W), `visible:<0|1>` y `autostart:<0|1>` (los interruptores de General).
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
            let (c, i) = rest.split_once(':').unwrap_or((rest, ""));
            let d = Settings::default();
            let s = Settings {
                restore_delay_ms: ms.parse().unwrap_or(d.restore_delay_ms),
                connect_s: c.parse().unwrap_or(d.connect_s),
                idle_s: i.parse().unwrap_or(d.idle_s),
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
        _ => eprintln!("zapdos: orden de ajustes desconocida: {order}"),
    }
}
