//! Fase 0: captura → transformación → pegado, sin LLM ni UI.

use crate::ports::*;
use std::fmt;
use std::time::{Duration, Instant};

/// Cuánto se espera a que el usuario suelte los modificadores del atajo.
pub const MODIFIER_TIMEOUT: Duration = Duration::from_millis(500);

pub struct Ports<'a> {
    pub focus: &'a dyn FocusTracker,
    pub selection: &'a dyn SelectionReader,
    pub clipboard: &'a dyn ClipboardStore,
    pub keyboard: &'a dyn KeyboardSimulator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadStrategy {
    Ax,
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

/// Captura la selección por AX y la reemplaza por su versión en mayúsculas.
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
    let text = p.selection.read(&destination).filter(|s| !s.is_empty());
    report.capture = start.elapsed();
    let Some(text) = text else {
        report.outcome = Outcome::NoSelection;
        return report;
    };
    report.strategy = Some(ReadStrategy::Ax);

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
        clipboard: RefCell<Option<String>>,
        pastes: RefCell<u32>,
    }

    impl Fakes {
        fn with_selection(s: Option<&str>) -> Self {
            Fakes {
                selection: s.map(String::from),
                clipboard: RefCell::new(Some("original".into())),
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
            true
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
        assert_eq!(e.bundle_id.as_deref(), Some("com.apple.TextEdit"));
        assert_eq!(e.strategy, Some(ReadStrategy::Ax));
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn sin_seleccion_no_pega_ni_toca_el_clipboard() {
        for sel in [None, Some("")] {
            let f = Fakes::with_selection(sel);
            let e = run(&f);
            assert_eq!(f.read_text().as_deref(), Some("original"));
            assert_eq!(*f.pastes.borrow(), 0);
            assert_eq!(e.outcome, Outcome::NoSelection);
        }
    }
}
