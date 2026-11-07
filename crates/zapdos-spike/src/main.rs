//! Spike: ⌃⌥U transforma la selección y la pega en su sitio.
//!
//! - `zapdos-spike`: Fase 0, pasa la selección a mayúsculas.
//! - `zapdos-spike key <provider.id>`: guarda la API key en el llavero.
//! - `zapdos-spike <commands.toml> [id]`: ejecuta el comando `id` (o el primero) con su LLM
//!   y muestra los deltas en stderr. Pulsar ⌃⌥U otra vez durante el stream lo cancela.

#[cfg(target_os = "macos")]
fn main() {
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use zapdos_core::config::Config;
    use zapdos_core::invocation::RESTORE_DELAY;
    use zapdos_core::llm::connect;
    use zapdos_core::ports::Permissions;
    use zapdos_platform::macos::{MacOs, run_event_loop};

    // Con ruta a commands.toml se ejecuta un comando; sin ella, la Fase 0 (mayúsculas).
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("key") {
        save_key(args.nth(1));
    }
    let command = args.next().map(|path| {
        let fail = |msg: String| -> ! {
            eprintln!("zapdos-spike: {msg}");
            std::process::exit(2)
        };
        let src = std::fs::read_to_string(&path).unwrap_or_else(|e| fail(format!("{path}: {e}")));
        let mut config = Config::parse(&src).unwrap_or_else(|e| fail(e.to_string()));
        let id = args.next();
        let command = match &id {
            Some(id) => config.commands.iter().position(|c| c.id.get_ref() == id),
            None => (!config.commands.is_empty()).then_some(0),
        };
        let Some(i) = command else {
            fail(format!("no hay comando `{}`", id.unwrap_or_default()))
        };
        let command = config.commands.swap_remove(i);
        let provider = config
            .provider(command.provider.get_ref())
            .expect("validado al cargar");
        let id = provider.id.get_ref();
        // Solo «no existe» cuenta como falta de key; otro error (diálogo denegado…) se informa tal cual.
        let key = match provider.requires_key {
            false => None,
            true => match keyring::Entry::new("zapdos", id).and_then(|e| e.get_password()) {
                Ok(key) => Some(key),
                Err(keyring::Error::NoEntry) => None,
                Err(e) => fail(format!("no se pudo leer la key de `{id}` del llavero: {e}")),
            },
        };
        let llm = connect(provider, key)
            .unwrap_or_else(|e| fail(format!("{e}; guárdala con `zapdos-spike key {id}`")));
        eprintln!(
            "zapdos-spike: comando `{}` con {} en {}",
            command.id.get_ref(),
            command.model,
            provider.base_url()
        );
        (command, llm)
    });

    if MacOs.accessibility_trusted(true) {
        eprintln!("zapdos-spike: permiso de Accesibilidad concedido");
    } else {
        eprintln!(
            "zapdos-spike: falta el permiso de Accesibilidad. Concédelo en System Settings → \
             Privacy & Security → Accessibility; el atajo no funcionará hasta entonces."
        );
    }

    // Retardo de restauración del clipboard, ajustable para probar apps lentas.
    let restore_delay = std::env::var("ZAPDOS_RESTORE_DELAY_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(RESTORE_DELAY, std::time::Duration::from_millis);
    eprintln!("zapdos-spike: retardo de restauración {restore_delay:?}");

    // Sin Shift: con Shift el ⌘C simulado del respaldo sería ⌘⇧C (historia 5).
    let hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyU);
    // El manager debe crearse en el hilo principal y vivir mientras corre el bucle.
    let manager = GlobalHotKeyManager::new().expect("no se pudo crear el gestor de atajos");
    manager.register(hotkey).expect("no se pudo registrar ⌃⌥U");

    // La Invocación corre en otro hilo para que el atajo siga llegando: pulsarlo en vuelo cancela.
    let command = Arc::new(command);
    let running = Arc::new(AtomicBool::new(false));
    let cancel = Arc::new(AtomicBool::new(false));
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.id != hotkey.id() || event.state != HotKeyState::Pressed {
            return;
        }
        if running.swap(true, Ordering::SeqCst) {
            cancel.store(true, Ordering::SeqCst);
            eprintln!("zapdos-spike: cancelando…");
            return;
        }
        cancel.store(false, Ordering::SeqCst);
        let (command, running, cancel) = (command.clone(), running.clone(), cancel.clone());
        std::thread::spawn(move || {
            invoke(command.as_ref().as_ref(), &cancel, restore_delay);
            running.store(false, Ordering::SeqCst);
        });
    }));

    eprintln!("zapdos-spike: residente; pulsa ⌃⌥U con texto seleccionado (Ctrl+C para salir)");
    run_event_loop();
    drop(manager);
}

/// Una Invocación completa con su informe en stderr.
#[cfg(target_os = "macos")]
fn invoke(
    command: Option<&(
        zapdos_core::config::Command,
        Box<dyn zapdos_core::llm::LlmProvider + Send + Sync>,
    )>,
    cancel: &std::sync::atomic::AtomicBool,
    restore_delay: std::time::Duration,
) {
    use std::io::Write;
    use zapdos_core::invocation::{Outcome, Ports, StrategyCache};
    use zapdos_core::ports::Permissions;
    use zapdos_platform::macos::MacOs;

    if !MacOs.accessibility_trusted(false) {
        eprintln!("zapdos-spike: sin permiso de Accesibilidad");
    }
    static CACHE: StrategyCache = StrategyCache::new();
    let p = &MacOs;
    let ports = Ports {
        focus: p,
        selection: p,
        clipboard: p,
        keyboard: p,
        cache: &CACHE,
    };
    let report = match command {
        None => run_uppercase(&ports, restore_delay),
        Some((command, llm)) => {
            let mut on_delta = |d: &str| {
                eprint!("{d}");
                let _ = std::io::stderr().flush();
            };
            let report = run_command(
                &ports,
                command,
                &**llm,
                cancel,
                restore_delay,
                &mut on_delta,
            );
            // Tras los deltas, el informe empieza en su propia línea.
            eprintln!();
            report
        }
    };
    if report.outcome == Outcome::NoInput {
        eprintln!("zapdos-spike: No hay texto seleccionado");
    }
    eprintln!("zapdos-spike: {report}");
}

/// `zapdos-spike key <provider.id>`: lee la key de stdin sin eco y la guarda en el llavero
/// (service `zapdos`, account `<provider.id>`). La key nunca se imprime.
#[cfg(target_os = "macos")]
fn save_key(id: Option<String>) -> ! {
    use std::process::{Command, exit};
    let Some(id) = id else {
        eprintln!("uso: zapdos-spike key <provider.id>");
        exit(2)
    };
    eprint!("API key de `{id}` (no se muestra): ");
    // Sin eco solo si stdin es una terminal; con una tubería `stty` falla y da igual.
    let stty = |arg| Command::new("stty").arg(arg).status();
    let _ = stty("-echo");
    let mut key = String::new();
    let read = std::io::stdin().read_line(&mut key);
    let _ = stty("echo");
    eprintln!();
    let key = key.trim();
    if read.is_err() || key.is_empty() {
        eprintln!("zapdos-spike: no se leyó ninguna key");
        exit(2)
    }
    match keyring::Entry::new("zapdos", &id).and_then(|e| e.set_password(key)) {
        Ok(()) => eprintln!("zapdos-spike: key de `{id}` guardada en el llavero"),
        Err(e) => {
            eprintln!("zapdos-spike: no se pudo guardar la key: {e}");
            exit(1)
        }
    }
    exit(0)
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("zapdos-spike: solo macOS en esta entrega");
}

/// Fase 0: captura la selección y la reemplaza por su versión en mayúsculas. Tras pegar,
/// espera `restore_delay` y deja el clipboard como estaba.
#[cfg(target_os = "macos")]
fn run_uppercase(
    p: &zapdos_core::invocation::Ports,
    restore_delay: std::time::Duration,
) -> zapdos_core::invocation::Report {
    match zapdos_core::invocation::Launch::begin(p) {
        Ok(launch) => launch.replace_selection(|s| s.to_uppercase(), restore_delay),
        Err(report) => *report,
    }
}

/// La Invocación de un comando con pegado automático (sin vista de resultado). Sin entrada
/// no se llama al LLM; ante un error o si `cancel` se activa no se pega.
#[cfg(target_os = "macos")]
fn run_command(
    p: &zapdos_core::invocation::Ports,
    command: &zapdos_core::config::Command,
    llm: &dyn zapdos_core::llm::LlmProvider,
    cancel: &std::sync::atomic::AtomicBool,
    restore_delay: std::time::Duration,
    on_delta: &mut dyn FnMut(&str),
) -> zapdos_core::invocation::Report {
    use zapdos_core::invocation::{Action, Ui, invoke};
    struct AutoPaste<'a>(&'a mut dyn FnMut(&str));
    impl Ui for AutoPaste<'_> {
        fn show(&mut self) {}
        fn delta(&mut self, text: &str) {
            (self.0)(text)
        }
        fn decide(&mut self) -> Action {
            Action::Primary
        }
    }
    invoke(
        p,
        command,
        llm,
        cancel,
        restore_delay,
        &mut AutoPaste(on_delta),
    )
}
