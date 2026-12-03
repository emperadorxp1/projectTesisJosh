//! Orquestación del modo híbrido: aplica la máquina de estados, ejecuta sus efectos sobre el
//! teleprompter y el asistente, y publica `hybrid_state_changed`. Nunca toca la captura.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use super::machine::{Effect, HybridMachine, Input};
use crate::application::assistant::service::AssistantService;
use crate::application::publisher::Publisher;
use crate::application::teleprompter_service::TeleprompterService;
use crate::domain::assistant::AnswerStatus;
use crate::domain::events::{AppEvent, AudioSourceKind, EventEnvelope, SessionStatus};
use crate::domain::hybrid::{HybridAction, HybridState};
use crate::domain::ports::EventSink;
use crate::domain::teleprompter::TeleprompterAction;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

pub struct HybridService {
    machine: Mutex<HybridMachine>,
    last: Mutex<Option<HybridState>>,
    publisher: Publisher,
    teleprompter: Arc<TeleprompterService>,
    /// El asistente publica a través de un `HybridFeed` de este servicio: referencia débil para
    /// no crear un ciclo.
    assistant: OnceLock<Weak<AssistantService>>,
}

impl HybridService {
    pub fn new(sink: Arc<dyn EventSink>, teleprompter: Arc<TeleprompterService>) -> Self {
        Self {
            machine: Mutex::new(HybridMachine::default()),
            last: Mutex::new(None),
            publisher: Publisher::new(sink, "hybrid"),
            teleprompter,
            assistant: OnceLock::new(),
        }
    }

    pub fn set_assistant(&self, assistant: &Arc<AssistantService>) {
        let _ = self.assistant.set(Arc::downgrade(assistant));
    }

    fn assistant(&self) -> Option<Arc<AssistantService>> {
        self.assistant.get().and_then(Weak::upgrade)
    }

    pub fn state(&self) -> HybridState {
        lock(&self.machine).state()
    }

    pub fn is_active(&self) -> bool {
        lock(&self.machine).is_active()
    }

    pub fn set_auto_pause(&self, on: bool) {
        self.apply(Input::SetAutoPause(on));
    }

    /// Empieza la sesión: las preguntas detectadas ya no se responden solas, las pide la máquina.
    pub fn start(&self) {
        if let Some(a) = self.assistant() {
            a.set_auto_answer(false);
        }
        self.apply(Input::Start);
    }

    /// Termina la sesión (también si la captura se detiene por otra vía).
    pub fn finish(&self) {
        let was_active = self.is_active();
        self.apply(Input::Finish);
        if was_active && let Some(a) = self.assistant() {
            a.set_auto_answer(true);
        }
    }

    pub fn control(&self, action: &HybridAction) -> HybridState {
        let input = match action {
            HybridAction::Resume => Input::Resume,
            HybridAction::Dismiss { question_id } => Input::Dismiss(*question_id),
            HybridAction::AnswerNext => Input::AnswerNext,
            HybridAction::Retry => Input::Retry,
        };
        self.apply(input)
    }

    /// El usuario pausó o reanudó el teleprompter desde sus controles.
    pub fn on_teleprompter(&self, playing: bool) {
        if self.is_active() {
            self.apply(Input::TeleprompterPlaying(playing));
        }
    }

    pub fn apply(&self, input: Input) -> HybridState {
        let effects = lock(&self.machine).apply(input);
        // Los efectos se ejecutan sin el cerrojo: pueden volver a entrar (p. ej. un fallo).
        for e in effects {
            self.run(e);
        }
        let state = self.state();
        self.publish_if_changed(&state);
        state
    }

    fn publish_if_changed(&self, state: &HybridState) {
        let mut last = lock(&self.last);
        if last.as_ref() != Some(state) {
            *last = Some(state.clone());
            drop(last);
            self.publisher
                .publish(AppEvent::HybridStateChanged(state.clone()));
        }
    }

    fn run(&self, effect: Effect) {
        match effect {
            Effect::PauseTeleprompter => {
                if self.teleprompter.state().is_some_and(|s| s.playing) {
                    let _ = self.teleprompter.control(&TeleprompterAction::Pause);
                }
            }
            Effect::ResumeTeleprompter => {
                if self.teleprompter.state().is_some_and(|s| !s.playing) {
                    // `Resume` recoloca el seguidor de voz en el cursor guardado.
                    let _ = self.teleprompter.control(&TeleprompterAction::Resume);
                }
            }
            Effect::Answer(id) => {
                let result = match self.assistant() {
                    Some(a) => a.answer_detected(id).map_err(|e| e.to_string()),
                    None => Err("el asistente no está disponible".to_string()),
                };
                if let Err(message) = result {
                    self.apply(Input::AnswerFinished {
                        id,
                        status: AnswerStatus::Failed,
                        message: Some(message),
                    });
                }
            }
            Effect::Cancel(id) => {
                if let Some(a) = self.assistant() {
                    a.cancel(id);
                }
            }
        }
    }

    /// Eventos del asistente y de la captura.
    pub fn on_event(&self, event: &AppEvent) {
        let input = match event {
            AppEvent::QuestionDetected(q) if q.source == Some(AudioSourceKind::RemoteAudio) => {
                Input::Question {
                    id: q.question_id,
                    text: q.text.clone(),
                }
            }
            AppEvent::AnswerDelta(d) => Input::AnswerStarted(d.question_id),
            AppEvent::AnswerCompleted(c) => Input::AnswerFinished {
                id: c.question_id,
                status: c.status,
                message: c.message.clone(),
            },
            AppEvent::SessionStatus {
                status: SessionStatus::Stopped,
                ..
            } => {
                self.finish();
                return;
            }
            _ => return,
        };
        if self.is_active() {
            self.apply(input);
        }
    }
}

/// Envía los eventos a la interfaz y los pasa a la sesión híbrida.
pub struct HybridFeed {
    inner: Arc<dyn EventSink>,
    hybrid: Arc<HybridService>,
}

impl HybridFeed {
    pub fn new(inner: Arc<dyn EventSink>, hybrid: Arc<HybridService>) -> Self {
        Self { inner, hybrid }
    }
}

impl EventSink for HybridFeed {
    fn emit(&self, envelope: &EventEnvelope) {
        self.inner.emit(envelope);
        self.hybrid.on_event(&envelope.event);
    }
}
