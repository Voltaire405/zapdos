//! Spike: ⌃⌥U transforma la selección y la pega en su sitio.
//!
//! - `zapdos-spike`: Fase 0, pasa la selección a mayúsculas.
//! - `zapdos-spike <commands.toml> [id]`: ejecuta el comando `id` (o el primero) con su LLM
//!   y muestra los deltas en stderr. Pulsar ⌃⌥U otra vez durante el stream lo cancela.

#[cfg(target_os = "macos")]
fn main() {
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use zapdos_core::config::Config;
    use zapdos_core::llm::OpenAiCompat;
    use zapdos_core::ports::Permissions;
    use zapdos_core::spike::RESTORE_DELAY;
    use zapdos_platform::macos::{MacOs, run_event_loop};

    // Con ruta a commands.toml se ejecuta un comando; sin ella, la Fase 0 (mayúsculas).
    let mut args = std::env::args().skip(1);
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
        let provider = config.provider(command.provider.get_ref()).expect("validado al cargar");
        if provider.requires_key {
            // ponytail: las keys llegan con el keyring (ticket 07); hasta entonces solo proveedores locales.
            fail(format!(
                "el proveedor `{}` requiere key; el spike aún no las gestiona (usa requires_key = false)",
                provider.id.get_ref()
            ));
        }
        eprintln!(
            "zapdos-spike: comando `{}` con {} en {}",
            command.id.get_ref(),
            command.model,
            provider.base_url
        );
        let llm = OpenAiCompat::new(&provider.base_url, None);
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
    command: Option<&(zapdos_core::config::Command, zapdos_core::llm::OpenAiCompat)>,
    cancel: &std::sync::atomic::AtomicBool,
    restore_delay: std::time::Duration,
) {
    use std::io::Write;
    use zapdos_core::ports::Permissions;
    use zapdos_core::spike::{Outcome, Ports, run_command, run_uppercase};
    use zapdos_platform::macos::MacOs;

    if !MacOs.accessibility_trusted(false) {
        eprintln!("zapdos-spike: sin permiso de Accesibilidad");
    }
    let p = &MacOs;
    let ports = Ports {
        focus: p,
        selection: p,
        clipboard: p,
        keyboard: p,
    };
    let report = match command {
        None => run_uppercase(&ports, restore_delay),
        Some((command, llm)) => {
            let mut on_delta = |d: &str| {
                eprint!("{d}");
                let _ = std::io::stderr().flush();
            };
            let report = run_command(&ports, command, llm, cancel, restore_delay, &mut on_delta);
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

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("zapdos-spike: solo macOS en esta entrega");
}
