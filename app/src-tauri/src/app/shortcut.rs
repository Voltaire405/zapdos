//! La decisión de los atajos que abren la ventana (launcher e historial del portapapeles): una
//! función pura que recibe el atajo y el estado y devuelve qué hacer. Los atajos de comando
//! siguen su camino (`start` en `main.rs`).

use super::{editor, hide, launcher, reopen};
use std::sync::Arc;
use std::sync::atomic::Ordering;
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// La ventana está visible.
    pub visible: bool,
    /// Hay una Invocación viva (en vuelo o con Resultado pendiente).
    pub pending: bool,
    /// El editor de comandos ocupa la ventana.
    pub editor: bool,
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
    /// El editor estaba abierto: su formulario queda como Borrador antes de la acción (también al
    /// cerrar). Sin cambios sobre lo guardado no queda ninguno (`Store::keep`).
    pub draft: bool,
    pub action: Action,
}

pub fn decide(shortcut: Shortcut, state: State) -> Plan {
    use Action::*;
    let action = match (shortcut, state) {
        // Con el editor a la vista, el atajo no cierra: deja el Borrador y abre su vista.
        (
            Shortcut::Launcher,
            State {
                visible: true,
                editor: true,
                ..
            },
        ) => OpenLauncher,
        (
            Shortcut::Clipboard,
            State {
                visible: true,
                editor: true,
                ..
            },
        ) => OpenClipboard,
        (_, State { visible: true, .. }) => Close,
        (Shortcut::Launcher, State { pending: true, .. }) => Reopen,
        (Shortcut::Launcher, _) => OpenLauncher,
        (Shortcut::Clipboard, _) => OpenClipboard,
    };
    Plan {
        draft: state.editor,
        action,
    }
}

/// Adapter de los dos atajos: traduce el estado de la app, decide y ejecuta la acción. Dejar el
/// Borrador (`Plan.draft`) lo hace `spawn_invocation` en las acciones que abren una Invocación
/// (así el atajo de un comando comparte el mismo sitio); aquí solo en `Reopen`, que no la abre.
/// `config`: la configuración vigente (`None` si no se pudo leer: no abre ninguna vista).
pub fn press(app: &AppHandle, shortcut: Shortcut, config: Option<Arc<Config>>, pressed: Instant) {
    let window = app.get_webview_window("main").expect("ventana main");
    let state = State {
        visible: window.is_visible().unwrap_or(false),
        pending: app.state::<InFlight>().is_live(),
        editor: launcher::EDITING.load(Ordering::Relaxed),
    };
    let plan = decide(shortcut, state);
    // Las acciones que abren una Invocación dejan el Borrador en `spawn_invocation`.
    if plan.draft && plan.action == Action::Reopen {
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
    use super::Shortcut::*;
    use super::*;

    const fn s(visible: bool, pending: bool, editor: bool) -> State {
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
            // Con la ventana visible y otra vista (no el editor), cualquier atajo la cierra.
            (Launcher, s(true, false, false), p(false, Close)),
            (Launcher, s(true, true, false), p(false, Close)),
            (Clipboard, s(true, false, false), p(false, Close)),
            (Clipboard, s(true, true, false), p(false, Close)),
            // Con el editor a la vista no cierra: Borrador y la vista del atajo.
            (Launcher, s(true, false, true), p(true, OpenLauncher)),
            (Clipboard, s(true, false, true), p(true, OpenClipboard)),
            // Launcher: reabre el pendiente; si no, la búsqueda.
            (Launcher, s(false, true, false), p(false, Reopen)),
            (Launcher, s(false, false, false), p(false, OpenLauncher)),
            // Historial: abre el historial, con o sin pendiente (lo reemplaza).
            (Clipboard, s(false, true, false), p(false, OpenClipboard)),
            (Clipboard, s(false, false, false), p(false, OpenClipboard)),
            // Editor abierto: Borrador (si difiere de lo guardado) y la vista del atajo.
            (Launcher, s(false, false, true), p(true, OpenLauncher)),
            (Clipboard, s(false, false, true), p(true, OpenClipboard)),
        ];
        for (shortcut, state, esperado) in casos {
            assert_eq!(decide(shortcut, state), esperado, "{shortcut:?} {state:?}");
        }
    }
}
