//! La decisión de los atajos que abren la ventana (launcher e historial del portapapeles): una
//! función pura que recibe el atajo y el estado y devuelve qué hacer. Los atajos de comando
//! siguen su camino (`start` en `main.rs`).

use super::{hide, launcher, notify, present, reopen};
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
    /// Vuelve al editor que sigue montado.
    ReturnToEditor,
    /// Abre la búsqueda del launcher.
    OpenLauncher,
    /// Abre el historial; reemplaza el pendiente, como cualquier Invocación nueva.
    OpenClipboard,
    /// El editor tiene cambios sin guardar y el atajo no puede abrir su vista.
    // ponytail: el ticket 03 lo reemplaza por dejar el Borrador y abrir la vista.
    BlockedByUnsaved,
}

pub fn decide(shortcut: Shortcut, state: State) -> Action {
    use Action::*;
    match (shortcut, state) {
        (_, State { visible: true, .. }) => Close,
        (Shortcut::Launcher, State { pending: true, .. }) => Reopen,
        (
            Shortcut::Launcher,
            State {
                editor: Editor::Closed,
                ..
            },
        ) => OpenLauncher,
        (Shortcut::Launcher, _) => ReturnToEditor,
        (
            Shortcut::Clipboard,
            State {
                editor: Editor::Unsaved,
                ..
            },
        ) => BlockedByUnsaved,
        (Shortcut::Clipboard, _) => OpenClipboard,
    }
}

/// Adapter de los dos atajos: traduce el estado de la app, decide y ejecuta la acción.
/// `config`: la configuración vigente (`None` si no se pudo leer: no abre ninguna vista).
pub fn press(app: &AppHandle, shortcut: Shortcut, config: Option<Arc<Config>>, pressed: Instant) {
    let window = app.get_webview_window("main").expect("ventana main");
    let editor = match (
        launcher::EDITING.load(Ordering::Relaxed),
        launcher::UNSAVED.load(Ordering::Relaxed),
    ) {
        (false, _) => Editor::Closed,
        (true, false) => Editor::Clean,
        (true, true) => Editor::Unsaved,
    };
    let state = State {
        visible: window.is_visible().unwrap_or(false),
        pending: app.state::<InFlight>().is_live(),
        editor,
    };
    match decide(shortcut, state) {
        Action::Close => {
            launcher::close_launcher(app.clone(), app.state());
            hide(app);
        }
        Action::Reopen => {
            reopen(app);
        }
        // El editor sigue montado aunque el panel se ocultara: se vuelve a él con su borrador.
        Action::ReturnToEditor => present(&window),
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
        Action::BlockedByUnsaved => notify(
            app,
            "Guarda o descarta los cambios del editor antes de abrir el historial",
        ),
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

    #[test]
    fn decide_segun_atajo_y_estado() {
        let casos = [
            // Con la ventana visible, cualquier atajo la cierra.
            (Launcher, s(true, false, Closed), Close),
            (Launcher, s(true, true, Closed), Close),
            (Launcher, s(true, false, Unsaved), Close),
            (Clipboard, s(true, false, Closed), Close),
            (Clipboard, s(true, true, Closed), Close),
            (Clipboard, s(true, false, Unsaved), Close),
            // Launcher: reabre el pendiente; si no, la búsqueda.
            (Launcher, s(false, true, Closed), Reopen),
            (Launcher, s(false, false, Closed), OpenLauncher),
            // Historial: abre el historial, con o sin pendiente (lo reemplaza).
            (Clipboard, s(false, true, Closed), OpenClipboard),
            (Clipboard, s(false, false, Closed), OpenClipboard),
            // Editor abierto: el launcher vuelve a él y el historial solo se bloquea
            // con cambios sin guardar (hasta el ticket 03).
            (Launcher, s(false, false, Clean), ReturnToEditor),
            (Launcher, s(false, false, Unsaved), ReturnToEditor),
            (Clipboard, s(false, false, Clean), OpenClipboard),
            (Clipboard, s(false, false, Unsaved), BlockedByUnsaved),
        ];
        for (shortcut, state, esperada) in casos {
            assert_eq!(decide(shortcut, state), esperada, "{shortcut:?} {state:?}");
        }
    }
}
