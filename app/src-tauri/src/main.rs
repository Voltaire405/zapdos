//! Zapdos: app residente. El atajo de un comando captura el destino, muestra la vista de
//! resultado con el stream y espera a Enter (acción primaria) o Esc (ADR-0001).
//! La Invocación vive en `zapdos-core`; aquí solo se conectan Tauri y los puertos de macOS.
//! El WebView solo recibe eventos `invocation://*`: ni keys ni HTTP.

#[cfg(target_os = "macos")]
mod app {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;
    use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, WindowEvent};
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
    use tauri_plugin_notification::NotificationExt;
    use zapdos_core::config::{Command, Config};
    use zapdos_core::live::Live;
    use zapdos_core::llm::{LlmProvider, connect};
    use zapdos_core::ports::{Destination, FocusTracker, Permissions};
    use zapdos_core::spike::{
        Action, FOCUS_POLL, FOCUS_TIMEOUT, Outcome, Ports, RESTORE_DELAY, Ui, invoke,
    };
    use zapdos_platform::macos::{MacOs, float_over_fullscreen};

    /// Variable de entorno con la ruta de `commands.toml` (pruebas); si no, `app_config_dir`.
    const CONFIG_ENV: &str = "ZAPDOS_CONFIG";

    pub fn run() {
        tauri::Builder::default()
            // Primero: una segunda instancia termina sin crear otro icono.
            .plugin(tauri_plugin_single_instance::init(|_, _, _| {
                eprintln!("zapdos: ya hay una instancia en marcha");
            }))
            .plugin(tauri_plugin_global_shortcut::Builder::new().build())
            .plugin(tauri_plugin_notification::init())
            .manage(Live::default())
            .invoke_handler(tauri::generate_handler![primary, cancel, menu])
            .setup(|app| {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                let window = app.get_webview_window("main").expect("ventana main");
                // SAFETY: `setup` corre en el hilo principal y la ventana existe.
                unsafe { float_over_fullscreen(window.ns_window()?) };
                // Clic fuera: se oculta sin cancelar; el resultado queda pendiente (ADR-0001).
                let blurred = window.clone();
                window.on_window_event(move |e| {
                    if let WindowEvent::Focused(false) = e
                        && blurred.is_visible().unwrap_or(false)
                    {
                        eprintln!("zapdos: ventana oculta al perder el foco");
                        let _ = blurred.hide();
                    }
                });
                let quit = MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?;
                TrayIconBuilder::new()
                    .icon(app.default_window_icon().expect("icono").clone())
                    .menu(&Menu::with_items(app, &[&quit])?)
                    .on_menu_event(|app, e| {
                        if e.id() == "quit" {
                            app.exit(0)
                        }
                    })
                    .build(app)?;
                if MacOs.accessibility_trusted(true) {
                    eprintln!("zapdos: permiso de Accesibilidad concedido");
                } else {
                    eprintln!("zapdos: falta el permiso de Accesibilidad");
                }
                register_commands(app.handle());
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

    /// Lee `commands.toml` y registra el atajo de cada comando. Un error se avisa y Zapdos
    /// sigue residente sin atajos.
    fn register_commands(app: &AppHandle) {
        let Some(path) = config_path(app) else {
            return notify(app, "No se encontró la carpeta de configuración");
        };
        let config = match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|src| Config::parse(&src).map_err(|e| e.to_string()))
        {
            Ok(config) => Arc::new(config),
            Err(e) => {
                eprintln!("zapdos: {}: {e}", path.display());
                return notify(app, &format!("commands.toml no válido: {e}"));
            }
        };
        eprintln!("zapdos: configuración {}", path.display());
        register_launcher(app, &config);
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

    /// El atajo del launcher reabre el resultado pendiente o en vuelo.
    // ponytail: solo reabre; ticket 10 abre aquí el launcher cuando `reopen` da `false`.
    fn register_launcher(app: &AppHandle, config: &Config) {
        let launcher = &config.launcher;
        let hotkey = launcher
            .hotkey_macos
            .as_deref()
            .or(launcher.hotkey.as_deref())
            .unwrap_or("Alt+Space");
        let registered = hotkey
            .parse::<Shortcut>()
            .map_err(|e| e.to_string())
            .and_then(|s| {
                app.global_shortcut()
                    .on_shortcut(s, |app, _, e| {
                        if e.state == ShortcutState::Pressed {
                            reopen(app);
                        }
                    })
                    .map_err(|e| e.to_string())
            });
        match registered {
            Ok(()) => eprintln!("zapdos: atajo {hotkey} → launcher"),
            Err(e) => eprintln!("zapdos: no se pudo registrar el launcher `{hotkey}`: {e}"),
        }
    }

    /// Reabre la vista de resultado si hay una Invocación pendiente o en vuelo; `false` si no.
    /// Captura antes de mostrar: Enter pegará en la app activa en este momento.
    pub fn reopen(app: &AppHandle) -> bool {
        let live = app.state::<Live>();
        if !live.is_live() {
            return false;
        }
        if let Some(d) = MacOs
            .capture()
            .filter(|d| d.pid != std::process::id() as i32)
        {
            live.send(Action::Retarget(d));
        }
        eprintln!("zapdos: resultado reabierto");
        // Sin `invocation://start`: la vista conserva el texto mientras está oculta.
        let window = app.get_webview_window("main").expect("ventana main");
        place_in_upper_third(&window);
        let _ = app.show();
        let _ = window.show();
        let _ = window.set_focus();
        true
    }

    /// La app activa es Zapdos.
    fn is_own(d: Option<Destination>) -> bool {
        d.is_some_and(|d| d.pid == std::process::id() as i32)
    }

    /// Arranca una Invocación en otro hilo: el guard del clipboard duerme y el stream
    /// bloquea, y el hilo principal debe seguir atendiendo la ventana. En vuelo, el atajo
    /// se ignora con aviso; con un resultado pendiente, lo descarta.
    fn start(app: &AppHandle, config: Arc<Config>, index: usize) {
        let Some(ticket) = app.state::<Live>().begin() else {
            eprintln!("zapdos: atajo ignorado: hay un stream en vuelo");
            return notify(app, "Ya hay una invocación en curso");
        };
        let app = app.clone();
        std::thread::spawn(move || {
            let live = app.state::<Live>();
            // La anterior termina de restaurar el clipboard antes de capturar.
            let _turn = live.turn();
            // Con la vista al frente, el destino es la app de debajo: se oculta y se espera.
            if is_own(MacOs.capture()) {
                hide(&app);
                let t = std::time::Instant::now();
                while is_own(MacOs.capture()) && t.elapsed() < FOCUS_TIMEOUT {
                    std::thread::sleep(FOCUS_POLL);
                }
            }
            run_invocation(
                &app,
                &config.commands[index],
                &config,
                ticket.cancel.clone(),
                ticket.streaming.clone(),
                ticket.actions,
            );
            live.end(ticket.id);
        });
    }

    fn run_invocation(
        app: &AppHandle,
        command: &Command,
        config: &Config,
        cancel: Arc<AtomicBool>,
        streaming: Arc<AtomicBool>,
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
            streaming,
            actions,
        };
        let ports = Ports {
            focus: &MacOs,
            selection: &MacOs,
            clipboard: &MacOs,
            keyboard: &MacOs,
        };
        let report = invoke(&ports, command, &*llm, &cancel, RESTORE_DELAY, &mut ui);
        eprintln!("zapdos: {report}");
        match &report.outcome {
            Outcome::NoInput => notify(app, "No hay texto seleccionado"),
            Outcome::Copied | Outcome::CopiedFocusLost => {
                notify(app, "Resultado copiado al portapapeles")
            }
            Outcome::InputCopied => notify(app, "Entrada copiada al portapapeles"),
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
        streaming: Arc<AtomicBool>,
        actions: mpsc::Receiver<Action>,
    }

    impl Ui for WindowUi {
        fn show(&mut self) {
            self.streaming.store(true, Ordering::Relaxed);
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
            // Ya no está en vuelo: un atajo de comando descarta este resultado pendiente.
            self.streaming.store(false, Ordering::Relaxed);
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

    /// Enter: la acción primaria. La ventana se oculta antes de devolver el foco al destino.
    #[tauri::command]
    fn primary(app: AppHandle, live: tauri::State<Live>) {
        hide(&app);
        live.send(Action::Primary);
    }

    /// Esc: cancela el stream o descarta el resultado sin tocar nada.
    #[tauri::command]
    fn cancel(app: AppHandle, live: tauri::State<Live>) {
        hide(&app);
        live.send(Action::Cancel);
    }

    /// Menú de acciones (⌘K). Retry deja la ventana abierta con el nuevo stream.
    #[tauri::command]
    fn menu(app: AppHandle, live: tauri::State<Live>, action: &str) -> Result<(), String> {
        let action = match action {
            "paste" => Action::Paste,
            "copy_response" => Action::CopyResponse,
            "copy_input" => Action::CopyInput,
            "retry" => Action::Retry,
            other => return Err(format!("acción desconocida: {other}")),
        };
        eprintln!("zapdos: menú {action:?}");
        if action != Action::Retry {
            hide(&app);
        }
        live.send(action);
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
}

#[cfg(target_os = "macos")]
fn main() {
    app::run()
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("zapdos: solo macOS en esta entrega");
}
