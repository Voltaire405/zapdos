//! Adapters de macOS: NSWorkspace, AX, CGEvent y NSPasteboard.

use std::ptr::NonNull;
use std::thread;
use std::time::{Duration, Instant};

use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSApplicationActivationOptions, NSPasteboard, NSPasteboardItem, NSPasteboardTypeString,
    NSPasteboardWriting, NSRunningApplication, NSWorkspace,
};
use objc2_application_services::{
    AXError, AXIsProcessTrustedWithOptions, AXUIElement, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
};
use objc2_foundation::{NSArray, NSData, NSString};
use zapdos_core::invocation::{Ports, StrategyCache};
use zapdos_core::ports::*;

/// Implementa todos los puertos del spike sobre las APIs de macOS.
pub struct MacOs;

/// Los puertos de una Invocación en macOS, con la caché de estrategia de la sesión.
pub fn ports() -> Ports<'static> {
    static CACHE: StrategyCache = StrategyCache::new();
    Ports {
        focus: &MacOs,
        selection: &MacOs,
        clipboard: &MacOs,
        keyboard: &MacOs,
        cache: &CACHE,
    }
}

impl FocusTracker for MacOs {
    fn capture(&self) -> Option<Destination> {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        Some(Destination {
            bundle_id: app.bundleIdentifier().map(|s| s.to_string()),
            pid: app.processIdentifier(),
            name: app.localizedName().map(|s| s.to_string()),
        })
    }

    fn secure_input(&self) -> bool {
        #[link(name = "Carbon", kind = "framework")]
        unsafe extern "C" {
            // `Boolean` de MacTypes: `unsigned char`.
            fn IsSecureEventInputEnabled() -> u8;
        }
        // SAFETY: sin argumentos ni estado; solo consulta el modo de entrada segura.
        unsafe { IsSecureEventInputEnabled() != 0 }
    }

    fn restore(&self, destination: &Destination) -> bool {
        // El panel no activante deja el destino al frente: esto solo confirma (ADR-0001).
        NSRunningApplication::runningApplicationWithProcessIdentifier(destination.pid)
            .is_some_and(|app| app.activateWithOptions(NSApplicationActivationOptions::empty()))
    }
}

/// Nombre visible de la app del destino («TextEdit», «Code»); la franja del launcher.
pub fn app_name(destination: &Destination) -> Option<String> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(destination.pid)?
        .localizedName()
        .map(|s| s.to_string())
}

/// Lee un atributo AX; `None` si falla o no existe.
fn ax_attribute(element: &AXUIElement, name: &'static str) -> Option<CFRetained<CFType>> {
    let mut value: *const CFType = std::ptr::null();
    // SAFETY: `value` es un puntero válido; si la llamada tiene éxito nos cede una referencia (+1).
    let err = unsafe {
        element.copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut value))
    };
    if err != AXError::Success {
        return None;
    }
    NonNull::new(value as *mut CFType).map(|p| unsafe { CFRetained::from_raw(p) })
}

impl SelectionReader for MacOs {
    fn read(&self, destination: &Destination) -> Option<String> {
        // Desde la app del destino es más fiable que desde el elemento system-wide.
        let app = unsafe { AXUIElement::new_application(destination.pid) };
        let focused = ax_attribute(&app, "AXFocusedUIElement")?
            .downcast::<AXUIElement>()
            .ok()?;
        let text = ax_attribute(&focused, "AXSelectedText")?
            .downcast::<CFString>()
            .ok()?;
        Some(text.to_string())
    }
}

impl ClipboardStore for MacOs {
    fn read_text(&self) -> Option<String> {
        let pb = NSPasteboard::generalPasteboard();
        unsafe { pb.stringForType(NSPasteboardTypeString) }.map(|s| s.to_string())
    }

    fn write_text(&self, text: &str) -> bool {
        // Marca transitoria (nspasteboard.org): Maccy y compañía no registran esta escritura.
        self.copy_text(text)
            && NSPasteboard::generalPasteboard()
                .setData_forType(Some(&NSData::new()), &NSString::from_str(TRANSIENT_TYPE))
    }

    fn copy_text(&self, text: &str) -> bool {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        unsafe { pb.setString_forType(&NSString::from_str(text), NSPasteboardTypeString) }
    }

    fn snapshot(&self) -> ClipboardSnapshot {
        let pb = NSPasteboard::generalPasteboard();
        let Some(items) = pb.pasteboardItems() else {
            return vec![];
        };
        items
            .iter()
            .map(|item| {
                item.types()
                    .iter()
                    .filter_map(|t| Some((t.to_string(), item.dataForType(&t)?.to_vec())))
                    .collect()
            })
            .collect()
    }

    fn restore(&self, snapshot: &ClipboardSnapshot) -> bool {
        let items: Vec<_> = snapshot
            .iter()
            .map(|types| {
                let item = NSPasteboardItem::new();
                for (t, bytes) in types {
                    item.setData_forType(&NSData::with_bytes(bytes), &NSString::from_str(t));
                }
                ProtocolObject::<dyn NSPasteboardWriting>::from_retained(item)
            })
            .collect();
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        items.is_empty() || pb.writeObjects(&NSArray::from_retained_slice(&items))
    }

    fn change_token(&self) -> u64 {
        NSPasteboard::generalPasteboard().changeCount() as u64
    }
}

/// Tipo vacío que marca una escritura como transitoria.
const TRANSIENT_TYPE: &str = "org.nspasteboard.TransientType";

const MODIFIERS: CGEventFlags = CGEventFlags::MaskCommand
    .union(CGEventFlags::MaskAlternate)
    .union(CGEventFlags::MaskControl)
    .union(CGEventFlags::MaskShift);

/// Tecla virtual de «V» (kVK_ANSI_V).
const KEY_V: u16 = 9;
/// Tecla virtual de «C» (kVK_ANSI_C).
const KEY_C: u16 = 8;

/// Tecla virtual de ⌘ izquierda (kVK_Command).
const KEY_COMMAND: u16 = 55;

/// Pulsa y suelta `key` solo con ⌘, aunque el usuario aún tenga otro modificador pulsado.
/// Envía también ⌘↓ y ⌘↑ como un teclado real: sin el ⌘↑, el sistema da ⌘ por pulsada
/// (queda en `HIDSystemState`) y las siguientes teclas del usuario llegan como atajos.
fn post_cmd(key: u16) -> bool {
    // Gancho de depuración (e2e): cuenta los eventos publicados, sin texto.
    if cfg!(debug_assertions) {
        eprintln!("zapdos: evento de teclado simulado");
    }
    let sequence = [
        (KEY_COMMAND, true, CGEventFlags::MaskCommand),
        (key, true, CGEventFlags::MaskCommand),
        (key, false, CGEventFlags::MaskCommand),
        (KEY_COMMAND, false, CGEventFlags(0)),
    ];
    for (code, key_down, flags) in sequence {
        let Some(event) = CGEvent::new_keyboard_event(None, code, key_down) else {
            return false;
        };
        CGEvent::set_flags(Some(&event), flags);
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    }
    true
}

impl KeyboardSimulator for MacOs {
    fn wait_modifiers_released(&self, timeout: Duration) -> bool {
        let start = Instant::now();
        loop {
            let flags = CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState);
            if !flags.intersects(MODIFIERS) {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn paste(&self) -> bool {
        post_cmd(KEY_V)
    }

    fn copy(&self) -> bool {
        post_cmd(KEY_C)
    }
}

impl Permissions for MacOs {
    fn accessibility_trusted(&self, prompt: bool) -> bool {
        let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
        let value = CFBoolean::new(prompt);
        let options = CFDictionary::<CFString, CFBoolean>::from_slices(&[key], &[value]);
        unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) }
    }
}

/// Corre el bucle de eventos de AppKit en el hilo principal, sin icono en el Dock.
/// `global-hotkey` lo necesita para entregar los atajos en macOS. No retorna.
pub fn run_event_loop() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

    let mtm = MainThreadMarker::new().expect("run_event_loop debe llamarse en el hilo principal");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.run();
}

objc2::define_class!(
    /// `NSPanel` que puede ser ventana clave aun sin borde (por defecto un panel sin borde no
    /// lo es). Sin ivars: el objeto conserva la memoria de la `TaoWindow` original.
    #[unsafe(super(objc2_app_kit::NSPanel, objc2_app_kit::NSWindow, objc2_app_kit::NSResponder, objc2_foundation::NSObject))]
    #[thread_kind = objc2::MainThreadOnly]
    #[name = "ZapdosPanel"]
    struct ZapdosPanel;

    impl ZapdosPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }
    }
);

/// Convierte la ventana en un panel no activante: recibe el teclado sin activar Zapdos (la
/// activación es cooperativa desde macOS 14), así la app de origen sigue al frente y recupera
/// el teclado al ocultarse.
///
/// # Safety
/// `ns_window` debe ser un `NSWindow` vivo y la llamada debe hacerse en el hilo principal.
pub unsafe fn into_panel(ns_window: *mut std::ffi::c_void) {
    use objc2::{ClassType, msg_send, sel};
    use objc2_app_kit::{NSPanel, NSWindowStyleMask};
    use objc2_foundation::NSObjectProtocol;
    // SAFETY: NSPanel no añade ivars a NSWindow (test `panel_cabe_en_una_ventana`).
    unsafe { objc2::ffi::object_setClass(ns_window.cast(), ZapdosPanel::class()) };
    let panel = unsafe { &*ns_window.cast::<NSPanel>() };
    panel.setStyleMask(panel.styleMask() | NSWindowStyleMask::NonactivatingPanel);
    // El cambio de clase se salta el init de NSPanel, que sincroniza esta marca con el
    // WindowServer; sin ella la máscara no evita la activación (privada, de tauri-nspanel).
    let prevents = sel!(_setPreventsActivation:);
    if panel.respondsToSelector(prevents) {
        let _: () = unsafe { msg_send![panel, _setPreventsActivation: true] };
    }
}

/// Hace que la ventana aparezca en el Space actual y sobre las apps en pantalla completa.
///
/// # Safety
/// `ns_window` debe ser un `NSWindow` vivo y la llamada debe hacerse en el hilo principal.
pub unsafe fn float_over_fullscreen(ns_window: *mut std::ffi::c_void) {
    use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};
    let window = unsafe { &*ns_window.cast::<NSWindow>() };
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
}

/// Muestra la ventana al frente de su nivel sin hacerla clave: el teclado sigue donde estaba.
///
/// # Safety
/// `ns_window` debe ser un `NSWindow` vivo y la llamada debe hacerse en el hilo principal.
pub unsafe fn order_front(ns_window: *mut std::ffi::c_void) {
    use objc2_app_kit::NSWindow;
    unsafe { &*ns_window.cast::<NSWindow>() }.orderFrontRegardless();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `into_panel` cambia la clase de una `TaoWindow` viva: solo es seguro si NSPanel no
    /// añade ivars que pisen los de tao.
    #[test]
    fn panel_cabe_en_una_ventana() {
        use objc2::ClassType;
        use objc2_app_kit::{NSPanel, NSWindow};
        assert_eq!(
            NSPanel::class().instance_size(),
            NSWindow::class().instance_size()
        );
        assert_eq!(
            ZapdosPanel::class().instance_size(),
            NSWindow::class().instance_size()
        );
    }

    /// Toca el clipboard real del usuario: `cargo test -p zapdos-platform -- --ignored`.
    #[test]
    #[ignore]
    fn snapshot_y_restore_conservan_todos_los_tipos() {
        let original = MacOs.snapshot();
        let rich = vec![
            vec![
                ("public.utf8-plain-text".into(), b"hola".to_vec()),
                ("public.rtf".into(), b"{\\rtf1 hola}".to_vec()),
                ("com.example.propio".into(), vec![0, 1, 2, 255]),
            ],
            vec![("public.png".into(), vec![0x89, b'P', b'N', b'G'])],
        ];
        assert!(ClipboardStore::restore(&MacOs, &rich));
        let roundtrip = MacOs.snapshot();
        // macOS añade tipos derivados (p. ej. UTF-16); restaurarlos de nuevo no cambia nada.
        assert!(ClipboardStore::restore(&MacOs, &roundtrip));
        let again = MacOs.snapshot();

        assert!(MacOs.write_text("temporal"));
        let transient = MacOs.snapshot();

        ClipboardStore::restore(&MacOs, &original);
        assert_eq!(again, roundtrip);
        assert_eq!(roundtrip.len(), rich.len());
        for (got, want) in roundtrip.iter().zip(&rich) {
            assert!(want.iter().all(|pair| got.contains(pair)), "{got:?}");
        }
        assert!(transient[0].iter().any(|(t, _)| t == TRANSIENT_TYPE));
    }
}
