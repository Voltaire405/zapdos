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

/// Retardo por defecto entre el ⌘V y la restauración del clipboard (rango útil: 200–400 ms).
pub const RESTORE_DELAY: Duration = Duration::from_millis(300);

/// Restaura el snapshot al salir de ámbito, también ante errores o pánicos.
struct RestoreGuard<'a> {
    clipboard: &'a dyn ClipboardStore,
    snapshot: ClipboardSnapshot,
    delay: Duration,
}

impl Drop for RestoreGuard<'_> {
    fn drop(&mut self) {
        // El destino lee el clipboard de forma asíncrona tras el ⌘V: se espera antes de restaurar.
        std::thread::sleep(self.delay);
        self.clipboard.restore(&self.snapshot);
    }
}

/// Captura la selección por AX y la reemplaza por su versión en mayúsculas.
/// Tras pegar, espera `restore_delay` y deja el clipboard como estaba.
pub fn run_uppercase(p: &Ports, restore_delay: Duration) -> Report {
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
    // Antes de la captura: la copia simulada pisa el clipboard. El guard cubre todas las salidas.
    let mut restore = RestoreGuard {
        clipboard: p.clipboard,
        snapshot: p.clipboard.snapshot(),
        delay: Duration::ZERO,
    };
    let text = p.selection.read(&destination).filter(|s| !s.is_empty());
    report.capture = start.elapsed();
    let Some(text) = text else {
        report.outcome = Outcome::NoSelection;
        return report;
    };
    report.strategy = Some(ReadStrategy::Ax);

    let start = Instant::now();
    report.outcome = if !p.clipboard.write_text(&text.to_uppercase()) {
        Outcome::ClipboardWriteFailed
    } else {
        // Si vence el timeout se pega igual: el evento lleva flags explícitas.
        report.modifiers_released = Some(p.keyboard.wait_modifiers_released(MODIFIER_TIMEOUT));
        restore.delay = restore_delay;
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

    const TEXT: &str = "public.utf8-plain-text";

    /// Clipboard con texto enriquecido e imagen: lo que el usuario tenía copiado.
    fn original() -> ClipboardSnapshot {
        vec![
            vec![
                (TEXT.into(), b"original".to_vec()),
                ("public.rtf".into(), b"{\\rtf1 original}".to_vec()),
            ],
            vec![("public.png".into(), vec![0x89, b'P', b'N', b'G'])],
        ]
    }

    struct Fakes {
        selection: Option<String>,
        clipboard: RefCell<ClipboardSnapshot>,
        paste_ok: bool,
        /// Texto que había en el clipboard en cada ⌘V.
        pasted: RefCell<Vec<Option<String>>>,
    }

    impl Fakes {
        fn with_selection(s: Option<&str>) -> Self {
            Fakes {
                selection: s.map(String::from),
                clipboard: RefCell::new(original()),
                paste_ok: true,
                pasted: RefCell::new(vec![]),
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
            let items = self.clipboard.borrow();
            let (_, bytes) = items.first()?.iter().find(|(t, _)| t == TEXT)?;
            String::from_utf8(bytes.clone()).ok()
        }
        fn write_text(&self, text: &str) -> bool {
            *self.clipboard.borrow_mut() = vec![vec![(TEXT.into(), text.as_bytes().to_vec())]];
            true
        }
        fn snapshot(&self) -> ClipboardSnapshot {
            self.clipboard.borrow().clone()
        }
        fn restore(&self, snapshot: &ClipboardSnapshot) -> bool {
            *self.clipboard.borrow_mut() = snapshot.clone();
            true
        }
    }
    impl KeyboardSimulator for Fakes {
        fn wait_modifiers_released(&self, _: Duration) -> bool {
            true
        }
        fn paste(&self) -> bool {
            self.pasted.borrow_mut().push(self.read_text());
            self.paste_ok
        }
    }

    fn run(f: &Fakes) -> Report {
        run_uppercase(
            &Ports {
                focus: f,
                selection: f,
                clipboard: f,
                keyboard: f,
            },
            Duration::ZERO,
        )
    }

    #[test]
    fn selection_por_ax_se_pega_en_mayusculas_y_se_restaura_el_clipboard() {
        let f = Fakes::with_selection(Some("hola, ñandú"));
        let e = run(&f);
        assert_eq!(*f.pasted.borrow(), [Some("HOLA, ÑANDÚ".to_string())]);
        assert_eq!(*f.clipboard.borrow(), original());
        assert_eq!(e.bundle_id.as_deref(), Some("com.apple.TextEdit"));
        assert_eq!(e.strategy, Some(ReadStrategy::Ax));
        assert_eq!(e.outcome, Outcome::Pasted);
    }

    #[test]
    fn si_falla_el_pegado_el_clipboard_se_restaura_igual() {
        let mut f = Fakes::with_selection(Some("hola"));
        f.paste_ok = false;
        let e = run(&f);
        assert_eq!(e.outcome, Outcome::PasteFailed);
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn sin_seleccion_no_pega_ni_toca_el_clipboard() {
        for sel in [None, Some("")] {
            let f = Fakes::with_selection(sel);
            let e = run(&f);
            assert_eq!(*f.clipboard.borrow(), original());
            assert!(f.pasted.borrow().is_empty());
            assert_eq!(e.outcome, Outcome::NoSelection);
        }
    }
}
