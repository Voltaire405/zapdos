//! Pegar en el Destino: lo comparten la Invocación (el resultado) y el Historial del
//! portapapeles (una entrada). Decide si se pega, se copia o no se toca nada, y qué queda
//! en el clipboard después.

use crate::invocation::{
    FOCUS_POLL, FOCUS_TIMEOUT, MODIFIER_TIMEOUT, Outcome, PROTECTED_APPS, Ports,
};
use crate::ports::{ClipboardSnapshot, ClipboardStore, Destination};
use std::thread;
use std::time::{Duration, Instant};

/// Lo que se pega y qué queda en el clipboard después.
pub enum Payload<'a> {
    /// El resultado de una Invocación: se escribe como transitorio (no entra al historial) y,
    /// `delay` después del ⌘V, vuelve `restore` (el clipboard del usuario; `None` = el que hay
    /// justo antes de pegar).
    Result {
        text: &'a str,
        restore: Option<ClipboardSnapshot>,
        delay: Duration,
    },
    /// Texto que se queda en el clipboard y entra al historial (pegar como texto plano).
    Text(&'a str),
    /// Una entrada del historial con todos sus tipos: se queda en el clipboard.
    Snapshot(&'a ClipboardSnapshot),
}

/// Cómo terminó Pegar, con los tiempos que registra la Invocación.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pasting {
    pub outcome: Outcome,
    /// `None` si no se llegó a esperar los modificadores.
    pub modifiers_released: Option<bool>,
    pub elapsed: Option<Duration>,
}

/// Pega `payload` en `destination`. `yield_keyboard` oculta la ventana de Zapdos y dice si
/// soltó el teclado: su panel no activa la app, así que el destino sigue al frente aunque
/// Zapdos tenga el teclado y `return_focus` no lo detecta. Sobre un destino protegido no toca
/// el clipboard; si el teclado o el foco no vuelven, o siguen pulsados los modificadores, deja
/// el payload copiado en vez de pegarlo.
pub fn to_destination(
    p: &Ports,
    destination: &Destination,
    payload: Payload,
    yield_keyboard: &mut dyn FnMut() -> bool,
) -> Pasting {
    let yielded = yield_keyboard();
    // Ya con el teclado devuelto: el foco pudo caer en una contraseña.
    if protected(p, destination) {
        // Lo único que se escribe: el clipboard del usuario, si la captura lo cambió.
        if let Payload::Result {
            restore: Some(snapshot),
            ..
        } = &payload
        {
            p.clipboard.restore(snapshot);
        }
        return outcome(Outcome::Protected);
    }
    // Nunca se pega en otra ventana.
    if !yielded || !return_focus(p, destination) {
        return outcome(keep(p.clipboard, &payload, Outcome::CopiedFocusLost));
    }
    let start = Instant::now();
    let released = p.keyboard.wait_modifiers_released(MODIFIER_TIMEOUT);
    // Restaura al salir, también ante un pánico; tras `elapsed`, que no cuenta la espera.
    let mut _restore = None;
    let outcome = if !released {
        // ⌘V con otro modificador sería otro atajo.
        keep(p.clipboard, &payload, Outcome::CopiedModifiersHeld)
    } else {
        let written = match payload {
            Payload::Result {
                text,
                restore,
                delay,
            } => {
                let snapshot = restore.unwrap_or_else(|| p.clipboard.snapshot());
                let written = p.clipboard.write_text(text);
                _restore = Some(RestoreGuard {
                    clipboard: p.clipboard,
                    snapshot: Some(snapshot),
                    delay: if written { delay } else { Duration::ZERO },
                });
                written
            }
            Payload::Text(text) => p.clipboard.copy_text(text),
            Payload::Snapshot(snapshot) => p.clipboard.restore(snapshot),
        };
        match (written, written && p.keyboard.paste()) {
            (false, _) => Outcome::ClipboardWriteFailed,
            (true, true) => Outcome::Pasted,
            (true, false) => Outcome::PasteFailed,
        }
    };
    Pasting {
        outcome,
        modifiers_released: Some(released),
        elapsed: Some(start.elapsed()),
    }
}

fn outcome(outcome: Outcome) -> Pasting {
    Pasting {
        outcome,
        ..Pasting::default()
    }
}

/// Deja el payload en el clipboard sin pegarlo; el resultado, sin marca transitoria.
fn keep(c: &dyn ClipboardStore, payload: &Payload, ok: Outcome) -> Outcome {
    let written = match payload {
        Payload::Result { text, .. } | Payload::Text(text) => c.copy_text(text),
        Payload::Snapshot(snapshot) => c.restore(snapshot),
    };
    if written {
        ok
    } else {
        Outcome::ClipboardWriteFailed
    }
}

/// Destino protegido: entrada segura activa o un diálogo del sistema al frente.
pub(crate) fn protected(p: &Ports, destination: &Destination) -> bool {
    p.focus.secure_input()
        || destination
            .bundle_id
            .as_deref()
            .is_some_and(|b| PROTECTED_APPS.contains(&b))
}

/// Devuelve el foco al destino y espera a que sea la app activa (hasta `FOCUS_TIMEOUT`).
pub fn return_focus(p: &Ports, destination: &Destination) -> bool {
    let start = Instant::now();
    loop {
        p.focus.restore(destination);
        if p.focus.capture().is_some_and(|d| d.pid == destination.pid) {
            return true;
        }
        if start.elapsed() >= FOCUS_TIMEOUT {
            return false;
        }
        thread::sleep(FOCUS_POLL);
    }
}

/// Restaura el snapshot al salir de ámbito, también ante errores o pánicos.
/// `snapshot = None` lo desarma: copiar deja el resultado en el clipboard.
pub(crate) struct RestoreGuard<'a> {
    pub(crate) clipboard: &'a dyn ClipboardStore,
    pub(crate) snapshot: Option<ClipboardSnapshot>,
    pub(crate) delay: Duration,
}

impl Drop for RestoreGuard<'_> {
    fn drop(&mut self) {
        let Some(snapshot) = self.snapshot.take() else {
            return;
        };
        // El destino lee el clipboard de forma asíncrona tras el ⌘V: se espera antes de restaurar.
        thread::sleep(self.delay);
        self.clipboard.restore(&snapshot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invocation::tests::{DESTINATION, Fakes, TRANSIENT, original, ports};

    /// Una entrada del historial: texto con su RTF.
    fn entry() -> ClipboardSnapshot {
        vec![vec![
            ("public.utf8-plain-text".into(), b"de antes".to_vec()),
            ("public.rtf".into(), b"{\\rtf1 de antes}".to_vec()),
        ]]
    }

    fn destination(f: &Fakes) -> Destination {
        Destination {
            bundle_id: Some(f.bundle_id.borrow().to_string()),
            pid: DESTINATION,
            name: None,
        }
    }

    fn deliver(f: &Fakes, payload: Payload, yields: bool) -> Pasting {
        to_destination(&ports(f), &destination(f), payload, &mut || yields)
    }

    fn transient(f: &Fakes) -> bool {
        f.clipboard.borrow()[0].iter().any(|(t, _)| t == TRANSIENT)
    }

    #[test]
    fn la_entrada_se_pega_con_todos_sus_tipos_y_se_queda() {
        let f = Fakes::with_selection(None);
        let r = deliver(&f, Payload::Snapshot(&entry()), true);
        assert_eq!(r.outcome, Outcome::Pasted);
        assert_eq!(*f.pasted.borrow(), [Some("de antes".to_string())]);
        assert_eq!(*f.clipboard.borrow(), entry());
    }

    #[test]
    fn el_texto_plano_se_queda_sin_marca_transitoria() {
        let f = Fakes::with_selection(None);
        let r = deliver(&f, Payload::Text("plano"), true);
        assert_eq!(r.outcome, Outcome::Pasted);
        assert_eq!(*f.pasted.borrow(), [Some("plano".to_string())]);
        assert!(
            !transient(&f),
            "el vigilante debe registrarlo en el historial"
        );
    }

    #[test]
    fn el_resultado_se_pega_transitorio_y_vuelve_el_clipboard_del_usuario() {
        let f = Fakes::with_selection(None);
        let payload = Payload::Result {
            text: "Hola",
            restore: None,
            delay: Duration::ZERO,
        };
        let r = deliver(&f, payload, true);
        assert_eq!(r.outcome, Outcome::Pasted);
        assert_eq!(*f.pasted.borrow(), [Some("Hola".to_string())]);
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn sin_teclado_no_pega_y_deja_la_entrada_copiada() {
        let f = Fakes::with_selection(None);
        let r = deliver(&f, Payload::Snapshot(&entry()), false);
        assert_eq!(r.outcome, Outcome::CopiedFocusLost);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), entry());
    }

    #[test]
    fn sin_teclado_el_resultado_queda_copiado_sin_restaurar() {
        let f = Fakes::with_selection(None);
        let payload = Payload::Result {
            text: "Hola",
            restore: None,
            delay: Duration::ZERO,
        };
        let r = deliver(&f, payload, false);
        assert_eq!(r.outcome, Outcome::CopiedFocusLost);
        assert!(f.pasted.borrow().is_empty());
        assert!(!transient(&f));
        assert_eq!(f.clipboard.borrow()[0][0].1, b"Hola");
    }

    #[test]
    fn protegido_al_soltar_el_teclado_no_toca_el_clipboard() {
        let f = Fakes::with_selection(None);
        // El teclado vuelve a un campo de contraseña del destino.
        let r = to_destination(
            &ports(&f),
            &destination(&f),
            Payload::Snapshot(&entry()),
            &mut || {
                *f.secure_input.borrow_mut() = true;
                true
            },
        );
        assert_eq!(r.outcome, Outcome::Protected);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn protegido_vuelve_el_clipboard_de_antes_de_la_captura() {
        let f = Fakes::with_selection(None);
        f.copy_text("lo que copió la captura");
        let payload = Payload::Result {
            text: "Hola",
            restore: Some(original()),
            delay: Duration::ZERO,
        };
        let r = to_destination(&ports(&f), &destination(&f), payload, &mut || {
            *f.secure_input.borrow_mut() = true;
            true
        });
        assert_eq!(r.outcome, Outcome::Protected);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn con_modificadores_pulsados_la_entrada_queda_copiada() {
        let mut f = Fakes::with_selection(None);
        f.modifiers_released = false;
        let r = deliver(&f, Payload::Snapshot(&entry()), true);
        assert_eq!(r.outcome, Outcome::CopiedModifiersHeld);
        assert_eq!(r.modifiers_released, Some(false));
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), entry());
    }

    #[test]
    fn si_falla_el_pegado_el_resultado_igual_restaura() {
        let mut f = Fakes::with_selection(None);
        f.paste_ok = false;
        let payload = Payload::Result {
            text: "Hola",
            restore: None,
            delay: Duration::ZERO,
        };
        assert_eq!(deliver(&f, payload, true).outcome, Outcome::PasteFailed);
        assert_eq!(*f.clipboard.borrow(), original());
    }
}
