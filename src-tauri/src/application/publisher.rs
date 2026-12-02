//! Publica eventos de una sesión con secuencia monotónica, desde cualquier hilo.

use std::sync::{Arc, Mutex};

use crate::domain::events::{AppEvent, EventSequencer};
use crate::domain::ports::EventSink;

pub struct Publisher {
    sink: Arc<dyn EventSink>,
    sequencer: Mutex<EventSequencer>,
}

impl Publisher {
    pub fn new(sink: Arc<dyn EventSink>, session_id: impl Into<String>) -> Self {
        Self {
            sink,
            sequencer: Mutex::new(EventSequencer::new(session_id)),
        }
    }

    pub fn publish(&self, event: AppEvent) {
        let envelope = match self.sequencer.lock() {
            Ok(mut s) => s.wrap(event),
            Err(poisoned) => poisoned.into_inner().wrap(event),
        };
        self.sink.emit(&envelope);
    }
}
