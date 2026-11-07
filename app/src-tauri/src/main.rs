//! Zapdos: app residente. El atajo de un comando captura el destino, muestra la vista de
//! resultado con el stream y espera a Enter (acción primaria) o Esc (ADR-0001).
//! La Invocación vive en `zapdos-core`; aquí solo se conectan Tauri y los puertos de macOS.
//! El WebView solo recibe eventos `invocation://*`: ni keys ni HTTP.

mod tray;

#[cfg(target_os = "macos")]
mod app {
    /// Todo `eprintln!` de este módulo (y de sus hijos) va a stderr y al log rotativo (`app_log_dir`), así
    /// ninguna línea se escapa de la rotación. Solo se registran líneas sin textos ni keys.
    macro_rules! eprintln {
        ($($arg:tt)*) => {{
            let line = format!($($arg)*);
            std::eprintln!("{line}");
            if let Some(log) = $crate::app::LOG.get() {
                log.write(&line);
            }
        }};
    }

    mod launcher;
    mod status_icon;

    use std::path::PathBuf;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;
    use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
    use tauri_plugin_notification::NotificationExt;
    use zapdos_core::config::{Command, Config, LiveConfig};
    use zapdos_core::llm::{LlmProvider, connect};
    use zapdos_core::log::{MAX_LOG_BYTES, RotatingLog};
    use zapdos_core::ports::Permissions;
    use zapdos_core::spike::{
        Action, Outcome, Ports, RESTORE_DELAY, Report, StrategyCache, Ui, invoke,
    };
    use zapdos_platform::macos::{MacOs, float_over_fullscreen};

    /// Variable de entorno con la ruta de `commands.toml` (pruebas); si no, `app_config_dir`.
    const CONFIG_ENV: &str = "ZAPDOS_CONFIG";
    /// Cada cuánto se relee `commands.toml` (recarga en caliente).
    const CONFIG_POLL: Duration = Duration::from_secs(1);
    /// Eventos para el icono de estado: `config://invalid` (mensaje con la línea) y
    /// `config://reloaded`.
    pub const CONFIG_INVALID: &str = "config://invalid";
    pub const CONFIG_RELOADED: &str = "config://reloaded";

    static LOG: OnceLock<RotatingLog> = OnceLock::new();
    /// Caché de estrategia de lectura de la sesión.
    static CACHE: StrategyCache = StrategyCache::new();

    /// La Invocación actual: su cancelación y el canal por el que llega la acción del usuario.
    #[derive(Default)]
    struct Current(Mutex<Option<(Arc<AtomicBool>, mpsc::Sender<Action>)>>);

    pub fn run() {
        tauri::Builder::default()
            // Primero: una segunda instancia termina sin crear otro icono.
            .plugin(tauri_plugin_single_instance::init(|app, argv, _| {
                // Solo en depuración: `zapdos --tray=<id>` pulsa ese ítem del menú (e2e).
                let item = argv.iter().find_map(|a| a.strip_prefix("--tray="));
                if let (true, Some(id)) = (cfg!(debug_assertions), item) {
                    let (app, id) = (app.clone(), id.to_string());
                    let _ = app
                        .clone()
                        .run_on_main_thread(move || status_icon::on_menu(&app, &id));
                    return;
                }
                eprintln!("zapdos: ya hay una instancia en marcha");
            }))
            .plugin(tauri_plugin_global_shortcut::Builder::new().build())
            .plugin(tauri_plugin_notification::init())
            .plugin(tauri_plugin_opener::init())
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                None,
            ))
            .manage(Current::default())
            .manage(launcher::Picking::default())
            .invoke_handler(tauri::generate_handler![
                primary,
                cancel,
                launcher::search,
                launcher::launch,
                launcher::close_launcher,
                launcher::open_settings
            ])
            .setup(|app| {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                if let Ok(dir) = app.path().app_log_dir() {
                    let _ = LOG.set(RotatingLog::new(dir.join("zapdos.log"), MAX_LOG_BYTES));
                }
                let window = app.get_webview_window("main").expect("ventana main");
                // SAFETY: `setup` corre en el hilo principal y la ventana existe.
                unsafe { float_over_fullscreen(window.ns_window()?) };
                status_icon::install(app.handle())?;
                if MacOs.accessibility_trusted(true) {
                    eprintln!("zapdos: permiso de Accesibilidad concedido");
                } else {
                    eprintln!("zapdos: falta el permiso de Accesibilidad");
                }
                status_icon::listen_config(app.handle()); // antes de la carga inicial
                watch_config(app.handle());
                eprintln!("zapdos: residente");
                Ok(())
            })
            .run(tauri::generate_context!())
            .expect("no se pudo arrancar Zapdos");
    }

    fn config_path(app: &AppHandle) -> Option<PathBuf> {
        match std::env::var_os(CONFIG_ENV) {
            Some(path) => Some(path.into()),
            None => Some(app.path().app_config_dir().ok()?.join("commands.toml")),
        }
    }

    /// Carga `commands.toml` y lo relee cada `CONFIG_POLL`: un cambio válido sustituye los
    /// atajos; uno inválido se avisa y se sigue con la última configuración válida.
    fn watch_config(app: &AppHandle) {
        let Some(path) = config_path(app) else {
            return notify(app, "No se encontró la carpeta de configuración");
        };
        eprintln!("zapdos: configuración {}", path.display());
        let live = Arc::new(Mutex::new(LiveConfig::new(path)));
        app.manage(live.clone());
        reload(app, &mut live.lock().unwrap());
        let app = app.clone();
        // ponytail: sondeo del contenido cada segundo en vez de FSEvents; basta para un
        // archivo pequeño editado a mano.
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(CONFIG_POLL);
                reload(&app, &mut live.lock().unwrap());
            }
        });
    }

    pub fn reload(app: &AppHandle, live: &mut LiveConfig) {
        match live.poll() {
            Ok(false) => {}
            Ok(true) => {
                let config = live.current.clone().expect("recién cargada");
                status_icon::loaded(app, &config);
                if !status_icon::paused(app) {
                    let _ = app.global_shortcut().unregister_all();
                    register_commands(app, config);
                }
                eprintln!("zapdos: configuración cargada");
                let _ = app.emit(CONFIG_RELOADED, ());
            }
            Err(e) => {
                let kept = if live.current.is_some() {
                    "se mantiene la configuración anterior"
                } else {
                    "sin configuración"
                };
                eprintln!("zapdos: {e}; {kept}");
                let _ = app.emit(CONFIG_INVALID, e.to_string());
                notify(app, &e.to_string());
            }
        }
    }

    /// Registra el atajo de cada comando de `config`.
    fn register_commands(app: &AppHandle, config: Arc<Config>) {
        launcher::register(app, config.clone());
        for (i, command) in config.commands.iter().enumerate() {
            let Some(hotkey) = &command.hotkey else {
                continue;
            };
            let id = command.id.get_ref();
            let shortcut = match hotkey.parse::<Shortcut>() {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("zapdos: atajo `{hotkey}` de `{id}` no válido: {e}");
                    continue;
                }
            };
            let config = config.clone();
            let registered = app
                .global_shortcut()
                .on_shortcut(shortcut, move |app, _, e| {
                    if e.state == ShortcutState::Pressed {
                        start(app, config.clone(), i);
                    }
                });
            match registered {
                Ok(()) => eprintln!("zapdos: atajo {hotkey} → {id}"),
                Err(e) => eprintln!("zapdos: no se pudo registrar `{hotkey}` de `{id}`: {e}"),
            }
        }
    }

    /// Arranca una Invocación en otro hilo: el guard del clipboard duerme y el stream
    /// bloquea, y el hilo principal debe seguir atendiendo la ventana.
    fn start(app: &AppHandle, config: Arc<Config>, index: usize) {
        let state = app.state::<Current>();
        let mut current = state.0.lock().unwrap();
        if current.is_some() {
            return notify(app, "Ya hay una invocación en curso");
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        *current = Some((cancel.clone(), tx));
        let command = &config.commands[index];
        let title = command.title.clone();
        status_icon::update(app, |m| {
            m.used(command.id.get_ref(), &title);
            m.running = Some(title.clone());
        });
        let app = app.clone();
        std::thread::spawn(move || {
            run_invocation(&app, &config.commands[index], &config, &cancel, rx);
            *app.state::<Current>().0.lock().unwrap() = None;
            status_icon::update(&app, |m| m.running = None);
        });
    }

    fn run_invocation(
        app: &AppHandle,
        command: &Command,
        config: &Config,
        cancel: &AtomicBool,
        actions: mpsc::Receiver<Action>,
    ) {
        // La key se lee antes de capturar: el diálogo del llavero robaría el foco al destino.
        let llm = match llm_for(command, config) {
            Ok(llm) => llm,
            Err(e) => {
                eprintln!("zapdos: {e}");
                return notify(app, &e);
            }
        };
        let window = app.get_webview_window("main").expect("ventana main");
        let mut ui = WindowUi {
            app: app.clone(),
            window: window.clone(),
            title: command.title.clone(),
            actions,
        };
        let ports = Ports {
            focus: &MacOs,
            selection: &MacOs,
            clipboard: &MacOs,
            keyboard: &MacOs,
            cache: &CACHE,
        };
        let r = invoke(&ports, command, &*llm, cancel, RESTORE_DELAY, &mut ui);
        report(app, &window, &r);
    }

    /// Registra la Invocación terminada y avisa de su desenlace.
    fn report(app: &AppHandle, window: &WebviewWindow, report: &Report) {
        eprintln!("zapdos: {report}");
        match &report.outcome {
            Outcome::NoInput => notify(app, "No hay texto seleccionado"),
            Outcome::Copied | Outcome::CopiedFocusLost => {
                notify(app, "Resultado copiado al portapapeles")
            }
            // La vista sigue abierta con el error hasta Esc.
            Outcome::LlmFailed(e) => {
                let _ = window.emit("invocation://error", e);
            }
            Outcome::ClipboardWriteFailed | Outcome::PasteFailed => {
                notify(app, "No se pudo pegar el resultado")
            }
            _ => {}
        }
    }

    /// Conecta con el proveedor del comando, con la key del llavero si la pide.
    fn llm_for(
        command: &Command,
        config: &Config,
    ) -> Result<Box<dyn LlmProvider + Send + Sync>, String> {
        let provider = config
            .provider(command.provider.get_ref())
            .expect("validado al cargar");
        let id = provider.id.get_ref();
        let key = match provider.requires_key {
            false => None,
            true => match keyring::Entry::new("zapdos", id).and_then(|e| e.get_password()) {
                Ok(key) => Some(key),
                Err(keyring::Error::NoEntry) => None,
                Err(e) => return Err(format!("no se pudo leer la key de `{id}`: {e}")),
            },
        };
        connect(provider, key).map_err(|e| format!("{e} (llavero: service zapdos, account {id})"))
    }

    /// La vista de resultado de la ventana precreada.
    struct WindowUi {
        app: AppHandle,
        window: WebviewWindow,
        title: String,
        actions: mpsc::Receiver<Action>,
    }

    impl Ui for WindowUi {
        fn show(&mut self) {
            let _ = self.window.emit("invocation://start", &self.title);
            place_in_upper_third(&self.window);
            let _ = self.app.show();
            let _ = self.window.show();
            let _ = self.window.set_focus();
        }

        fn delta(&mut self, text: &str) {
            let _ = self.window.emit("invocation://delta", text);
        }

        fn decide(&mut self, _: &str) -> Action {
            let _ = self.window.emit("invocation://done", ());
            eprintln!("zapdos: resultado listo");
            // Los comandos `primary`/`cancel` ya ocultaron la ventana.
            self.actions.recv().unwrap_or(Action::Cancel)
        }
    }

    /// Centrada en horizontal y en el tercio superior del monitor del cursor.
    fn place_in_upper_third(window: &WebviewWindow) {
        let monitor = window
            .cursor_position()
            .ok()
            .and_then(|c| window.monitor_from_point(c.x, c.y).ok().flatten())
            .or_else(|| window.primary_monitor().ok().flatten());
        let (Some(monitor), Ok(size)) = (monitor, window.outer_size()) else {
            return;
        };
        let (origin, area) = (monitor.position(), monitor.size());
        let x = origin.x + (area.width as i32 - size.width as i32) / 2;
        let y = origin.y + (area.height as i32 / 3 - size.height as i32 / 2).max(0);
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }

    /// Oculta Zapdos entero: macOS devuelve el foco a la app anterior.
    fn hide(app: &AppHandle) {
        let _ = app.hide();
    }

    fn send(state: &Current, action: Action) {
        if let Some((cancel, tx)) = &*state.0.lock().unwrap() {
            if action == Action::Cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            let _ = tx.send(action);
        }
    }

    /// Enter: la acción primaria. La ventana se oculta antes de devolver el foco al destino.
    #[tauri::command]
    fn primary(app: AppHandle, state: tauri::State<Current>) {
        hide(&app);
        send(&state, Action::Primary);
    }

    /// Esc: cancela el stream o descarta el resultado sin tocar nada.
    #[tauri::command]
    fn cancel(app: AppHandle, state: tauri::State<Current>) {
        hide(&app);
        send(&state, Action::Cancel);
    }

    fn notify(app: &AppHandle, body: &str) {
        let _ = app
            .notification()
            .builder()
            .title("Zapdos")
            .body(body)
            .show();
    }
}

#[cfg(target_os = "macos")]
fn main() {
    app::run()
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("zapdos: solo macOS en esta entrega");
}
