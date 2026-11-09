//! La decisión de los atajos que abren la ventana (launcher e historial del portapapeles): una
//! función pura que recibe el atajo y el estado y devuelve qué hacer. Los atajos de comando
//! siguen su camino (`start` en `main.rs`).

use super::{editor, hide, launcher, reopen};
use std::sync::Arc;
use std::time::Instant;
use tauri::{AppHandle, Manager};
use zapdos_core::config::Config;
use zapdos_core::in_flight::InFlight;

/// El atajo que se pulsó.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shortcut {
    Launcher,
    Clipboard,
}

/// El editor de comandos, en el momento de la pulsación.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Editor {
    Closed,
    Clean,
    Unsaved,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// La ventana está visible.
    pub visible: bool,
    /// Hay una Invocación viva (en vuelo o con Resultado pendiente).
    pub pending: bool,
    pub editor: Editor,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Close,
    /// Reabre el Resultado pendiente.
    Reopen,
    /// Abre la búsqueda del launcher.
    OpenLauncher,
    /// Abre el historial; reemplaza el pendiente, como cualquier Invocación nueva.
    OpenClipboard,
}

/// Lo que hace el atajo: dejar antes el editor como Borrador (`draft`) y abrir su vista.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// El editor tenía cambios sin guardar: quedan como Borrador antes de la acción (también al cerrar).
    pub draft: bool,
    pub action: Action,
}

pub fn decide(shortcut: Shortcut, state: State) -> Plan {
    use Action::*;
    let action = match (shortcut, state) {
        (_, State { visible: true, .. }) => Close,
        (Shortcut::Launcher, State { pending: true, .. }) => Reopen,
        (Shortcut::Launcher, _) => OpenLauncher,
        (Shortcut::Clipboard, _) => OpenClipboard,
    };
    Plan {
        draft: state.editor == Editor::Unsaved,
        action,
    }
}

/// Adapter de los dos atajos: traduce el estado de la app, decide y ejecuta la acción.
/// `config`: la configuración vigente (`None` si no se pudo leer: no abre ninguna vista).
pub fn press(app: &AppHandle, shortcut: Shortcut, config: Option<Arc<Config>>, pressed: Instant) {
    let window = app.get_webview_window("main").expect("ventana main");
    let editor = match editor::open_form(app) {
        None => Editor::Closed,
        Some(form) if form.unsaved => Editor::Unsaved,
        Some(_) => Editor::Clean,
    };
    let state = State {
        visible: window.is_visible().unwrap_or(false),
        pending: app.state::<InFlight>().is_live(),
        editor,
    };
    let plan = decide(shortcut, state);
    if plan.draft {
        editor::keep_open_form(app);
    }
    match plan.action {
        Action::Close => {
            launcher::close_launcher(app.clone(), app.state());
            hide(app);
        }
        Action::Reopen => {
            reopen(app);
        }
        Action::OpenLauncher => {
            if let Some(config) = config {
                launcher::start(app, config, pressed, None);
            }
        }
        Action::OpenClipboard => {
            if let Some(config) = config {
                let row = launcher::CLIPBOARD_ROW.to_string();
                launcher::start(app, config, pressed, Some(row));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Action::*;
    use super::Editor::*;
    use super::Shortcut::*;
    use super::*;

    const fn s(visible: bool, pending: bool, editor: Editor) -> State {
        State {
            visible,
            pending,
            editor,
        }
    }

    const fn p(draft: bool, action: Action) -> Plan {
        Plan { draft, action }
    }

    #[test]
    fn decide_segun_atajo_y_estado() {
        let casos = [
            // Con la ventana visible, cualquier atajo la cierra (y deja el Borrador si el editor tiene cambios).
            (Launcher, s(true, false, Closed), p(false, Close)),
            (Launcher, s(true, true, Closed), p(false, Close)),
            (Launcher, s(true, false, Unsaved), p(true, Close)),
            (Clipboard, s(true, false, Closed), p(false, Close)),
            (Clipboard, s(true, true, Closed), p(false, Close)),
            (Clipboard, s(true, false, Unsaved), p(true, Close)),
            // Launcher: reabre el pendiente; si no, la búsqueda.
            (Launcher, s(false, true, Closed), p(false, Reopen)),
            (Launcher, s(false, false, Closed), p(false, OpenLauncher)),
            // Historial: abre el historial, con o sin pendiente (lo reemplaza).
            (Clipboard, s(false, true, Closed), p(false, OpenClipboard)),
            (Clipboard, s(false, false, Closed), p(false, OpenClipboard)),
            // Editor sin cambios: la vista del atajo, sin Borrador.
            (Launcher, s(false, false, Clean), p(false, OpenLauncher)),
            (Clipboard, s(false, false, Clean), p(false, OpenClipboard)),
            // Editor con cambios: Borrador y la vista del atajo.
            (Launcher, s(false, false, Unsaved), p(true, OpenLauncher)),
            (Clipboard, s(false, false, Unsaved), p(true, OpenClipboard)),
        ];
        for (shortcut, state, esperado) in casos {
            assert_eq!(decide(shortcut, state), esperado, "{shortcut:?} {state:?}");
        }
    }
}
