use std::sync::Mutex;
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutState};

/// Deja pasar un solo `Pressed` por pulsación: los siguientes del mismo atajo se ignoran
/// hasta que llega su `Released` (el plugin a veces entrega dos `Pressed` por pulsación).
/// Lo usan todos los atajos globales; `reset` al registrarlos de nuevo, por si un
/// `Released` se perdió mientras estaban desregistrados.
pub struct PressGate(Mutex<Vec<u32>>);

impl PressGate {
    pub const fn new() -> Self {
        PressGate(Mutex::new(Vec::new()))
    }

    pub fn pass(&self, id: u32, state: ShortcutState) -> bool {
        let mut down = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match state {
            ShortcutState::Pressed if down.contains(&id) => false,
            ShortcutState::Pressed => {
                down.push(id);
                true
            }
            ShortcutState::Released => {
                down.retain(|&d| d != id);
                false
            }
        }
    }

    pub fn reset(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

#[derive(Debug)]
pub enum Verdict {
    Valid(Shortcut),
    /// ⌘Space con Spotlight activo: se muestra la guía para desactivarlo.
    Spotlight,
    /// `conflict`: la tiene otra aplicación (pone el icono en `attention`).
    Rejected {
        reason: String,
        conflict: bool,
    },
}

/// Atajos que macOS o casi todas las apps ya usan; registrarlos rompería el sistema (⌘C y
/// ⌘V, además, son los que usa la captura y el pegado).
const RESERVED: [&str; 18] = [
    "Cmd+Q",
    "Cmd+Tab",
    "Cmd+Shift+Tab",
    "Cmd+Backquote",
    "Cmd+H",
    "Cmd+Alt+H",
    "Cmd+M",
    "Cmd+W",
    "Cmd+Alt+Escape",
    "Cmd+Shift+3",
    "Cmd+Shift+4",
    "Cmd+Shift+5",
    "Ctrl+Cmd+Q",
    "Cmd+C",
    "Cmd+V",
    "Cmd+X",
    "Cmd+A",
    "Cmd+Z",
];

/// `others`: dueño y atajo de los de Zapdos, sin el que se está editando; `system`: los de
/// `system_hotkeys`.
pub fn check(hotkey: &str, others: &[(String, String)], system: &[(Shortcut, &str)]) -> Verdict {
    let reject = |reason: String| Verdict::Rejected {
        reason,
        conflict: false,
    };
    let shown = symbols(hotkey);
    let Ok(shortcut) = hotkey.parse::<Shortcut>() else {
        return reject(format!("{shown} no es un atajo válido"));
    };
    let function = (Code::F13 as u32..=Code::F24 as u32).contains(&(shortcut.key as u32));
    // Shift solo no basta: ⇧K como atajo global impediría escribir la K mayúscula.
    if !function && (shortcut.mods - Modifiers::SHIFT).is_empty() {
        return reject(format!(
            "{shown}: añade un modificador ⌃, ⌥ o ⌘ (sin modificador solo valen F13–F24)"
        ));
    }
    let same = |other: &str| {
        other
            .parse::<Shortcut>()
            .is_ok_and(|o| o.id() == shortcut.id())
    };
    if RESERVED.iter().any(|r| same(r)) {
        return reject(format!("{shown} está reservado por macOS"));
    }
    if let Some((owner, _)) = others.iter().find(|(_, h)| same(h)) {
        return reject(format!("{shown} ya lo usa «{owner}»"));
    }
    match system.iter().find(|(s, _)| s.id() == shortcut.id()) {
        Some((_, "Spotlight")) if shortcut.key == Code::Space => Verdict::Spotlight,
        Some((_, owner)) => Verdict::Rejected {
            reason: format!("{shown} en uso por otra aplicación ({owner})"),
            conflict: true,
        },
        None => Verdict::Valid(shortcut),
    }
}

/// Atajos activos del sistema a partir de `com.apple.symbolichotkeys` en JSON
/// (`plutil -convert json`). Una entrada ausente vale su valor por defecto (activo); un JSON
/// ilegible, todos por defecto.
// ponytail: solo los que usan Space (Spotlight y fuente de entrada); ampliar la tabla si
// aparecen conflictos con otros atajos del sistema.
pub fn system_hotkeys(json: &str) -> Vec<(Shortcut, &'static str)> {
    const INPUT: &str = "cambio de fuente de entrada";
    const KNOWN: [(&str, u64, &str); 4] = [
        ("60", 1 << 18, INPUT),
        ("61", (1 << 18) | (1 << 19), INPUT),
        ("64", 1 << 20, "Spotlight"),
        ("65", (1 << 20) | (1 << 19), "Spotlight"),
    ];
    let plist: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let entries = &plist["AppleSymbolicHotKeys"];
    let mut out = vec![];
    for (id, default_mask, owner) in KNOWN {
        let entry = &entries[id];
        let enabled = match &entry["enabled"] {
            serde_json::Value::Bool(b) => *b,
            serde_json::Value::Number(n) => n.as_u64() != Some(0),
            _ => entry.is_null(),
        };
        let params = &entry["value"]["parameters"];
        let keycode = params[1].as_u64().unwrap_or(49);
        let mask = params[2].as_u64().unwrap_or(default_mask);
        if !enabled || keycode != 49 {
            continue;
        }
        let mut mods = Modifiers::empty();
        for (bit, m) in [
            (1 << 17, Modifiers::SHIFT),
            (1 << 18, Modifiers::CONTROL),
            (1 << 19, Modifiers::ALT),
            (1 << 20, Modifiers::SUPER),
        ] {
            if mask & bit != 0 {
                mods |= m;
            }
        }
        out.push((Shortcut::new(Some(mods), Code::Space), owner));
    }
    out
}

pub use zapdos_core::launcher::symbols;

/// Atajos locales de cada vista: solo valen con ella en primer plano, y ahí le ganan a un atajo
/// global igual. Advertencia: deben coincidir con los manejadores de teclado de la vista
/// (`keys.ts`, `Chat.tsx`, `clipboardState.ts`, `Editor.tsx`, `Notes.tsx`, `Settings.tsx`); uno
/// que falte aquí deja que el global se lo quite.
pub fn local(view: &str) -> &'static [&'static str] {
    match view {
        "launcher" => &[
            "Cmd+K",
            "Cmd+E",
            "Cmd+Comma",
            "Cmd+Enter",
            "Ctrl+N",
            "Ctrl+P",
        ],
        "chat" => &["Cmd+K", "Cmd+N", "Cmd+R", "Cmd+Shift+M", "Cmd+Shift+U"],
        "clipboard" => &[
            "Cmd+K",
            "Cmd+Enter",
            "Cmd+Shift+O",
            "Cmd+Y",
            "Cmd+Period",
            "Ctrl+X",
            "Ctrl+Shift+X",
        ],
        "editor" => &["Cmd+Enter"],
        "notes" => &[
            "Cmd+K",
            "Cmd+W",
            "Cmd+N",
            "Cmd+P",
            "Cmd+F",
            "Cmd+Comma",
            "Cmd+Digit0",
            "Cmd+Equal",
            "Cmd+Minus",
            "Cmd+Shift+Equal",
            "Cmd+Shift+P",
            "Cmd+Shift+C",
            "Cmd+BracketLeft",
            "Cmd+BracketRight",
            "Cmd+Alt+BracketLeft",
            "Cmd+Alt+BracketRight",
            "Ctrl+X",
            "Ctrl+Shift+X",
            // Los de CodeMirror (`noteEditor.ts`: búsqueda, historial y edición por defecto).
            "Ctrl+Cmd+ArrowUp",
            "Ctrl+Cmd+ArrowDown",
            "Cmd+G",
            "Cmd+Shift+G",
            "Cmd+Alt+G",
            "Cmd+D",
            "Cmd+Shift+L",
            "Cmd+Shift+Z",
            "Cmd+U",
            "Cmd+Shift+U",
            "Alt+U",
            "Alt+ArrowUp",
            "Alt+ArrowDown",
            "Shift+Alt+ArrowUp",
            "Shift+Alt+ArrowDown",
            "Shift+Alt+A",
            "Cmd+Enter",
            "Cmd+I",
            "Cmd+Slash",
            "Cmd+Alt+Backslash",
            "Cmd+Shift+Backslash",
            "Cmd+Shift+K",
        ],
        "settings" => &[
            "Cmd+W",
            "Cmd+Digit1",
            "Cmd+Digit2",
            "Cmd+Digit3",
            "Cmd+Digit4",
            "Cmd+Digit5",
        ],
        _ => &[],
    }
}

/// Qué vista muestra cada ventana y cuál tiene el foco. Una ventana sin vista declarada es su
/// propia vista (`notes`, `settings`); la principal la declara al cambiar.
pub struct Scope {
    views: Vec<(String, String)>,
    focused: Option<String>,
}

impl Scope {
    pub const fn new() -> Self {
        Scope {
            views: Vec::new(),
            focused: None,
        }
    }

    pub fn show(&mut self, window: &str, view: &str) {
        self.views.retain(|(w, _)| w != window);
        self.views.push((window.into(), view.into()));
    }

    pub fn focus(&mut self, window: &str, on: bool) {
        if on {
            self.focused = Some(window.into());
        } else if self.focused.as_deref() == Some(window) {
            self.focused = None;
        }
    }

    /// El global `shortcut` cede ante un local de la vista en primer plano.
    pub fn shadows(&self, shortcut: &Shortcut) -> bool {
        let Some(window) = &self.focused else {
            return false;
        };
        let view = self
            .views
            .iter()
            .find(|(w, _)| w == window)
            .map_or(window.as_str(), |(_, v)| v);
        local(view)
            .iter()
            .any(|l| l.parse::<Shortcut>().is_ok_and(|s| s.id() == shortcut.id()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(s: &str) -> Shortcut {
        s.parse().unwrap()
    }

    #[test]
    fn todos_los_atajos_locales_son_validos() {
        for view in [
            "launcher",
            "chat",
            "clipboard",
            "editor",
            "notes",
            "settings",
        ] {
            for l in local(view) {
                assert!(l.parse::<Shortcut>().is_ok(), "{view}: {l}");
            }
        }
    }

    #[test]
    fn el_local_de_la_vista_con_foco_le_gana_al_global() {
        let mut scope = Scope::new();
        scope.show("main", "chat");
        assert!(!scope.shadows(&key("Cmd+R")), "sin foco manda el global");
        scope.focus("main", true);
        assert!(scope.shadows(&key("Cmd+R")));
        assert!(
            !scope.shadows(&key("Cmd+Alt+N")),
            "un global sin local igual sigue"
        );
        scope.show("main", "launcher");
        assert!(!scope.shadows(&key("Cmd+R")), "⌘R solo es local del chat");
    }

    #[test]
    fn perder_el_foco_devuelve_el_atajo_al_global() {
        let mut scope = Scope::new();
        scope.focus("notes", true);
        assert!(scope.shadows(&key("Cmd+P")));
        scope.focus("main", false);
        assert!(
            scope.shadows(&key("Cmd+P")),
            "el blur de otra ventana no cuenta"
        );
        scope.focus("notes", false);
        assert!(!scope.shadows(&key("Cmd+P")));
    }

    fn rejected(v: Verdict) -> (String, bool) {
        match v {
            Verdict::Rejected { reason, conflict } => (reason, conflict),
            other => panic!("se esperaba rechazo: {other:?}"),
        }
    }
    const NO_SYSTEM: &[(Shortcut, &str)] = &[];

    #[test]
    fn un_pressed_repetido_antes_del_released_se_ignora() {
        use ShortcutState::{Pressed, Released};
        let gate = PressGate::new();
        assert!(gate.pass(1, Pressed));
        assert!(!gate.pass(1, Pressed)); // el eco de la misma pulsación
        assert!(gate.pass(2, Pressed)); // otro atajo no se bloquea
        assert!(!gate.pass(1, Released));
        assert!(gate.pass(1, Pressed)); // la siguiente pulsación
        // Un `Released` perdido no deja el atajo muerto tras volver a registrarlo.
        gate.reset();
        assert!(gate.pass(1, Pressed));
    }

    #[test]
    fn exige_un_modificador_salvo_f13_a_f24() {
        for k in ["K", "Shift+K", "F12", "Space"] {
            let (reason, conflict) = rejected(check(k, &[], NO_SYSTEM));
            assert!(reason.contains("modificador"), "{k}: {reason}");
            assert!(!conflict);
        }
        for k in [
            "F13",
            "F24",
            "Shift+F20",
            "Ctrl+K",
            "Alt+Space",
            "Ctrl+Alt+Shift+Cmd+K",
            "Cmd+1",
            "Ctrl+ArrowUp",
        ] {
            assert!(matches!(check(k, &[], NO_SYSTEM), Verdict::Valid(_)), "{k}");
        }
    }

    #[test]
    fn rechaza_los_reservados_y_los_no_validos() {
        let (reason, _) = rejected(check("Cmd+Q", &[], NO_SYSTEM));
        assert_eq!(reason, "⌘Q está reservado por macOS");
        assert!(
            rejected(check("Super+Tab", &[], NO_SYSTEM))
                .0
                .contains("reservado")
        );
        assert!(
            rejected(check("Cmd+C", &[], NO_SYSTEM))
                .0
                .contains("reservado")
        );
        assert!(
            rejected(check("Ctrl+Nada", &[], NO_SYSTEM))
                .0
                .contains("no es un atajo válido")
        );
    }

    #[test]
    fn detecta_duplicados_aunque_se_escriban_distinto() {
        let others = [("Mayúsculas".to_string(), "Ctrl+Alt+U".to_string())];
        let (reason, conflict) = rejected(check("Control+Option+KeyU", &others, NO_SYSTEM));
        assert_eq!(reason, "⌃⌥U ya lo usa «Mayúsculas»");
        assert!(!conflict);
        assert!(matches!(
            check("Ctrl+Alt+J", &others, NO_SYSTEM),
            Verdict::Valid(_)
        ));
    }

    #[test]
    fn un_atajo_del_sistema_esta_en_uso_y_spotlight_pide_la_guia() {
        // 61 = siguiente fuente de entrada (⌃⌥Space) activado; 64 (Spotlight) ausente = por defecto.
        let plist = r#"{"AppleSymbolicHotKeys": {
            "60": {"enabled": false, "value": {"parameters": [32, 49, 262144]}},
            "61": {"enabled": true, "value": {"parameters": [32, 49, 786432]}}
        }}"#;
        let system = system_hotkeys(plist);
        let (reason, conflict) = rejected(check("Ctrl+Alt+Space", &[], &system));
        assert_eq!(
            reason,
            "⌃⌥Space en uso por otra aplicación (cambio de fuente de entrada)"
        );
        assert!(conflict);
        assert!(matches!(
            check("Ctrl+Space", &[], &system),
            Verdict::Valid(_)
        ));
        assert!(matches!(
            check("Cmd+Space", &[], &system),
            Verdict::Spotlight
        ));
    }

    #[test]
    fn con_spotlight_desactivado_cmd_space_vale() {
        let plist = r#"{"AppleSymbolicHotKeys": {"64": {"enabled": 0}}}"#;
        let system = system_hotkeys(plist);
        assert!(matches!(
            check("Cmd+Space", &[], &system),
            Verdict::Valid(_)
        ));
        assert!(
            system_hotkeys("no es json")
                .iter()
                .any(|(_, o)| *o == "Spotlight")
        );
    }
}
