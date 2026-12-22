//! La Invocación vive en `zapdos-core`; aquí solo se conectan Tauri y los puertos de macOS.
//! El WebView nunca recibe keys ni hace HTTP.

mod hotkey;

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

    mod chat;
    mod clipboard;
    mod editor;
    mod export;
    mod import;
    mod installation;
    mod launcher;
    mod models;
    mod notes;
    mod recorder;
    mod settings;
    mod shortcut;
    mod status_icon;
    mod updates;

    use crate::hotkey::{PressGate, Scope};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;
    use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, WindowEvent};
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
    use tauri_plugin_notification::NotificationExt;
    use zapdos_core::config::{Command, Config, ConfigError, ConfigHandle};
    use zapdos_core::in_flight::{InFlight, Ticket};
    use zapdos_core::invocation::{
        Action, FOCUS_POLL, FOCUS_TIMEOUT, Launch, Outcome, Report, Session, Ui,
    };
    use zapdos_core::llm::{ChatRequest, LlmProvider, Message, NO_KEY, anthropic, connect};
    use zapdos_core::log::{MAX_LOG_BYTES, RotatingLog};
    use zapdos_core::ports::{Destination, FocusTracker};
    use zapdos_platform::macos::{MacOs, float_over_fullscreen, into_panel, ports};

    /// Solo en depuración: ruta de `commands.toml` para las pruebas; en release, siempre
    /// `app_config_dir`.
    const CONFIG_ENV: &str = "ZAPDOS_CONFIG";
    const CONFIG_POLL: Duration = Duration::from_secs(1);
    /// Eventos para el icono de estado: `config://invalid` (mensaje con la línea) y
    /// `config://reloaded`.
    pub const CONFIG_INVALID: &str = "config://invalid";
    pub const CONFIG_RELOADED: &str = "config://reloaded";

    /// El aviso de un destino protegido (entrada segura o diálogo del sistema).
    pub const PROTECTED: &str = "Zapdos no actúa sobre diálogos protegidos";

    static LOG: OnceLock<RotatingLog> = OnceLock::new();

    pub fn run() {
        if !cfg!(debug_assertions) && !installation::check_location() {
            return;
        }
        let context = tauri::generate_context!();
        // Solo la primera llamada cuenta: en `tauri dev` el plugin firmaría las notificaciones
        // como Terminal, y se vería su icono en vez del de Zapdos.
        let _ = notify_rust::set_application(&context.config().identifier);
        tauri::Builder::default()
            // Primero: una segunda instancia termina sin crear otro icono.
            .plugin(tauri_plugin_single_instance::init(|app, argv, _| {
                if !debug_argv(app, &argv) {
                    eprintln!("zapdos: ya hay una instancia en marcha");
                }
            }))
            .plugin(tauri_plugin_global_shortcut::Builder::new().build())
            .plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(tauri_plugin_notification::init())
            .plugin(tauri_plugin_opener::init())
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                None,
            ))
            .on_window_event(|window, e| {
                if let WindowEvent::Focused(on) = e {
                    updates::activity(window.app_handle());
                    rescope(window.app_handle(), |s| s.focus(window.label(), *on));
                }
            })
            .manage(InFlight::default())
            .manage(launcher::Picking::default())
            .manage(chat::Store::default())
            .invoke_handler(tauri::generate_handler![
                primary,
                cancel,
                stop,
                menu,
                local_view,
                chat_send,
                chat_configure,
                chat::chat_state,
                launcher::search,
                launcher::application_icon,
                launcher::launch,
                launcher::close_launcher,
                launcher::leave_launcher,
                launcher::open_launcher,
                editor::editor_form,
                launcher::delete_command,
                launcher::discard_draft,
                editor::editor_state,
                editor::save_command,
                editor::leave_editor,
                recorder::check_hotkey,
                settings::open_settings,
                settings::settings_state,
                settings::save_key,
                settings::delete_key,
                settings::save_default_model,
                settings::save_default_effort,
                settings::save_settings,
                updates::update_state,
                updates::update_action,
                updates::update_dirty,
                settings::open_config,
                settings::open_accessibility,
                settings::open_key_page,
                settings::set_menu_bar_visible,
                settings::set_autostart,
                recorder::hotkeys,
                recorder::save_hotkey,
                recorder::record,
                recorder::open_keyboard_settings,
                notes::notes_open,
                notes::notes_create,
                notes::notes_save,
                notes::notes_list,
                notes::notes_trash,
                notes::notes_pin,
                notes::notes_delete,
                notes::notes_delete_all,
                notes::notes_restore,
                notes::notes_copy,
                notes::notes_export_pdf,
                notes::notes_settings,
                clipboard::clipboard_list,
                clipboard::clipboard_image,
                clipboard::clipboard_pin,
                clipboard::clipboard_delete,
                clipboard::clipboard_delete_all,
                clipboard::clipboard_open
            ])
            .setup(|app| {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                launcher::index_applications();
                if let Ok(dir) = app.path().app_log_dir() {
                    let _ = LOG.set(RotatingLog::new(dir.join("zapdos.log"), MAX_LOG_BYTES));
                }
                let window = app.get_webview_window("main").expect("ventana main");
                glass(&window, WINDOW_RADIUS);
                // SAFETY: `setup` corre en el hilo principal y la ventana existe.
                unsafe {
                    into_panel(window.ns_window()?);
                    float_over_fullscreen(window.ns_window()?);
                }
                // Clic fuera: se oculta sin cancelar; el resultado queda pendiente.
                let blurred = window.clone();
                window.on_window_event(move |e| {
                    if let WindowEvent::Focused(false) = e {
                        if blurred.is_visible().unwrap_or(false) {
                            eprintln!("zapdos: ventana oculta al perder el foco");
                            let _ = blurred.hide();
                            // El grabador del editor no recibe siempre el blur del DOM.
                            recorder::release(blurred.app_handle());
                        }
                        // Ya no es la clave: Notes puede volver sin recibir el ⌘V del pegado.
                        notes::main_hidden(blurred.app_handle());
                    }
                });
                status_icon::install(app.handle())?;
                settings::load(app.handle());
                updates::start(app.handle());
                status_icon::listen_config(app.handle()); // antes de la carga inicial
                models::load(app.handle()); // antes de la carga inicial
                watch_config(app.handle());
                models::start(app.handle());
                clipboard::watch(app.handle()); // tras `watch_config`: su carpeta va junto a commands.toml
                settings::watch_permission(app.handle()); // sin permiso: onboarding
                eprintln!("zapdos: residente");
                Ok(())
            })
            .run(context)
            .expect("no se pudo arrancar Zapdos");
    }

    /// Solo en depuración: una segunda instancia conduce la app por argv (e2e). `false` si
    /// no trae ninguna orden.
    /// - `--icono=<id>` pulsa ese ítem del menú del icono de estado.
    /// - `--settings=<orden>` conduce Ajustes (ver `settings::debug`).
    /// - `--hotkey=<launcher|id>:<atajo>` guarda un atajo como el grabador.
    /// - `--launcher=<id|close>` elige esa fila del launcher abierto, o lo cierra (como Esc);
    ///   cada `--arg=<nombre>=<valor>` rellena un campo de argumento.
    /// - `--editor=<new|id>:<json>` guarda un comando como ⌘Enter en el editor.
    /// - `--importar=<ruta>` importa ese JSON de Raycast sin panel ni diálogos; cada conflicto
    ///   se resuelve con `--conflicto=<reemplazar|ambos|omitir>` (por defecto, omitir).
    /// - `--exportar=<ruta>` exporta todos los comandos a esa ruta sin panel ni alertas;
    ///   con `--comando=<id>`, solo ese.
    /// - `--launcher-key=<tecla>` (`Enter`, `ArrowDown`, `Meta+,`…) llega al launcher como
    ///   del teclado: las teclas de System Events no alcanzan su campo.
    /// - `--editor-key=<tecla>` (`Meta+Enter`, `Escape`) llega igual al editor abierto, y
    ///   `--editor-set=<json>` cambia campos de su borrador como si se escribieran.
    fn debug_argv(app: &AppHandle, argv: &[String]) -> bool {
        if !cfg!(debug_assertions) {
            return false;
        }
        let flag = |name: &str| argv.iter().find_map(|a| a.strip_prefix(name));
        if let Some(id) = flag("--icono=") {
            let (app, id) = (app.clone(), id.to_string());
            let _ = app
                .clone()
                .run_on_main_thread(move || status_icon::on_menu(&app, &id));
        } else if let Some(order) = flag("--settings=") {
            settings::debug(app, order);
        } else if let Some((target, hotkey)) = flag("--hotkey=").and_then(|h| h.split_once(':')) {
            let (app, target, hotkey) = (app.clone(), target.to_string(), hotkey.to_string());
            std::thread::spawn(move || recorder::apply(&app, &target, &hotkey));
        } else if let Some(order) = flag("--editor=") {
            editor::debug(app, order);
        } else if let Some(path) = flag("--importar=") {
            use zapdos_core::config::raycast::Decision;
            let decision = match flag("--conflicto=") {
                Some("reemplazar") => Decision::Replace,
                Some("ambos") => Decision::KeepBoth,
                _ => Decision::Skip,
            };
            let path = path.into();
            import::run(app, Some(import::Scripted { path, decision }));
        } else if let Some(path) = flag("--exportar=") {
            let id = flag("--comando=").map(str::to_string);
            export::run(app, id, Some(path.into()));
        } else if let Some(key) = flag("--launcher-key=") {
            let _ = app.emit_to("main", "debug://launcher-key", key);
        } else if let Some(key) = flag("--editor-key=") {
            let _ = app.emit_to("main", "debug://editor-key", key);
        } else if let Some(patch) = flag("--editor-set=") {
            let _ = app.emit_to("main", "debug://editor-set", patch);
        } else if let Some(id) = flag("--launcher=") {
            match id {
                "close" => launcher::close_launcher(app.clone(), app.state()),
                id => {
                    let arguments = (argv.iter())
                        .filter_map(|a| a.strip_prefix("--arg=")?.split_once('='))
                        .map(|(k, v)| (k.to_string(), v.to_string()))
                        .collect();
                    launcher::launch(
                        app.state(),
                        zapdos_core::launcher::Choice::Run {
                            id: id.to_string(),
                            arguments,
                            source: flag("--source=").map(String::from),
                        },
                    )
                }
            }
        } else {
            return false;
        }
        true
    }

    fn config_path(app: &AppHandle) -> Option<PathBuf> {
        match zapdos_core::debug_env(CONFIG_ENV) {
            Some(path) => Some(path.into()),
            None => Some(app.path().app_config_dir().ok()?.join("commands.toml")),
        }
    }

    /// Pide una recarga al hilo del watcher (el menú «Recargar configuración»): el hilo
    /// principal nunca lee el archivo ni registra atajos esperándose a sí mismo.
    struct ReloadRequest(mpsc::Sender<()>);

    pub fn request_reload(app: &AppHandle) {
        if let Some(r) = app.try_state::<ReloadRequest>() {
            let _ = r.0.send(());
        }
    }

    /// La última configuración válida, si hay carpeta de configuración.
    pub fn current_config(app: &AppHandle) -> Option<Arc<Config>> {
        app.try_state::<ConfigHandle>()?.current()
    }

    pub fn edit_config(
        app: &AppHandle,
        edit: impl FnOnce(&str) -> Result<String, String>,
    ) -> Result<Option<Arc<Config>>, String> {
        let written = app
            .try_state::<ConfigHandle>()
            .ok_or("No se encontró commands.toml")?
            .edit(edit)?;
        if let Some(config) = &written {
            applied(app, config);
        }
        Ok(written)
    }

    fn watch_config(app: &AppHandle) {
        let Some(path) = config_path(app) else {
            return notify(app, "No se encontró la carpeta de configuración");
        };
        eprintln!("zapdos: configuración {}", path.display());
        // Sin archivo no hay atajos ni Ajustes que valgan: se crea uno válido.
        let dev = cfg!(debug_assertions) && app.config().identifier == "com.voltaire405.zapdos.dev";
        if let Err(e) = zapdos_core::config::seed_with_profile(&path, dev) {
            eprintln!("zapdos: no se pudo crear commands.toml: {e}");
        }
        app.manage(ConfigHandle::new(path));
        let (tx, requests) = mpsc::channel();
        app.manage(ReloadRequest(tx));
        let app = app.clone();
        // ponytail: sondeo del contenido cada segundo en vez de FSEvents; basta para un
        // archivo pequeño editado a mano.
        std::thread::spawn(move || {
            loop {
                reload(&app);
                let _ = requests.recv_timeout(CONFIG_POLL);
            }
        });
    }

    fn reload(app: &AppHandle) {
        let config = app.state::<ConfigHandle>();
        reloaded(app, &config, config.reload());
    }

    /// El Registro de modelos cambió: commands.toml vale otra cosa sin haber cambiado.
    fn revalidate_config(app: &AppHandle) {
        if let Some(config) = app.try_state::<ConfigHandle>() {
            reloaded(app, &config, config.revalidate());
        }
    }

    fn reloaded(
        app: &AppHandle,
        config: &ConfigHandle,
        read: Result<Option<Arc<Config>>, ConfigError>,
    ) {
        match read {
            Ok(None) => {}
            Ok(Some(c)) => applied(app, &c),
            Err(e) => {
                let kept = if config.current().is_some() {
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

    pub fn applied(app: &AppHandle, config: &Arc<Config>) {
        status_icon::loaded(app, config);
        rearm_shortcuts(app);
        chat::emit(app); // un chat sin tocar muestra los predeterminados
        eprintln!("zapdos: configuración cargada");
        let _ = app.emit(CONFIG_RELOADED, ());
    }

    /// Saliendo: ningún atajo vuelve a registrarse.
    pub static QUITTING: AtomicBool = AtomicBool::new(false);

    /// El plugin despacha al hilo principal: no se llama con ningún lock de config tomado.
    pub fn rearm_shortcuts(app: &AppHandle) {
        let _ = app.global_shortcut().unregister_all();
        if QUITTING.load(Ordering::Relaxed) || status_icon::paused(app) || recorder::recording() {
            return;
        }
        if let Some(config) = current_config(app) {
            register_commands(app, config);
        }
    }

    static GATE: PressGate = PressGate::new();
    static SCOPE: Mutex<Scope> = Mutex::new(Scope::new());

    pub fn shadowed(shortcut: &Shortcut) -> bool {
        SCOPE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .shadows(shortcut)
    }

    /// Rearma solo si cambia qué globales ceden: el foco cambia a menudo y casi nunca choca.
    fn rescope(app: &AppHandle, change: impl FnOnce(&mut Scope)) {
        let globals = current_config(app).map_or_else(Vec::new, |c| recorder::global_shortcuts(&c));
        let yielding = |s: &Scope| {
            globals
                .iter()
                .filter(|g| s.shadows(g))
                .map(Shortcut::id)
                .collect::<Vec<_>>()
        };
        let mut scope = SCOPE.lock().unwrap_or_else(|e| e.into_inner());
        let before = yielding(&scope);
        change(&mut scope);
        let changed = yielding(&scope) != before;
        drop(scope);
        if changed {
            // Fuera del hilo principal, que el plugin de atajos necesita libre.
            let app = app.clone();
            std::thread::spawn(move || rearm_shortcuts(&app));
        }
    }

    /// La vista que muestra la ventana que llama: `launcher`, `chat`, `clipboard` o `editor`.
    #[tauri::command]
    async fn local_view(app: AppHandle, window: tauri::Window, view: String) {
        rescope(&app, |s| s.show(window.label(), &view));
    }

    pub fn on_press(
        app: &AppHandle,
        shortcut: Shortcut,
        on_press: impl Fn(&AppHandle) + Send + Sync + 'static,
    ) -> Result<(), tauri_plugin_global_shortcut::Error> {
        app.global_shortcut()
            .on_shortcut(shortcut, move |app, _, e| {
                if GATE.pass(e.id, e.state) {
                    on_press(app);
                }
            })
    }

    /// El log `atajo <hotkey> → <owner>` lo leen los e2e.
    pub fn bind(
        app: &AppHandle,
        hotkey: &str,
        owner: &str,
        on_press_fn: impl Fn(&AppHandle) + Send + Sync + 'static,
    ) {
        let registered = match hotkey.parse::<Shortcut>() {
            Ok(s) if shadowed(&s) => {
                return eprintln!("zapdos: atajo {hotkey} de {owner} cede a la vista con foco");
            }
            Ok(s) => on_press(app, s, on_press_fn).map_err(|e| e.to_string()),
            Err(e) => Err(format!("no válido: {e}")),
        };
        match registered {
            Ok(()) => eprintln!("zapdos: atajo {hotkey} → {owner}"),
            Err(e) => eprintln!("zapdos: no se pudo registrar `{hotkey}` de `{owner}`: {e}"),
        }
    }

    fn register_commands(app: &AppHandle, config: Arc<Config>) {
        GATE.reset();
        launcher::register(app, config.clone());
        if let Some(hotkey) = &config.notes.hotkey {
            bind(app, hotkey, "notes", notes::toggle);
        }
        if let Some(hotkey) = &config.clipboard.hotkey {
            bind(app, hotkey, "clipboard", clipboard::toggle);
        }
        for (i, command) in config.commands.iter().enumerate() {
            if let Some(hotkey) = &command.hotkey {
                let config = config.clone();
                bind(app, hotkey, command.id.get_ref(), move |app| {
                    start(app, config.clone(), i)
                });
            }
        }
        recorder::audit(app, &config);
    }

    /// Captura antes de mostrar: Enter pegará en la app activa en este momento.
    fn reopen(app: &AppHandle) -> bool {
        let in_flight = app.state::<InFlight>();
        if !in_flight.is_live() {
            return false;
        }
        let frontmost = || MacOs.capture().filter(|d| !is_own(d));
        if let Some(d) = zapdos_platform::macos::key_panel().or_else(frontmost) {
            chat::set_target(app, d.name.clone());
            in_flight.send(Action::Retarget(d));
        }
        BACK_TO_LAUNCHER.store(true, Ordering::Relaxed);
        eprintln!("zapdos: resultado reabierto");
        // Sin `invocation://start`: la vista conserva el texto mientras está oculta.
        present(&app.get_webview_window("main").expect("ventana main"));
        true
    }

    /// Esc vuelve al launcher en vez de ocultar la ventana: la vista se reabrió sobre el
    /// pendiente o el chat viene del launcher.
    pub static BACK_TO_LAUNCHER: AtomicBool = AtomicBool::new(false);

    /// `report` pidió volver al launcher con un aviso al terminar la Invocación en curso.
    static REOPEN_LAUNCHER: AtomicBool = AtomicBool::new(false);

    fn is_own(d: &Destination) -> bool {
        d.pid == std::process::id() as i32
    }

    /// Con una ventana de Zapdos al frente (los paneles no activan la app), el destino es la
    /// app de debajo.
    fn yield_focus(app: &AppHandle) {
        let zapdos_active = || MacOs.capture().is_some_and(|d| is_own(&d));
        if zapdos_active() {
            // Antes que `app.hide()`: oculta con la app, Ajustes no consta visible para
            // `present`, reaparece con ella y se queda el ⌘C del destino.
            settings::hide_settings(app);
            let _ = app.hide();
            let t = std::time::Instant::now();
            while zapdos_active() && t.elapsed() < FOCUS_TIMEOUT {
                std::thread::sleep(FOCUS_POLL);
            }
        }
    }

    /// Arranca una Invocación (atajo de comando o launcher) en otro hilo: el guard del
    /// clipboard duerme y el stream bloquea, y el hilo principal debe seguir atendiendo la
    /// ventana. En vuelo, el atajo se ignora con aviso; con un resultado pendiente, lo descarta.
    pub fn spawn_invocation(
        app: &AppHandle,
        run: impl FnOnce(&AppHandle, Ticket) + Send + 'static,
    ) -> bool {
        let Some(ticket) = app.state::<InFlight>().begin() else {
            eprintln!("zapdos: atajo ignorado: hay un stream en vuelo");
            notify(app, "Ya hay una invocación en curso");
            return false;
        };
        BACK_TO_LAUNCHER.store(false, Ordering::Relaxed);
        // Los cambios sin guardar del editor abierto quedan como Borrador, antes de que la
        // Invocación lea los Borradores.
        if launcher::EDITING.swap(false, Ordering::Relaxed) {
            editor::keep_open_form(app);
        }
        let app = app.clone();
        std::thread::spawn(move || {
            let in_flight = app.state::<InFlight>();
            // La anterior termina de restaurar el clipboard antes de capturar.
            let _turn = in_flight.turn();
            yield_focus(&app);
            let id = ticket.id;
            run(&app, ticket);
            in_flight.end(id);
            status_icon::update(&app, |m| m.stream_finished());
            // Ya sin Invocación en vuelo: el launcher puede abrirse con el aviso de `report`.
            if REOPEN_LAUNCHER.swap(false, Ordering::Relaxed) {
                launcher::open(&app);
            }
        });
        true
    }

    fn start(app: &AppHandle, config: Arc<Config>, index: usize) {
        let command = &config.commands[index];
        let (id, title) = (command.id.get_ref().clone(), command.title.clone());
        if !command.arguments().is_empty() {
            launcher::start(app, config, std::time::Instant::now(), Some(id));
            return;
        }
        let config = config.clone();
        if spawn_invocation(app, move |app, ticket| {
            run_invocation(app, &config.commands[index], ticket)
        }) {
            status_icon::update(app, |m| m.push_recent(&id, &title));
        }
    }

    fn run_invocation(app: &AppHandle, command: &Command, ticket: Ticket) {
        let window = app.get_webview_window("main").expect("ventana main");
        // Se captura antes de leer la key: el diálogo del llavero nunca es el destino. Solo
        // se lee lo que piden los marcadores del comando.
        let ports = ports();
        let launch = match Launch::begin_command(&ports, command) {
            Ok(launch) => launch,
            Err(r) => return report(app, &command.title, &r),
        };
        match run_launch(app, &window, command, launch, Default::default(), ticket) {
            Ok(r) => report(app, &command.title, &r),
            Err(e) => notify(app, &e), // `launch` ya se soltó: el clipboard está restaurado
        }
    }

    /// `Err` (ya en el log): no se pudo conectar y `launch` se suelta.
    fn run_launch(
        app: &AppHandle,
        window: &WebviewWindow,
        command: &Command,
        launch: Launch,
        arguments: HashMap<String, String>,
        ticket: Ticket,
    ) -> Result<Report, String> {
        let llm = llm_for(app, command.registry_model().provider)
            .inspect_err(|e| eprintln!("zapdos: {e}"))?;
        chat::start(app, command);
        chat::set_target(app, launch.destination().name.clone());
        let mut ui = WindowUi::new(
            app,
            window,
            &command.title,
            ticket.streaming,
            ticket.stop,
            ticket.actions,
        );
        let delay = settings::get(app).restore_delay();
        Ok(launch.run(command, arguments, &*llm, &ticket.cancel, delay, &mut ui))
    }

    /// No llegó a ser una conversación: la píldora del launcher, que se reabre cuando termina
    /// la Invocación (`spawn_invocation`).
    fn not_run(title: &str, why: String) {
        launcher::notice(false, format!("No se pudo ejecutar {title}"), Some(why));
        REOPEN_LAUNCHER.store(true, Ordering::Relaxed);
    }

    fn report(app: &AppHandle, title: &str, report: &Report) {
        eprintln!("zapdos: {report}");
        match &report.outcome {
            Outcome::Empty(marker) => not_run(title, marker.empty_message()),
            Outcome::ModelUnavailable(message) => not_run(title, message.clone()),
            Outcome::Protected => notify(app, PROTECTED),
            Outcome::Copied | Outcome::CopiedFocusLost | Outcome::CopiedModifiersHeld => {
                notify(app, "Resultado copiado al portapapeles")
            }
            Outcome::InputCopied => notify(app, "Entrada copiada al portapapeles"),
            // La vista sigue abierta con el error hasta Esc; sin key, Enter abre Ajustes.
            Outcome::LlmFailed(e) => chat::error(app, e),
            Outcome::ClipboardWriteFailed | Outcome::PasteFailed => {
                notify(app, "No se pudo pegar el resultado")
            }
            _ => {}
        }
    }

    /// Los timeouts son los de Ajustes en este momento. Sin key, un proveedor que falla con
    /// `NO_KEY` sin tocar la red: la vista de resultado muestra el aviso y Enter abre Ajustes.
    fn llm_for(
        app: &AppHandle,
        provider: &str,
    ) -> Result<Box<dyn LlmProvider + Send + Sync>, String> {
        match zapdos_platform::keychain::read_key(provider)? {
            Some(key) => connect(
                &anthropic::base_url(),
                Some(key),
                settings::get(app).timeouts(),
            ),
            None => Ok(Box::new(NoKey)),
        }
    }

    struct NoKey;

    impl LlmProvider for NoKey {
        fn stream(
            &self,
            _: &ChatRequest,
            _: &AtomicBool,
            _: &mut dyn FnMut(&str),
        ) -> Result<String, String> {
            Err(NO_KEY.into())
        }
    }

    struct WindowUi {
        app: AppHandle,
        window: WebviewWindow,
        title: String,
        streaming: Arc<AtomicBool>,
        stop: Arc<AtomicBool>,
        actions: mpsc::Receiver<Action>,
        /// `invocation://start` (cambiar a la vista de chat) solo con el primer stream.
        started: bool,
    }

    impl WindowUi {
        fn new(
            app: &AppHandle,
            window: &WebviewWindow,
            title: &str,
            streaming: Arc<AtomicBool>,
            stop: Arc<AtomicBool>,
            actions: mpsc::Receiver<Action>,
        ) -> Self {
            WindowUi {
                app: app.clone(),
                window: window.clone(),
                title: title.into(),
                streaming,
                stop,
                actions,
                started: false,
            }
        }
    }

    impl Ui for WindowUi {
        fn show(&mut self) {
            self.streaming.store(true, Ordering::Relaxed);
            let title = self.title.clone();
            status_icon::update(&self.app, move |m| m.stream_started(&title));
            if !self.started {
                self.started = true;
                let _ = self.window.emit("invocation://start", &self.title);
                present(&self.window);
            }
        }

        fn delta(&mut self, text: &str) {
            chat::push_delta(&self.app, text);
            let _ = self.window.emit("invocation://delta", text);
        }

        fn decide(&mut self) -> Action {
            // Ya no está en vuelo: un atajo de comando descarta este resultado pendiente.
            self.streaming.store(false, Ordering::Relaxed);
            status_icon::update(&self.app, |m| m.stream_finished());
            eprintln!("zapdos: resultado listo");
            // Los comandos `primary`/`cancel` ya ocultaron la ventana.
            self.actions.recv().unwrap_or(Action::Cancel)
        }

        fn yield_keyboard(&mut self) -> bool {
            launcher::yield_keyboard(&self.window)
        }

        fn messages(&mut self, messages: &[Message]) {
            chat::set_messages(&self.app, messages);
        }

        fn error(&mut self, message: &str) {
            eprintln!("zapdos: turno de chat fallido");
            chat::error(&self.app, message);
        }

        fn input(&mut self, input: &str) {
            chat::set_input(&self.app, input);
        }

        fn stop(&self) -> Option<Arc<AtomicBool>> {
            Some(self.stop.clone())
        }

        fn stopped(&mut self) {
            chat::stopped(&self.app);
        }
    }

    /// Espera a lo que escriba el usuario.
    pub fn run_chat(
        app: &AppHandle,
        window: &WebviewWindow,
        launch: Launch,
        ticket: Ticket,
    ) -> Result<Report, String> {
        let resume = chat::resume(app);
        chat::set_target(app, launch.destination().name.clone());
        let model = resume.model;
        let llm = llm_for(app, model.provider).inspect_err(|e| eprintln!("zapdos: {e}"))?;
        let mut ui = WindowUi::new(
            app,
            window,
            "Chat",
            ticket.streaming,
            ticket.stop,
            ticket.actions,
        );
        let session = Session {
            model: model.id,
            effort: &resume.effort,
            strip_code_fence: false,
            output: resume.output,
            registry: zapdos_core::models::current,
        };
        let delay = settings::get(app).restore_delay();
        Ok(launch.chat(
            &session,
            resume.history,
            resume.input,
            &*llm,
            &ticket.cancel,
            delay,
            &mut ui,
        ))
    }

    /// Radio concéntrico con la píldora del pie: 17 (mitad de sus 34 px) + 10 de margen al borde.
    /// Debe igualar `--radius` en style.css.
    const WINDOW_RADIUS: f64 = 27.0;

    /// El fondo de vidrio de una ventana: Liquid Glass de macOS 26+ (el de Siri, que deja ver el
    /// escritorio con su color) y, si no lo hay, el material HUD activo de antes (Zapdos nunca es
    /// la app activa y el inactivo es plano). En el hilo principal.
    pub fn glass(window: &WebviewWindow, radius: f64) {
        use window_vibrancy::{LiquidGlassOptions, NSGlassEffectViewStyle, apply_liquid_glass};
        // El vidrio sigue la apariencia de la ventana: con macOS en modo claro sería blanquecino
        // bajo una UI oscura (tema grafito).
        let _ = window.set_theme(Some(tauri::Theme::Dark));
        // La sombra nativa sigue el rectángulo de la ventana y asoma negra fuera de las esquinas
        // redondas del vidrio.
        let _ = window.set_shadow(false);
        let options = LiquidGlassOptions::new(NSGlassEffectViewStyle::Regular).radius(radius);
        if let Err(e) = apply_liquid_glass(window, options) {
            eprintln!("zapdos: sin Liquid Glass ({e:?}); material HUD");
            use tauri::window::{Effect, EffectState, EffectsBuilder};
            let hud = EffectsBuilder::new()
                .effect(Effect::HudWindow)
                .state(EffectState::Active)
                .radius(radius) // sin él, el material tiene esquinas vivas
                .build();
            let _ = window.set_effects(hud);
        }
        if let Ok(ns_window) = window.ns_window() {
            // SAFETY: hilo principal (lo exige la firma) y ventana viva.
            unsafe { zapdos_platform::macos::round_content(ns_window, radius) };
        }
    }

    /// Se convierte en panel antes de mostrarse, para recibir el teclado sin activar Zapdos.
    /// Esc o ⌘W solo la ocultan. En el hilo principal.
    pub fn floating_panel(
        app: &AppHandle,
        label: &str,
        url: &str,
        configure: impl FnOnce(
            tauri::WebviewWindowBuilder<'_, tauri::Wry, AppHandle>,
        ) -> tauri::WebviewWindowBuilder<'_, tauri::Wry, AppHandle>,
    ) -> tauri::Result<WebviewWindow> {
        let builder =
            tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::App(url.into()))
                .transparent(true)
                .decorations(false)
                .always_on_top(true)
                .visible(false)
                .focused(false);
        let window = configure(builder).build()?;
        glass(&window, WINDOW_RADIUS);
        // SAFETY: hilo principal (lo exige la firma) y ventana recién creada.
        unsafe { into_panel(window.ns_window()?) };
        let hidden = window.clone();
        window.on_window_event(move |e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = hidden.hide();
            }
        });
        Ok(window)
    }

    /// `true` si estaba visible.
    pub fn hide_if_visible(app: &AppHandle, label: &str) -> bool {
        let Some(w) = app
            .get_webview_window(label)
            .filter(|w| w.is_visible().unwrap_or(false))
        else {
            return false;
        };
        let _ = w.hide();
        true
    }

    /// Como ventana clave sin activar Zapdos: sin `app.show()` ni `set_focus()`, que piden
    /// activar la app.
    pub fn present(window: &WebviewWindow) {
        let main = window.label() == "main";
        if main {
            // Un panel a la vez: al ocultarse la main, AppKit daría la ventana clave a Ajustes
            // y el ⌘C o ⌘V simulado iría a Ajustes en vez de al destino.
            settings::hide_settings(window.app_handle());
            // Ya visible (del launcher al chat), la main tiene el teclado y Notes, aunque sea
            // el destino, no: apartarla solo se decide al mostrarse.
            if !window.is_visible().unwrap_or(false) {
                notes::park(window.app_handle());
            }
            place_in_upper_third(window);
        }
        let _ = window.show();
        if cfg!(debug_assertions) {
            let name = match window.label() {
                "main" => "ventana",
                "settings" => "ajustes", // lo lee e2e-fase2
                other => other,
            };
            let active = MacOs.capture().is_some_and(|d| is_own(&d));
            let key = window.is_focused().unwrap_or(false);
            eprintln!("zapdos: {name} key={key} app_activa={active}");
        }
    }

    /// Centrada en horizontal y, en vertical, con su centro un 10 % del alto por debajo del tercio
    /// superior del monitor del cursor (al 43 %).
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
        let center = area.height as i32 / 3 + area.height as i32 / 10;
        let y = origin.y + (center - size.height as i32 / 2).max(0);
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }

    /// Oculta el panel: el teclado vuelve solo a la app de origen, que nunca dejó el frente.
    fn hide(app: &AppHandle) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
            eprintln!("zapdos: ventana oculta");
        }
    }

    /// La ventana se oculta antes de devolver el foco al destino.
    #[tauri::command]
    fn primary(app: AppHandle, in_flight: tauri::State<InFlight>) {
        hide(&app);
        in_flight.send(Action::Primary);
    }

    /// Cancela el stream o descarta el resultado sin tocar nada; el chat se conserva.
    #[tauri::command]
    fn cancel(app: AppHandle, in_flight: tauri::State<InFlight>) {
        let back = BACK_TO_LAUNCHER.swap(false, Ordering::Relaxed);
        if !back {
            hide(&app);
        }
        in_flight.send(Action::Cancel);
        if back {
            launcher::open(&app);
        }
    }

    /// Corta la respuesta en curso sin ocultar la ventana: lo recibido queda como respuesta.
    #[tauri::command]
    fn stop(in_flight: tauri::State<InFlight>) {
        in_flight.stop();
    }

    #[tauri::command]
    fn chat_send(
        app: AppHandle,
        in_flight: tauri::State<InFlight>,
        text: String,
    ) -> Result<(), String> {
        // Los predeterminados pudieron cambiar con el chat ya abierto y sin mensajes.
        let (model, effort) = chat::pin(&app);
        in_flight.send(Action::Configure { model, effort });
        match in_flight.send(Action::Send(text)) {
            true => Ok(()),
            false => Err("Ya no hay un chat activo: Esc y Tab para retomarlo".into()),
        }
    }

    #[tauri::command]
    fn chat_configure(
        app: AppHandle,
        in_flight: tauri::State<InFlight>,
        model: String,
        effort: Option<String>,
    ) -> Result<(), String> {
        chat::configure(&app, &model, effort)?;
        let (model, effort) = chat::pin(&app);
        in_flight.send(Action::Configure { model, effort });
        Ok(())
    }

    #[tauri::command]
    fn menu(app: AppHandle, in_flight: tauri::State<InFlight>, action: &str) -> Result<(), String> {
        let action = match action {
            "paste" => Action::Paste,
            "copy_response" => Action::CopyResponse,
            "copy_input" => Action::CopyInput,
            "retry" => Action::Retry,
            "new_chat" => Action::NewChat,
            other => return Err(format!("acción desconocida: {other}")),
        };
        eprintln!("zapdos: menú {action:?}");
        if !matches!(action, Action::Retry | Action::NewChat) {
            hide(&app);
        }
        in_flight.send(action);
        Ok(())
    }

    fn notify(app: &AppHandle, body: &str) {
        let _ = app
            .notification()
            .builder()
            .title("Zapdos")
            .body(body)
            .show();
    }

    /// Desde cualquier hilo.
    fn show(app: &AppHandle, message: &'static str, info: String) {
        on_main(app, move || {
            zapdos_platform::dialogs::alert(message, &info, &["Aceptar"], None)
        });
    }

    /// Ejecuta `f` en el hilo principal y espera su resultado.
    fn on_main<T: Send + 'static>(
        app: &AppHandle,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        let (tx, rx) = mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = tx.send(f());
        })
        .ok()?;
        rx.recv().ok()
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
