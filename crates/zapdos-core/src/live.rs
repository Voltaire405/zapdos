//! La única Invocación viva: en vuelo (stream activo) o con su resultado pendiente.
//! Un atajo de comando en vuelo se ignora; con un resultado pendiente, lo descarta.

use crate::invocation::Action;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};

/// Lo que recibe el hilo de una Invocación nueva.
pub struct Ticket {
    pub id: u64,
    pub cancel: Arc<AtomicBool>,
    /// `true` mientras el stream está activo; la vista lo baja al pedir la acción.
    pub streaming: Arc<AtomicBool>,
    pub actions: mpsc::Receiver<Action>,
}

struct Slot {
    id: u64,
    cancel: Arc<AtomicBool>,
    streaming: Arc<AtomicBool>,
    tx: mpsc::Sender<Action>,
}

#[derive(Default)]
pub struct Live {
    slot: Mutex<Option<Slot>>,
    next_id: Mutex<u64>,
    /// Lo toma cada hilo durante toda su Invocación: la siguiente no captura hasta que la
    /// anterior haya terminado (y restaurado el clipboard).
    turn: Mutex<()>,
}

impl Live {
    /// Atajo de comando: `None` si hay un stream en vuelo. Si hay un resultado pendiente,
    /// lo descarta y lo reemplaza.
    pub fn begin(&self) -> Option<Ticket> {
        let mut slot = self.slot();
        if let Some(old) = &*slot {
            if old.streaming.load(Ordering::Relaxed) {
                return None;
            }
            old.cancel.store(true, Ordering::Relaxed);
            let _ = old.tx.send(Action::Cancel);
        }
        let id = {
            let mut next = self.next_id.lock().unwrap_or_else(|e| e.into_inner());
            *next += 1;
            *next
        };
        let (tx, actions) = mpsc::channel();
        let ticket = Ticket {
            id,
            cancel: Arc::default(),
            streaming: Arc::new(AtomicBool::new(true)),
            actions,
        };
        *slot = Some(Slot {
            id,
            cancel: ticket.cancel.clone(),
            streaming: ticket.streaming.clone(),
            tx,
        });
        Some(ticket)
    }

    /// Envía la acción del usuario a la Invocación viva; `false` si no hay ninguna.
    /// `Cancel` también corta el stream.
    pub fn send(&self, action: Action) -> bool {
        let slot = self.slot();
        let Some(live) = &*slot else {
            return false;
        };
        if action == Action::Cancel {
            live.cancel.store(true, Ordering::Relaxed);
        }
        live.tx.send(action).is_ok()
    }

    /// Hay una Invocación en vuelo o con resultado pendiente.
    pub fn is_live(&self) -> bool {
        self.slot().is_some()
    }

    /// Hay un stream en vuelo.
    pub fn is_streaming(&self) -> bool {
        self.slot()
            .as_ref()
            .is_some_and(|s| s.streaming.load(Ordering::Relaxed))
    }

    /// El hilo de la Invocación `id` terminó: solo libera el hueco si sigue siendo suyo.
    pub fn end(&self, id: u64) {
        let mut slot = self.slot();
        if slot.as_ref().is_some_and(|s| s.id == id) {
            *slot = None;
        }
    }

    /// Espera a que termine la Invocación anterior.
    pub fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn slot(&self) -> MutexGuard<'_, Option<Slot>> {
        self.slot.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_atajo_de_comando_en_vuelo_se_ignora() {
        let live = Live::default();
        let a = live.begin().unwrap();
        assert!(live.begin().is_none());
        assert!(!a.cancel.load(Ordering::Relaxed));
        assert!(a.actions.try_recv().is_err());
    }

    #[test]
    fn la_siguiente_invocacion_descarta_el_resultado_pendiente() {
        let live = Live::default();
        let a = live.begin().unwrap();
        a.streaming.store(false, Ordering::Relaxed); // resultado listo, pendiente
        let b = live.begin().unwrap();
        assert_eq!(a.actions.try_recv(), Ok(Action::Cancel));
        assert!(a.cancel.load(Ordering::Relaxed));
        // El hilo viejo termina después: no libera el hueco de la nueva.
        live.end(a.id);
        assert!(live.send(Action::Primary));
        assert_eq!(b.actions.try_recv(), Ok(Action::Primary));
        live.end(b.id);
        assert!(!live.is_live());
    }
}
