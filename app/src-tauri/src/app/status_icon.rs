//! El icono de estado en la barra de menús: aplica el `tray::Model` a la bandeja de Tauri y
//! atiende su menú. Se crea una vez; después solo cambian icono, tooltip, menú y visibilidad.

use super::{CONFIG_INVALID, hide, register_commands, start};
use crate::tray::{Kind, Model, Status, config_alert, dump};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Listener, Manager};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use tauri_plugin_opener::OpenerExt;
use zapdos_core::config::{Config, LiveConfig};
use zapdos_core::invocation::Action;
use zapdos_core::live::Live;

const ID: &str = "zapdos";

/// El modelo del icono y la última configuración válida (para pausar y lanzar recientes).
#[derive(Default)]
pub struct Tray {
    model: Mutex<Model>,
    /// El último modelo dibujado (solo en el hilo principal): sin cambios no se redibuja.
    drawn: Mutex<Option<Model>>,
    pub config: Mutex<Option<Arc<Config>>>,
}

/// Crea el icono en `idle`. Va en `setup()`, antes de registrar los atajos.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let model = Model {
        visible: true,
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        ..Model::default()
    };
    app.manage(Tray {
        model: Mutex::new(model),
        ..Tray::default()
    });
    TrayIconBuilder::with_id(ID)
        .icon(icon(Status::Idle))
        .icon_as_template(true)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, e| on_menu(app, e.id().as_ref()))
        .build(app)?;
    update(app, |_| {});
    Ok(())
}

/// Cambia el modelo y redibuja el icono en el hilo principal si cambió. Seguro desde
/// cualquier hilo: el lock del modelo se suelta antes de tocar la bandeja.
pub fn update(app: &AppHandle, change: impl FnOnce(&mut Model)) {
    let tray = app.state::<Tray>();
    let mut model = tray.model.lock().unwrap();
    let before = model.clone();
    change(&mut model);
    // Antes de dibujar el primero (`install`) siempre se encola.
    if *model == before && tray.drawn.lock().unwrap().is_some() {
        return;
    }
    drop(model);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let tray = handle.state::<Tray>();
        let model = tray.model.lock().unwrap().clone();
        let mut drawn = tray.drawn.lock().unwrap();
        if drawn.as_ref() == Some(&model) {
            return;
        }
        match apply(&handle, &model) {
            Ok(()) => *drawn = Some(model),
            Err(e) => eprintln!("zapdos: no se pudo actualizar el icono: {e}"),
        }
    });
}

pub fn paused(app: &AppHandle) -> bool {
    app.state::<Tray>().model.lock().unwrap().paused
}

/// Registra la configuración recién cargada como la última válida.
pub fn loaded(app: &AppHandle, config: &Arc<Config>) {
    *app.state::<Tray>().config.lock().unwrap() = Some(config.clone());
    let hotkey = config.launcher.effective_hotkey().to_string();
    update(app, |m| {
        m.launcher_hotkey = Some(hotkey);
        m.visible = config.tray.visible;
        m.alert("config", None);
    });
}

/// `attention` mientras `commands.toml` no sea válido; `loaded` lo quita al recargar.
pub fn listen_config(app: &AppHandle) {
    let handle = app.clone();
    app.listen_any(CONFIG_INVALID, move |e| {
        let reason = config_alert(e.payload());
        update(&handle, |m| m.alert("config", Some(reason)));
    });
}

/// El icono de `status`, decodificado una sola vez por sesión.
fn icon(status: Status) -> Image<'static> {
    static ICONS: OnceLock<[Image<'static>; 4]> = OnceLock::new();
    // @2x: tray-icon fija la altura en 18 pt, así se ve nítido en Retina.
    let decode = |png: &[u8]| Image::from_bytes(png).expect("PNG del icono de estado");
    let icons = ICONS.get_or_init(|| {
        [
            decode(include_bytes!("../../icons/tray/idle@2x.png")),
            decode(include_bytes!("../../icons/tray/running@2x.png")),
            decode(include_bytes!("../../icons/tray/paused@2x.png")),
            decode(include_bytes!("../../icons/tray/attention@2x.png")),
        ]
    });
    let i = match status {
        Status::Idle => 0,
        Status::Running => 1,
        Status::Paused => 2,
        Status::Attention => 3,
    };
    icons[i].clone()
}

fn apply(app: &AppHandle, model: &Model) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id(ID) else {
        return Ok(());
    };
    let items = model.menu();
    let menu = Menu::new(app)?;
    for item in &items {
        let (id, label) = (item.id.as_str(), item.label.as_str());
        match &item.kind {
            Kind::Action(hotkey) => {
                let built =
                    MenuItem::with_id(app, id, label, true, hotkey.as_deref()).or_else(|_| {
                        eprintln!("zapdos: atajo {hotkey:?} no válido en el menú");
                        MenuItem::with_id(app, id, label, true, None::<&str>)
                    })?;
                menu.append(&built)?
            }
            Kind::Note => menu.append(&MenuItem::with_id(app, id, label, false, None::<&str>)?)?,
            Kind::Check(on) => menu.append(&CheckMenuItem::with_id(
                app,
                id,
                label,
                true,
                *on,
                None::<&str>,
            )?)?,
            Kind::About => menu.append(&PredefinedMenuItem::about(app, Some(label), None)?)?,
            Kind::Separator => menu.append(&PredefinedMenuItem::separator(app)?)?,
        }
    }
    let status = model.status();
    tray.set_icon(Some(icon(status)))?;
    // `set_icon` pierde la marca de template en macOS.
    tray.set_icon_as_template(true)?;
    tray.set_tooltip(Some(model.tooltip()))?;
    tray.set_menu(Some(menu))?;
    tray.set_visible(model.shown())?;
    if cfg!(debug_assertions) {
        eprintln!(
            "zapdos: tray estado={} visible={} tooltip=«{}» menu={}",
            format!("{status:?}").to_lowercase(),
            model.shown(),
            model.tooltip(),
            dump(&items)
        );
    }
    Ok(())
}

/// Un clic en el menú (o `--tray=<id>` en una segunda instancia de depuración).
pub fn on_menu(app: &AppHandle, id: &str) {
    eprintln!("zapdos: menú {id}");
    let config = app.state::<Tray>().config.lock().unwrap().clone();
    match id {
        "launcher" => {
            if let Some(config) = config {
                super::launcher::toggle(app, config, Instant::now());
            }
        }
        "settings" => super::settings::open(app, None),
        "cancel" => {
            hide(app);
            app.state::<Live>().send(Action::Cancel);
        }
        "pause" => {
            let pause = !paused(app);
            if pause {
                let _ = app.global_shortcut().unregister_all();
                eprintln!("zapdos: atajos en pausa");
            }
            update(app, |m| m.paused = pause);
            if let (false, Some(config)) = (pause, &config) {
                register_commands(app, config.clone());
            }
        }
        "reload" => {
            if let Some(live) = app.try_state::<Arc<Mutex<LiveConfig>>>() {
                super::reload(app, &mut live.lock().unwrap());
            }
        }
        "open-config" => {
            if let Some(path) = super::config_path(app)
                && let Err(e) = app.opener().open_path(path.to_string_lossy(), None::<&str>)
            {
                eprintln!("zapdos: no se pudo abrir {}: {e}", path.display());
            }
        }
        "autostart" => {
            let auto = app.autolaunch();
            let _ = match auto.is_enabled().unwrap_or(false) {
                true => auto.disable(),
                false => auto.enable(),
            };
            let on = auto.is_enabled().unwrap_or(false);
            update(app, |m| m.autostart = on);
        }
        "quit" => quit(app),
        _ => {
            let recent = id.strip_prefix("recent:");
            if let (Some(cmd), Some(config)) = (recent, config)
                && let Some(i) = config.commands.iter().position(|c| c.id.get_ref() == cmd)
            {
                start(app, config, i);
            }
        }
    }
}

/// Salir: desregistra los atajos, cancela la Invocación en vuelo y espera a que su guard
/// restaure el clipboard. Espera en otro hilo: la Invocación necesita el principal.
fn quit(app: &AppHandle) {
    let _ = app.global_shortcut().unregister_all();
    super::launcher::close_launcher(app.clone(), app.state());
    app.state::<Live>().send(Action::Cancel);
    let app = app.clone();
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.state::<Live>().is_live() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        app.exit(0);
    });
}
