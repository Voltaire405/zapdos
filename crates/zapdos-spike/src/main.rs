//! Spike de la fase 0: ⌃⌥U pasa la selección a mayúsculas y la pega en su sitio.

#[cfg(target_os = "macos")]
fn main() {
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use zapdos_core::ports::Permissions;
    use zapdos_core::spike::{Ports, RESTORE_DELAY, run_uppercase};
    use zapdos_platform::macos::{MacOs, run_event_loop};

    if MacOs.accessibility_trusted(true) {
        eprintln!("zapdos-spike: permiso de Accesibilidad concedido");
    } else {
        eprintln!(
            "zapdos-spike: falta el permiso de Accesibilidad. Concédelo en Ajustes del Sistema → \
             Privacidad y seguridad → Accesibilidad; el atajo no funcionará hasta entonces."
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

    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.id != hotkey.id() || event.state != HotKeyState::Pressed {
            return;
        }
        if !MacOs.accessibility_trusted(false) {
            eprintln!("zapdos-spike: sin permiso de Accesibilidad");
        }
        let p = &MacOs;
        let report = run_uppercase(
            &Ports {
                focus: p,
                selection: p,
                clipboard: p,
                keyboard: p,
            },
            restore_delay,
        );
        eprintln!("zapdos-spike: {report}");
    }));

    eprintln!("zapdos-spike: residente; pulsa ⌃⌥U con texto seleccionado (Ctrl+C para salir)");
    run_event_loop();
    drop(manager);
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("zapdos-spike: solo macOS en esta entrega");
}
