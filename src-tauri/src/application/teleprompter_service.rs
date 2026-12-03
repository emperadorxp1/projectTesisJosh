//! Caso de uso del teleprompter: un guion abierto a la vez, estado canónico en Rust y
//! publicación de `script_position_changed` para todas las ventanas.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::application::publisher::Publisher;
use crate::application::teleprompter::Teleprompter;
use crate::domain::events::AppEvent;
use crate::domain::ports::EventSink;
use crate::domain::script::Script;
use crate::domain::teleprompter::{TeleprompterAction, TeleprompterState};
use crate::error::{AppError, AppResult};

/// Posición guardada de un guion (solo válida para su revisión).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedPosition {
    pub script_id: String,
    pub revision: i64,
    pub position: f64,
}

impl SavedPosition {
    pub fn key(script_id: &str) -> String {
        format!("teleprompter.position.{script_id}")
    }
}

pub struct TeleprompterService {
    engine: Mutex<Option<Teleprompter>>,
    publisher: Publisher,
}

impl TeleprompterService {
    pub fn new(sink: Arc<dyn EventSink>) -> Self {
        Self {
            engine: Mutex::new(None),
            publisher: Publisher::new(sink, "teleprompter"),
        }
    }

    fn engine(&self) -> MutexGuard<'_, Option<Teleprompter>> {
        match self.engine.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn publish(&self, state: &TeleprompterState) {
        self.publisher
            .publish(AppEvent::ScriptPositionChanged(state.clone()));
    }

    fn saved(state: &TeleprompterState) -> SavedPosition {
        SavedPosition {
            script_id: state.script_id.clone(),
            revision: state.revision,
            position: state.position,
        }
    }

    /// Abre un guion (sustituye al anterior) y restaura su posición guardada si es de la misma
    /// revisión. Devuelve la posición del guion anterior para guardarla.
    pub fn load(
        &self,
        script: &Script,
        saved: Option<SavedPosition>,
    ) -> (TeleprompterState, Option<SavedPosition>) {
        let now = Instant::now();
        let mut slot = self.engine();
        let previous = slot.as_mut().map(|t| {
            t.apply(&TeleprompterAction::Pause, now);
            Self::saved(&t.state(now))
        });
        let mut t = Teleprompter::new(script);
        if let Some(s) = saved.filter(|s| s.script_id == script.id) {
            t.restore(s.revision, s.position);
        }
        let state = t.state(now);
        *slot = Some(t);
        drop(slot);
        self.publish(&state);
        (state, previous)
    }

    pub fn state(&self) -> Option<TeleprompterState> {
        self.engine().as_ref().map(|t| t.state(Instant::now()))
    }

    /// Aplica una acción. Si la lectura queda parada (pausa, cambio de modo, navegación manual),
    /// devuelve la posición para guardarla.
    pub fn control(
        &self,
        action: &TeleprompterAction,
    ) -> AppResult<(TeleprompterState, Option<SavedPosition>)> {
        let now = Instant::now();
        let mut slot = self.engine();
        let t = slot
            .as_mut()
            .ok_or_else(|| AppError::Validation("no hay ningún guion abierto".into()))?;
        t.apply(action, now);
        let state = t.state(now);
        drop(slot);
        self.publish(&state);
        let save = (!state.playing).then(|| Self::saved(&state));
        Ok((state, save))
    }

    /// Comprobación periódica: detecta el final en modo temporizado y lo publica.
    pub fn tick(&self) -> Option<SavedPosition> {
        let now = Instant::now();
        let mut slot = self.engine();
        let t = slot.as_mut()?;
        if !t.tick(now) {
            return None;
        }
        let state = t.state(now);
        drop(slot);
        self.publish(&state);
        Some(Self::saved(&state))
    }

    /// Cierra el guion (p. ej. al borrarlo o al salir). Devuelve su posición para guardarla.
    pub fn close(&self, script_id: Option<&str>) -> Option<SavedPosition> {
        let now = Instant::now();
        let mut slot = self.engine();
        if script_id.is_some_and(|id| slot.as_ref().is_some_and(|t| t.script_id() != id)) {
            return None;
        }
        let mut t = slot.take()?;
        t.apply(&TeleprompterAction::Pause, now);
        Some(Self::saved(&t.state(now)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::events::EventEnvelope;
    use crate::domain::script::Section;
    use crate::domain::teleprompter::TeleprompterMode;

    #[derive(Default)]
    struct MemorySink(Mutex<Vec<EventEnvelope>>);
    impl EventSink for MemorySink {
        fn emit(&self, e: &EventEnvelope) {
            self.0.lock().unwrap().push(e.clone());
        }
    }

    fn script(id: &str, revision: i64) -> Script {
        Script {
            id: id.into(),
            title: "T".into(),
            language: "es".into(),
            target_minutes: None,
            revision,
            sections: vec![Section {
                id: "a".into(),
                title: "A".into(),
                content: "uno dos tres cuatro cinco seis".into(),
            }],
        }
    }

    #[test]
    fn publishes_versioned_events_and_saves_when_stopped() {
        let sink = Arc::new(MemorySink::default());
        let svc = TeleprompterService::new(sink.clone());
        assert!(
            svc.control(&TeleprompterAction::Start).is_err(),
            "sin guion"
        );

        let (state, prev) = svc.load(&script("s1", 1), None);
        assert_eq!((state.position, prev), (0.0, None));
        let (_, save) = svc.control(&TeleprompterAction::Step { delta: 3 }).unwrap();
        assert_eq!(save.unwrap().position, 3.0, "navegación manual: se guarda");
        svc.control(&TeleprompterAction::SetMode {
            mode: TeleprompterMode::Timed,
        })
        .unwrap();
        let (st, save) = svc.control(&TeleprompterAction::Start).unwrap();
        assert!(st.playing && save.is_none(), "en marcha no se guarda");
        let (_, save) = svc.control(&TeleprompterAction::Pause).unwrap();
        assert!(save.is_some());

        let events = sink.0.lock().unwrap();
        assert!(
            events
                .iter()
                .all(|e| e.event.name() == "script_position_changed")
        );
        assert!(
            events
                .windows(2)
                .all(|w| w[1].sequence == w[0].sequence + 1)
        );
        assert_eq!(events[0].session_id, "teleprompter");
    }

    #[test]
    fn load_restores_matching_revision_and_returns_previous() {
        let svc = TeleprompterService::new(Arc::new(MemorySink::default()));
        let saved = SavedPosition {
            script_id: "s1".into(),
            revision: 2,
            position: 4.0,
        };
        let (st, _) = svc.load(&script("s1", 2), Some(saved.clone()));
        assert_eq!(st.position, 4.0);
        let (st, prev) = svc.load(&script("s2", 1), Some(saved));
        assert_eq!(st.position, 0.0, "posición de otro guion: se ignora");
        assert_eq!(prev.unwrap().script_id, "s1");
        assert!(
            svc.close(Some("s1")).is_none(),
            "solo cierra el guion abierto"
        );
        assert_eq!(svc.close(Some("s2")).unwrap().script_id, "s2");
        assert!(svc.state().is_none());
    }
}
