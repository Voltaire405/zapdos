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
    /// Desglose de la captura por etapa, en orden.
    pub stages: Vec<(&'static str, Duration)>,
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
        )?;
        for (i, (name, d)) in self.stages.iter().enumerate() {
            let sep = if i == 0 { " etapas=" } else { "," };
            write!(f, "{sep}{name}:{:.1}", d.as_secs_f64() * 1e3)?;
        }
        Ok(())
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
        thread::sleep(self.delay);
        self.clipboard.restore(&self.snapshot);
    }
}

/// Respaldo: simula ⌘C y detecta la copia por el `change_token`, no por el contenido.
fn read_by_copy(p: &Ports, report: &mut Report) -> Option<String> {
    let before = p.clipboard.change_token();
    let t = Instant::now();
    report.modifiers_released = Some(p.keyboard.wait_modifiers_released(MODIFIER_TIMEOUT));
    report.stages.push(("espera_mods", t.elapsed()));
    if !p.keyboard.copy() {
        return None;
    }
    let start = Instant::now();
    while p.clipboard.change_token() == before {
        if start.elapsed() >= COPY_TIMEOUT {
            report.stages.push(("copia", start.elapsed()));
            return None;
        }
        thread::sleep(COPY_POLL);
    }
    report.stages.push(("copia", start.elapsed()));
    p.clipboard.read_text().filter(|s| !s.is_empty())
}

/// Captura la selección (AX y, si falla, copia simulada) y la reemplaza por su versión en mayúsculas.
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
        stages: Vec::new(),
        outcome: Outcome::NoDestination,
    };
    let Some(destination) = destination else {
        report.capture = start.elapsed();
        return report;
    };
    // Antes de la captura: la copia simulada pisa el clipboard. El guard cubre todas las salidas.
    let t = Instant::now();
    let mut restore = RestoreGuard {
        clipboard: p.clipboard,
        snapshot: p.clipboard.snapshot(),
        delay: Duration::ZERO,
    };
    report.stages.push(("snapshot", t.elapsed()));
    let t = Instant::now();
    let ax = p.selection.read(&destination).filter(|s| !s.is_empty());
    report.stages.push(("ax", t.elapsed()));
    let text = match ax {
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
        /// Lo que deja en el clipboard un ⌘C simulado; `None` = la app no copia nada.
        copied: Option<String>,
        clipboard: RefCell<ClipboardSnapshot>,
        token: RefCell<u64>,
        copies: RefCell<u32>,
        paste_ok: bool,
        /// Texto que había en el clipboard en cada ⌘V.
        pasted: RefCell<Vec<Option<String>>>,
    }

    impl Fakes {
        fn with_selection(s: Option<&str>) -> Self {
            Fakes {
                selection: s.map(String::from),
                copied: None,
                clipboard: RefCell::new(original()),
                token: RefCell::new(7),
                copies: RefCell::new(0),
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
            *self.token.borrow_mut() += 1;
            true
        }
        fn snapshot(&self) -> ClipboardSnapshot {
            self.clipboard.borrow().clone()
        }
        fn restore(&self, snapshot: &ClipboardSnapshot) -> bool {
            *self.clipboard.borrow_mut() = snapshot.clone();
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
            self.pasted.borrow_mut().push(self.read_text());
            self.paste_ok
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
        assert_eq!(*f.copies.borrow(), 0);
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
    fn copia_simulada_vacia_restaura_el_clipboard_sin_pegar() {
        let mut f = Fakes::with_selection(None);
        f.copied = Some(String::new());
        let e = run(&f);
        assert_eq!(e.outcome, Outcome::NoSelection);
        assert!(f.pasted.borrow().is_empty());
        assert_eq!(*f.clipboard.borrow(), original());
    }

    #[test]
    fn sin_ax_ni_copia_no_pega_ni_toca_el_clipboard() {
        for sel in [None, Some("")] {
            let f = Fakes::with_selection(sel);
            let e = run(&f);
            assert_eq!(*f.clipboard.borrow(), original());
            // Se intentó la copia simulada, pero el token no cambió.
            assert_eq!(*f.copies.borrow(), 1);
            assert!(f.pasted.borrow().is_empty());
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
            assert_eq!(*f.pasted.borrow(), [Some("DESDE CHROME".to_string())]);
            assert_eq!(*f.clipboard.borrow(), original());
            assert_eq!(e.strategy, Some(ReadStrategy::SimulatedCopy));
            assert_eq!(e.outcome, Outcome::Pasted);
        }
    }
}
