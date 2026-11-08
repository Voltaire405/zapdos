//! El icono de estado en la barra de menús: su modelo puro (estado, tooltip y menú), que se
//! aplica a la bandeja de Tauri, y su menú. Se crea una vez; después solo cambian icono,
//! tooltip, menú y visibilidad.

use super::{CONFIG_INVALID, QUITTING, current_config, hide, rearm_shortcuts, start};
use crate::hotkey::symbols;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::menu::{AboutMetadataBuilder, CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Listener, Manager};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;
use zapdos_core::config::Config;
use zapdos_core::in_flight::InFlight;
use zapdos_core::invocation::Action;

/// Texto legal de «Acerca de» (el panel nativo y la pestaña de Ajustes, `Settings.tsx`).
const COPYRIGHT: &str = "© Micromegasoft 2026. All Rights Reserved.";
const ID: &str = "zapdos";

/// Estado del icono; prioridad `attention > running > paused > idle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Idle,
    Paused,
    Running,
    Attention,
}

/// Lo que el icono sabe de Zapdos. Todo cambio pasa por aquí y el icono se redibuja entero.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Model {
    /// Atajo del launcher tal como está en `commands.toml` (`Alt+Space`).
    pub launcher_hotkey: Option<String>,
    /// Atajo de Zapdos Notes (`None`: sin atajo).
    pub notes_hotkey: Option<String>,
    /// Título del comando en vuelo.
    pub running: Option<String>,
    pub paused: bool,
    /// Avisos de atención por origen (`config`, `permiso`…), en orden de llegada.
    pub attention: Vec<(&'static str, String)>,
    /// Comandos recientes `(id, título)`, el último primero.
    pub recent: Vec<(String, String)>,
    /// `[tray] visible`.
    pub visible: bool,
    pub autostart: bool,
}

impl Model {
    pub fn status(&self) -> Status {
        if !self.attention.is_empty() {
            Status::Attention
        } else if self.running.is_some() {
            Status::Running
        } else if self.paused {
            Status::Paused
        } else {
            Status::Idle
        }
    }

    /// `[tray] visible = false` lo oculta, salvo en `attention`.
    pub fn shown(&self) -> bool {
        self.visible || self.status() == Status::Attention
    }

    /// Empieza el stream de `title`: `running`.
    pub fn stream_started(&mut self, title: &str) {
        self.running = Some(title.to_string());
    }

    /// El stream terminó: un resultado pendiente ya no está en vuelo.
    pub fn stream_finished(&mut self) {
        self.running = None;
    }

    /// Un comando recién lanzado pasa al frente de los recientes.
    pub fn push_recent(&mut self, id: &str, title: &str) {
        self.recent.retain(|(i, _)| i != id);
        self.recent.insert(0, (id.into(), title.into()));
        self.recent.truncate(5);
    }

    /// Pone o quita (`None`) el aviso de un origen.
    pub fn alert(&mut self, origin: &'static str, reason: Option<String>) {
        self.attention.retain(|(o, _)| *o != origin);
        self.attention.extend(reason.map(|r| (origin, r)));
    }

    pub fn tooltip(&self) -> String {
        let detail = match self.status() {
            Status::Attention => self.attention[0].1.clone(),
            // El texto de la spec, sin el prefijo.
            Status::Running => {
                return format!("Ejecutando: {}…", self.running.as_deref().unwrap_or(""));
            }
            Status::Paused => "atajos en pausa".into(),
            Status::Idle => match &self.launcher_hotkey {
                Some(h) => format!("{} abre el launcher", symbols(h)),
                None => return "Zapdos".into(),
            },
        };
        format!("Zapdos · {detail}")
    }
}

/// Una entrada del menú. El `id` es lo que llega en el evento de clic.
#[derive(Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub kind: Kind,
}

#[derive(Debug, PartialEq)]
pub enum Kind {
    /// Con el atajo que muestra macOS a la derecha.
    Action(Option<String>),
    /// Texto informativo, no clicable.
    Note,
    Check(bool),
    About,
    Separator,
}

impl Model {
    pub fn menu(&self) -> Vec<Item> {
        let item = |id: &str, label: &str, kind| Item {
            id: id.into(),
            label: label.into(),
            kind,
        };
        let action = |id: &str, label: &str| item(id, label, Kind::Action(None));
        let sep = || item("", "", Kind::Separator);
        let mut menu = vec![];
        for (origin, reason) in &self.attention {
            menu.push(item(&format!("attention:{origin}"), reason, Kind::Note));
        }
        if !menu.is_empty() {
            menu.push(sep());
        }
        let hotkey = self.launcher_hotkey.clone();
        menu.push(item("launcher", "Abrir launcher", Kind::Action(hotkey)));
        let notes = self.notes_hotkey.clone();
        menu.push(item("notes", "Zapdos Notes", Kind::Action(notes)));
        if let Some(title) = &self.running {
            menu.push(action("cancel", &format!("Cancelar: {title}")));
        }
        if !self.recent.is_empty() {
            menu.push(sep());
        }
        for (id, title) in &self.recent {
            menu.push(action(&format!("recent:{id}"), title));
        }
        menu.extend([
            sep(),
            item("pause", "Pausar atajos", Kind::Check(self.paused)),
            action("reload", "Recargar configuración"),
            action("open-config", "Abrir commands.toml"),
            sep(),
            action("settings", "Ajustes…"),
            item(
                "autostart",
                "Iniciar con la sesión",
                Kind::Check(self.autostart),
            ),
            item("about", "Acerca de Zapdos", Kind::About),
            sep(),
            action("quit", "Salir"),
        ]);
        menu
    }
}

/// El menú en una línea, para el log y las pruebas.
pub fn dump(menu: &[Item]) -> String {
    let labels: Vec<String> = menu
        .iter()
        .map(|i| match &i.kind {
            Kind::Action(Some(h)) => format!("{} [{h}]", i.label),
            Kind::Action(None) | Kind::About => i.label.clone(),
            Kind::Note => format!("({})", i.label),
            Kind::Check(on) => format!("[{}] {}", if *on { "x" } else { " " }, i.label),
            Kind::Separator => "---".into(),
        })
        .collect();
    labels.join(" | ")
}

/// «commands.toml, línea N: detalle» → «Error en commands.toml (línea N)».
pub fn config_alert(message: &str) -> String {
    let line = message.split_once("línea ").map(|(_, rest)| {
        rest.chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
    });
    match line.filter(|n| !n.is_empty()) {
        Some(n) => format!("Error en commands.toml (línea {n})"),
        None => "Error en commands.toml".into(),
    }
}

/// El modelo del icono.
#[derive(Default)]
pub struct StatusIcon {
    model: Mutex<Model>,
    /// El último modelo dibujado (solo en el hilo principal): sin cambios no se redibuja.
    drawn: Mutex<Option<Model>>,
}

/// Crea el icono en `idle`. Va en `setup()`, antes de registrar los atajos.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let model = Model {
        visible: true,
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        ..Model::default()
    };
    app.manage(StatusIcon {
        model: Mutex::new(model),
        ..StatusIcon::default()
    });
    TrayIconBuilder::with_id(ID)
        .icon(icon(Status::Idle))
        // El rayo del logo como template image: macOS lo tiñe según la barra.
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
    let icon = app.state::<StatusIcon>();
    let mut model = icon.model.lock().unwrap();
    let before = model.clone();
    change(&mut model);
    // Antes de dibujar el primero (`install`) siempre se encola.
    if *model == before && icon.drawn.lock().unwrap().is_some() {
        return;
    }
    drop(model);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let icon = handle.state::<StatusIcon>();
        let model = icon.model.lock().unwrap().clone();
        let mut drawn = icon.drawn.lock().unwrap();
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
    app.state::<StatusIcon>().model.lock().unwrap().paused
}

/// Refleja la configuración recién cargada: atajo del launcher, visibilidad y sin aviso.
pub fn loaded(app: &AppHandle, config: &Arc<Config>) {
    let hotkey = config.launcher.effective_hotkey().to_string();
    update(app, |m| {
        m.launcher_hotkey = Some(hotkey);
        m.notes_hotkey = config.notes.hotkey.clone();
        m.visible = config.status_icon.visible;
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
            Kind::About => {
                // En inglés y con la empresa, como el de Raycast; la versión la pone el bundle.
                let about = AboutMetadataBuilder::new()
                    .name(Some("Zapdos"))
                    .copyright(Some(COPYRIGHT))
                    .icon(Some(Image::from_bytes(include_bytes!(
                        "../../icons/128x128@2x.png"
                    ))?))
                    .build();
                menu.append(&PredefinedMenuItem::about(app, Some(label), Some(about))?)?
            }
            Kind::Separator => menu.append(&PredefinedMenuItem::separator(app)?)?,
        }
    }
    let status = model.status();
    // `set_icon` a secas pierde la marca de template en macOS.
    tray.set_icon_with_as_template(Some(icon(status)), true)?;
    tray.set_tooltip(Some(model.tooltip()))?;
    tray.set_menu(Some(menu))?;
    tray.set_visible(model.shown())?;
    if cfg!(debug_assertions) {
        eprintln!(
            "zapdos: icono estado={} visible={} tooltip=«{}» menu={}",
            format!("{status:?}").to_lowercase(),
            model.shown(),
            model.tooltip(),
            dump(&items)
        );
    }
    Ok(())
}

/// Un clic en el menú (o `--icono=<id>` en una segunda instancia de depuración).
pub fn on_menu(app: &AppHandle, id: &str) {
    eprintln!("zapdos: menú {id}");
    let config = current_config(app);
    match id {
        "launcher" => {
            if let Some(config) = config {
                super::launcher::toggle(app, config, Instant::now());
            }
        }
        "settings" => super::settings::open(app, None),
        "notes" => super::notes::toggle(app),
        "cancel" => {
            hide(app);
            app.state::<InFlight>().send(Action::Cancel);
        }
        "pause" => {
            let pause = !paused(app);
            if pause {
                eprintln!("zapdos: atajos en pausa");
            }
            update(app, |m| m.paused = pause);
            rearm_shortcuts(app);
        }
        "reload" => super::request_reload(app),
        "open-config" => {
            if let Some(path) = super::config_path(app)
                && let Err(e) = app.opener().open_path(path.to_string_lossy(), None::<&str>)
            {
                eprintln!("zapdos: no se pudo abrir {}: {e}", path.display());
            }
        }
        "autostart" => {
            let on = app.autolaunch().is_enabled().unwrap_or(false);
            set_autostart(app, !on);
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

/// «Iniciar con la sesión», desde el menú o desde Ajustes: aplica y refleja en los dos el
/// estado real del LaunchAgent.
pub fn set_autostart(app: &AppHandle, on: bool) -> bool {
    let auto = app.autolaunch();
    let _ = if on { auto.enable() } else { auto.disable() };
    let on = auto.is_enabled().unwrap_or(false);
    update(app, |m| m.autostart = on);
    super::settings::refresh(app);
    on
}

/// Salir: desregistra los atajos, cancela la Invocación en vuelo y espera a que su guard
/// restaure el clipboard. Espera en otro hilo: la Invocación necesita el principal.
fn quit(app: &AppHandle) {
    QUITTING.store(true, Ordering::Relaxed);
    rearm_shortcuts(app);
    super::launcher::close_launcher(app.clone(), app.state());
    app.state::<InFlight>().send(Action::Cancel);
    let app = app.clone();
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.state::<InFlight>().is_live() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        app.exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_aviso_de_config_conserva_solo_la_linea() {
        let msg = "\"commands.toml, línea 12: falta `model`\"";
        assert_eq!(config_alert(msg), "Error en commands.toml (línea 12)");
        assert_eq!(config_alert("no existe"), "Error en commands.toml");
    }

    #[test]
    fn un_resultado_pendiente_terminado_deja_el_icono_en_idle() {
        let mut m = Model::default();
        m.stream_started("Corregir");
        assert_eq!(m.status(), Status::Running);
        // El stream terminó y el resultado espera a Enter: ya no está en vuelo.
        m.stream_finished();
        assert_eq!(m.status(), Status::Idle);
        assert_eq!(m.tooltip(), "Zapdos");
    }

    #[test]
    fn la_prioridad_es_attention_running_paused_idle() {
        let mut m = Model::default();
        assert_eq!(m.status(), Status::Idle);
        m.paused = true;
        assert_eq!(m.status(), Status::Paused);
        m.running = Some("Corregir".into());
        assert_eq!(m.status(), Status::Running);
        m.attention
            .push(("config", "Error en commands.toml (línea 3)".into()));
        assert_eq!(m.status(), Status::Attention);
    }

    #[test]
    fn el_tooltip_muestra_el_atajo_real_el_comando_en_curso_o_el_motivo() {
        let mut m = Model {
            launcher_hotkey: Some("Ctrl+Shift+Alt+Super+Space".into()),
            ..Model::default()
        };
        assert_eq!(m.tooltip(), "Zapdos · ⌃⇧⌥⌘Space abre el launcher");
        m.launcher_hotkey = Some("alt+k".into());
        assert_eq!(m.tooltip(), "Zapdos · ⌥K abre el launcher");
        m.launcher_hotkey = None;
        assert_eq!(m.tooltip(), "Zapdos");
        m.paused = true;
        assert_eq!(m.tooltip(), "Zapdos · atajos en pausa");
        m.running = Some("Corregir".into());
        assert_eq!(m.tooltip(), "Ejecutando: Corregir…");
        m.attention
            .push(("config", "Error en commands.toml (línea 3)".into()));
        assert_eq!(m.tooltip(), "Zapdos · Error en commands.toml (línea 3)");
    }

    #[test]
    fn los_recientes_son_cinco_el_ultimo_primero_y_sin_repetir() {
        let mut m = Model::default();
        for id in ["a", "b", "c", "d", "e", "f", "c"] {
            m.push_recent(id, &id.to_uppercase());
        }
        let ids: Vec<_> = m.recent.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["c", "f", "e", "d", "b"]);
    }

    #[test]
    fn oculto_por_config_salvo_en_attention() {
        let mut m = Model::default();
        assert!(!m.shown());
        m.attention.push(("config", "x".into()));
        assert!(m.shown());
        m.attention.clear();
        m.visible = true;
        assert!(m.shown());
    }

    #[test]
    fn el_menu_en_reposo_abre_el_launcher_con_su_atajo() {
        let m = Model {
            launcher_hotkey: Some("Alt+Space".into()),
            ..Model::default()
        };
        assert_eq!(
            dump(&m.menu()),
            "Abrir launcher [Alt+Space] | Zapdos Notes | --- | [ ] Pausar atajos | Recargar configuración | \
             Abrir commands.toml | --- | Ajustes… | [ ] Iniciar con la sesión | Acerca de Zapdos | \
             --- | Salir"
        );
    }

    #[test]
    fn el_menu_muestra_avisos_cancelar_y_recientes() {
        let mut m = Model {
            running: Some("Corregir".into()),
            paused: true,
            autostart: true,
            ..Model::default()
        };
        m.alert("config", Some("Error en commands.toml (línea 3)".into()));
        m.push_recent("resumir", "Resumir");
        m.push_recent("corregir", "Corregir");
        let menu = m.menu();
        assert_eq!(
            dump(&menu),
            "(Error en commands.toml (línea 3)) | --- | Abrir launcher | Zapdos Notes | Cancelar: Corregir | --- | \
             Corregir | Resumir | --- | [x] Pausar atajos | Recargar configuración | \
             Abrir commands.toml | --- | Ajustes… | [x] Iniciar con la sesión | Acerca de Zapdos | \
             --- | Salir"
        );
        let ids: Vec<_> = menu
            .iter()
            .map(|i| i.id.as_str())
            .filter(|i| i.starts_with("r"))
            .collect();
        assert_eq!(ids, ["recent:corregir", "recent:resumir", "reload"]);
    }
}
