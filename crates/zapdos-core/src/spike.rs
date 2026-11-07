//! Fase 0: captura → transformación → pegado, sin LLM ni UI.

use crate::ports::*;
use std::fmt;
use std::thread;
use std::time::{Duration, Instant};

/// Cuánto se espera a que el usuario suelte los modificadores del atajo.
pub const MODIFIER_TIMEOUT: Duration = Duration::from_millis(500);
/// Cada cuánto se consulta el `change_token` tras el ⌘C simulado.
pub const COPY_POLL: Duration = Duration::from_millis(10);
/// Cuánto se espera a que el ⌘C simulado cambie el `change_token`.
pub const COPY_TIMEOUT: Duration = Duration::from_millis(300);

pub struct Ports<'a> {
    pub focus: &'a dyn FocusTracker,
    pub selection: &'a dyn SelectionReader,
    pub clipboard: &'a dyn ClipboardStore,
    pub keyboard: &'a dyn KeyboardSimulator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadStrategy {
    Ax,
    SimulatedCopy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pasted,
    NoDestination,
    NoSelection,
    ClipboardWriteFailed,
    PasteFailed,
}

/// Registro de una ejecución del spike. Nunca contiene el texto.
#[derive(Debug)]
pub struct Report {
    pub bundle_id: Option<String>,
    pub strategy: Option<ReadStrategy>,
    pub capture: Duration,
    pub paste: Option<Duration>,
    pub modifiers_released: Option<bool>,
    pub outcome: Outcome,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let strategy = match self.strategy {
            Some(ReadStrategy::Ax) => "ax",
            Some(ReadStrategy::SimulatedCopy) => "copia_simulada",
            None => "-",
        };
        write!(
            f,
            "app={} estrategia={} captura_ms={:.1} pegado_ms={} modificadores_sueltos={} resultado={:?}",
            self.bundle_id.as_deref().unwrap_or("-"),
            strategy,
            self.capture.as_secs_f64() * 1e3,
            self.paste
                .map_or("-".into(), |d| format!("{:.1}", d.as_secs_f64() * 1e3)),
            self.modifiers_released
                .map_or("-".into(), |b| b.to_string()),
            self.outcome,
        )
    }
}

/// Respaldo: simula ⌘C y detecta la copia por el `change_token`, no por el contenido.
fn read_by_copy(p: &Ports, report: &mut Report) -> Option<String> {
    let before = p.clipboard.change_token();
    report.modifiers_released = Some(p.keyboard.wait_modifiers_released(MODIFIER_TIMEOUT));
    if !p.keyboard.copy() {
        return None;
    }
    let start = Instant::now();
    while p.clipboard.change_token() == before {
        if start.elapsed() >= COPY_TIMEOUT {
            return None;
        }
        thread::sleep(COPY_POLL);
    }
    p.clipboard.read_text().filter(|s| !s.is_empty())
}

/// Captura la selección (AX y, si falla, copia simulada) y la reemplaza por su versión en mayúsculas.
pub fn run_uppercase(p: &Ports) -> Report {
    let start = Instant::now();
    let destination = p.focus.capture();
    let mut report = Report {
        bundle_id: destination.as_ref().and_then(|d| d.bundle_id.clone()),
        strategy: None,
        capture: Duration::ZERO,
        paste: None,
        modifiers_released: None,
        outcome: Outcome::NoDestination,
    };
    let Some(destination) = destination else {
        report.capture = start.elapsed();
        return report;
    };
    let text = match p.selection.read(&destination).filter(|s| !s.is_empty()) {
        Some(text) => Some((text, ReadStrategy::Ax)),
        None => read_by_copy(p, &mut report).map(|t| (t, ReadStrategy::SimulatedCopy)),
    };
    report.capture = start.elapsed();
    let Some((text, strategy)) = text else {
        report.outcome = Outcome::NoSelection;
        return report;
    };
    report.strategy = Some(strategy);

    let start = Instant::now();
    // ponytail: el clipboard del usuario se pierde; el snapshot/restauración llega en el ticket 04.
    report.outcome = if !p.clipboard.write_text(&text.to_uppercase()) {
        Outcome::ClipboardWriteFailed
    } else {
        // Si vence el timeout se pega igual: el evento lleva flags explícitas.
        report.modifiers_released = Some(p.keyboard.wait_modifiers_released(MODIFIER_TIMEOUT));
        if p.keyboard.paste() {
            Outcome::Pasted
        } else {
            Outcome::PasteFailed
        }
    };
    report.paste = Some(start.elapsed());
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fakes {
        selection: Option<String>,
        /// Lo que deja en el clipboard un ⌘C simulado; `None` = la app no copia nada.
        copied: Option<String>,
        clipboard: RefCell<Option<String>>,
        token: RefCell<u64>,
        copies: RefCell<u32>,
        pastes: RefCell<u32>,
    }

    impl Fakes {
        fn with_selection(s: Option<&str>) -> Self {
            Fakes {
                selection: s.map(String::from),
                copied: None,
                clipboard: RefCell::new(Some("original".into())),
                token: RefCell::new(7),
                copies: RefCell::new(0),
                pastes: RefCell::new(0),
            }
        }
    }

    impl FocusTracker for Fakes {
        fn capture(&self) -> Option<Destination> {
            Some(Destination {
                bundle_id: Some("com.apple.TextEdit".into()),
                pid: 42,
            })
        }
    }
    impl SelectionReader for Fakes {
        fn read(&self, _: &Destination) -> Option<String> {
            self.selection.clone()
        }
    }
    impl ClipboardStore for Fakes {
        fn read_text(&self) -> Option<String> {
            self.clipboard.borrow().clone()
        }
        fn write_text(&self, text: &str) -> bool {
            *self.clipboard.borrow_mut() = Some(text.into());
            *self.token.borrow_mut() += 1;
            true
        }
        fn change_token(&self) -> u64 {
            *self.token.borrow()
        }
    }
    impl KeyboardSimulator for Fakes {
        fn wait_modifiers_released(&self, _: Duration) -> bool {
            true
        }
        fn paste(&self) -> bool {
            *self.pastes.borrow_mut() += 1;
            true
        }
        fn copy(&self) -> bool {
            *self.copies.borrow_mut() += 1;
            if let Some(text) = &self.copied {
                self.write_text(text);
            }
            true
        }
    }

    fn run(f: &Fakes) -> Report {
        run_uppercase(&Ports {
            focus: f,
            selection: f,
            clipboard: f,
            keyboard: f,
        })
    }

    #[test]
    fn selection_por_ax_se_pega_en_mayusculas() {
        let f = Fakes::with_selection(Some("hola, ñandú"));
        let e = run(&f);
        assert_eq!(f.read_text().as_deref(), Some("HOLA, ÑANDÚ"));
        assert_eq!(*f.pastes.borrow(), 1);
        assert_eq!(*f.copies.borrow(), 0);
        assert_eq!(e.bundle_id.as_deref(), Some("com.apple.TextEdit"));
        assert_eq!(e.strategy, Some(ReadStrategy::Ax));
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn sin_ax_ni_copia_no_pega_ni_toca_el_clipboard() {
        for sel in [None, Some("")] {
            let f = Fakes::with_selection(sel);
            let e = run(&f);
            assert_eq!(f.read_text().as_deref(), Some("original"));
            // Se intentó la copia simulada, pero el token no cambió.
            assert_eq!(*f.copies.borrow(), 1);
            assert_eq!(*f.pastes.borrow(), 0);
            assert_eq!(e.strategy, None);
            assert_eq!(e.outcome, Outcome::NoSelection);
        }
    }

    #[test]
    fn ax_vacio_recurre_a_la_copia_simulada() {
        for sel in [None, Some("")] {
            let mut f = Fakes::with_selection(sel);
            f.copied = Some("desde chrome".into());
            let e = run(&f);
            assert_eq!(*f.copies.borrow(), 1);
            assert_eq!(f.read_text().as_deref(), Some("DESDE CHROME"));
            assert_eq!(*f.pastes.borrow(), 1);
            assert_eq!(e.strategy, Some(ReadStrategy::SimulatedCopy));
            assert_eq!(e.outcome, Outcome::Pasted);
        }
    }
}
