//! Caso de uso del teleprompter: un guion abierto a la vez, estado canónico en Rust y
//! publicación de `script_position_changed` para todas las ventanas.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::application::publisher::Publisher;
use crate::application::teleprompter::Teleprompter;
use crate::application::voice::tracker::{TrackerConfig, Update, VoiceTracker};
use crate::domain::events::{AppEvent, AudioSourceKind, EventEnvelope, SessionStatus};
use crate::domain::ports::EventSink;
use crate::domain::script::{Script, words};
use crate::domain::teleprompter::{TeleprompterAction, TeleprompterMode, TeleprompterState};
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
    /// Seguidor de voz del guion abierto. Orden de bloqueo: `engine` y luego `tracker`.
    tracker: Mutex<Option<VoiceTracker>>,
    /// Hay una captura en marcha (la informa `VoiceFeed`).
    listening: AtomicBool,
    publisher: Publisher,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Acciones tras las que el seguidor de voz debe partir de la posición elegida a mano.
fn repositions(action: &TeleprompterAction) -> bool {
    matches!(
        action,
        TeleprompterAction::Restart
            | TeleprompterAction::NextSection
            | TeleprompterAction::PrevSection
            | TeleprompterAction::Step { .. }
            | TeleprompterAction::Seek { .. }
            | TeleprompterAction::SetMode { .. }
            | TeleprompterAction::Start
            | TeleprompterAction::Resume
    )
}

impl TeleprompterService {
    pub fn new(sink: Arc<dyn EventSink>) -> Self {
        Self {
            engine: Mutex::new(None),
            tracker: Mutex::new(None),
            listening: AtomicBool::new(false),
            publisher: Publisher::new(sink, "teleprompter"),
        }
    }

    fn engine(&self) -> MutexGuard<'_, Option<Teleprompter>> {
        lock(&self.engine)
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
        let all_words: Vec<String> = script
            .sections
            .iter()
            .flat_map(|s| words(&s.content))
            .collect();
        let mut tracker = VoiceTracker::new(&all_words, TrackerConfig::default());
        tracker.set_word(state.position as usize);
        *slot = Some(t);
        *lock(&self.tracker) = Some(tracker);
        drop(slot);
        let state = self.decorate(state);
        self.publish(&state);
        (state, previous)
    }

    pub fn state(&self) -> Option<TeleprompterState> {
        let state = self.engine().as_ref().map(|t| t.state(Instant::now()))?;
        Some(self.decorate(state))
    }

    /// Añade al estado del motor lo que solo sabe el servicio. No llamar con `engine` bloqueado.
    fn decorate(&self, mut state: TeleprompterState) -> TeleprompterState {
        let voice = state.mode == TeleprompterMode::Voice;
        state.listening = voice && self.listening.load(Ordering::SeqCst);
        state.searching = voice
            && lock(&self.tracker)
                .as_ref()
                .is_some_and(|t| t.is_expanded());
        state
    }

    /// La captura empezó o terminó: se publica para que la interfaz lo muestre.
    pub fn set_listening(&self, on: bool) {
        if self.listening.swap(on, Ordering::SeqCst) != on
            && let Some(state) = self.state()
        {
            self.publish(&state);
        }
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
        if let Some(tracker) = lock(&self.tracker).as_mut() {
            if matches!(action, TeleprompterAction::Resync) {
                tracker.resync();
            } else if repositions(action) {
                tracker.set_word(state.position as usize);
            }
        }
        drop(slot);
        let state = self.decorate(state);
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
        let state = self.decorate(state);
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
        *lock(&self.tracker) = None;
        t.apply(&TeleprompterAction::Pause, now);
        Some(Self::saved(&t.state(now)))
    }
}

impl TeleprompterService {
    /// Modo voz: procesa una transcripción. Solo el micrófono local mueve el cursor, y solo con
    /// el teleprompter en modo voz y en marcha.
    pub fn on_transcript(
        &self,
        source: AudioSourceKind,
        segment: &str,
        text: &str,
        is_final: bool,
    ) {
        if source != AudioSourceKind::LocalMic {
            return;
        }
        let now = Instant::now();
        let mut slot = self.engine();
        let Some(t) = slot.as_mut() else { return };
        if t.mode() != TeleprompterMode::Voice || !t.is_playing() {
            return;
        }
        let before = t.state(now);
        let update = {
            let mut tracker = lock(&self.tracker);
            let Some(tracker) = tracker.as_mut() else {
                return;
            };
            if is_final {
                tracker.on_final(segment, text)
            } else {
                tracker.on_partial(segment, text)
            }
        };
        let publish = match update {
            Some(Update::Moved { word, confidence }) => {
                t.set_voice_position(Some(word), confidence, now);
                true
            }
            Some(Update::Held { confidence }) => {
                t.set_voice_position(None, confidence, now);
                // Solo se publica si la confianza cambia de forma apreciable.
                before
                    .confidence
                    .is_none_or(|c| (c - confidence).abs() >= 0.15)
            }
            None => false,
        };
        let state = t.state(now);
        drop(slot);
        let state = self.decorate(state);
        if publish {
            self.publish(&state);
        }
    }
}

/// Envía los eventos a la interfaz y además pasa las transcripciones al teleprompter.
pub struct VoiceFeed {
    inner: Arc<dyn EventSink>,
    teleprompter: Arc<TeleprompterService>,
}

impl VoiceFeed {
    pub fn new(inner: Arc<dyn EventSink>, teleprompter: Arc<TeleprompterService>) -> Self {
        Self {
            inner,
            teleprompter,
        }
    }
}

impl EventSink for VoiceFeed {
    fn emit(&self, envelope: &EventEnvelope) {
        self.inner.emit(envelope);
        let (segment, is_final) = match &envelope.event {
            AppEvent::SessionStatus { status, .. } => {
                let on = matches!(status, SessionStatus::Running | SessionStatus::Reconnecting);
                self.teleprompter.set_listening(on);
                return;
            }
            AppEvent::TranscriptPartial(s) => (s, false),
            AppEvent::TranscriptFinal(s) => (s, true),
            _ => return,
        };
        self.teleprompter.on_transcript(
            segment.source,
            &segment.segment_id,
            &segment.text,
            is_final,
        );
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

    fn voice_script() -> Script {
        Script {
            id: "v".into(),
            title: "V".into(),
            language: "es".into(),
            target_minutes: None,
            revision: 1,
            sections: vec![
                Section {
                    id: "a".into(),
                    title: "A".into(),
                    content: "buenos días a todos los miembros del jurado".into(),
                },
                Section {
                    id: "b".into(),
                    title: "B".into(),
                    content: "hoy presento mi trabajo de tesis sobre reuniones".into(),
                },
            ],
        }
    }

    fn segment(
        source: AudioSourceKind,
        id: &str,
        text: &str,
    ) -> crate::domain::events::TranscriptSegment {
        crate::domain::events::TranscriptSegment {
            segment_id: id.into(),
            source,
            start_ms: 0,
            end_ms: 0,
            text: text.into(),
        }
    }

    #[test]
    fn voice_mode_follows_only_the_local_mic() {
        let sink = Arc::new(MemorySink::default());
        let svc = Arc::new(TeleprompterService::new(sink.clone()));
        svc.load(&voice_script(), None);
        let feed = VoiceFeed::new(Arc::new(MemorySink::default()), svc.clone());
        let seq = std::cell::RefCell::new(crate::domain::events::EventSequencer::new("captura"));
        let say = |source, id: &str, text: &str| {
            feed.emit(
                &seq.borrow_mut()
                    .wrap(AppEvent::TranscriptFinal(segment(source, id, text))),
            );
        };

        // Fuera del modo voz, la voz no mueve el cursor.
        say(AudioSourceKind::LocalMic, "m-1", "buenos días a todos");
        assert_eq!(svc.state().unwrap().position, 0.0);

        svc.control(&TeleprompterAction::SetMode {
            mode: TeleprompterMode::Voice,
        })
        .unwrap();
        svc.control(&TeleprompterAction::Start).unwrap();
        // La voz remota nunca mueve el cursor.
        say(
            AudioSourceKind::RemoteAudio,
            "r-1",
            "buenos días a todos los miembros del jurado",
        );
        assert_eq!(svc.state().unwrap().position, 0.0);

        say(
            AudioSourceKind::LocalMic,
            "m-2",
            "buenos días a todos los miembros",
        );
        let st = svc.state().unwrap();
        assert_eq!((st.section, st.word), (0, 6));
        assert!(st.confidence.unwrap() > 0.5);
        say(
            AudioSourceKind::LocalMic,
            "m-3",
            "del jurado hoy presento mi trabajo",
        );
        let st = svc.state().unwrap();
        assert_eq!(
            (st.section, st.word),
            (1, 4),
            "sigue en la sección siguiente"
        );

        // La captura informa de si escucha; tras resincronizar, se busca.
        assert!(!svc.state().unwrap().listening);
        feed.emit(&seq.borrow_mut().wrap(AppEvent::SessionStatus {
            status: SessionStatus::Running,
            demo: false,
        }));
        assert!(svc.state().unwrap().listening);
        svc.control(&TeleprompterAction::Resync).unwrap();
        assert!(svc.state().unwrap().searching);
        say(
            AudioSourceKind::LocalMic,
            "m-5",
            "hoy presento mi trabajo de tesis",
        );
        assert!(
            !svc.state().unwrap().searching,
            "encontrada la posición, deja de buscar"
        );
        feed.emit(&seq.borrow_mut().wrap(AppEvent::SessionStatus {
            status: SessionStatus::Stopped,
            demo: false,
        }));
        assert!(!svc.state().unwrap().listening);

        // En pausa, la voz no mueve el cursor.
        svc.control(&TeleprompterAction::Pause).unwrap();
        say(AudioSourceKind::LocalMic, "m-4", "de tesis sobre reuniones");
        assert_eq!(svc.state().unwrap().word, 6, "sigue tras «tesis»");
        assert!(
            sink.0
                .lock()
                .unwrap()
                .iter()
                .all(|e| e.event.name() == "script_position_changed")
        );
    }

    #[test]
    fn manual_navigation_resyncs_the_voice_tracker() {
        let svc = TeleprompterService::new(Arc::new(MemorySink::default()));
        svc.load(&voice_script(), None);
        svc.control(&TeleprompterAction::SetMode {
            mode: TeleprompterMode::Voice,
        })
        .unwrap();
        svc.control(&TeleprompterAction::Start).unwrap();
        svc.control(&TeleprompterAction::NextSection).unwrap();
        svc.on_transcript(
            AudioSourceKind::LocalMic,
            "m-1",
            "hoy presento mi trabajo",
            true,
        );
        let st = svc.state().unwrap();
        assert_eq!((st.section, st.word), (1, 4));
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
