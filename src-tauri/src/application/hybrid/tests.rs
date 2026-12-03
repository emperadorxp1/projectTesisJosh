//! Prueba E2E simulada del modo híbrido: micrófono y audio remoto a la vez por la misma cadena de
//! sinks que la app (`AssistantFeed(HybridFeed(VoiceFeed(…)))`), con el modelo de lenguaje
//! simulado. Sin audio, red ni coste.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::service::{HybridFeed, HybridService};
use crate::application::assistant::service::{AssistantFeed, AssistantService};
use crate::application::teleprompter_service::{TeleprompterService, VoiceFeed};
use crate::domain::events::{
    AppEvent, AudioSourceKind, EventEnvelope, EventSequencer, SessionStatus, TranscriptSegment,
};
use crate::domain::hybrid::{HybridAction, HybridPhase, HybridQuestionStatus};
use crate::domain::ports::EventSink;
use crate::domain::script::{Script, Section};
use crate::domain::teleprompter::{TeleprompterAction, TeleprompterMode};
use crate::infrastructure::llm::fake::FakeLanguageModel;

#[derive(Default)]
struct MemorySink(Mutex<Vec<AppEvent>>);

impl EventSink for MemorySink {
    fn emit(&self, envelope: &EventEnvelope) {
        self.0.lock().unwrap().push(envelope.event.clone());
    }
}

fn script() -> Script {
    Script {
        id: "s".into(),
        title: "Tesis".into(),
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

const Q1: &str = r#"{"is_question":true,"question":"¿Por qué elegiste Rust?","requires_response":true,"confidence":0.95,"category":"technical"}"#;
const Q2: &str = r#"{"is_question":true,"question":"¿Cuánto tiempo duró el proyecto?","requires_response":true,"confidence":0.9,"category":"experience"}"#;

struct World {
    ui: Arc<MemorySink>,
    llm: Arc<FakeLanguageModel>,
    teleprompter: Arc<TeleprompterService>,
    hybrid: Arc<HybridService>,
    assistant: Arc<AssistantService>,
    capture: Arc<dyn EventSink>,
    seq: RefCell<EventSequencer>,
}

impl World {
    fn new(auto_pause: bool) -> Self {
        let ui = Arc::new(MemorySink::default());
        let teleprompter = Arc::new(TeleprompterService::new(ui.clone()));
        let hybrid = Arc::new(HybridService::new(ui.clone(), teleprompter.clone()));
        let assistant = Arc::new(AssistantService::new(Arc::new(HybridFeed::new(
            ui.clone(),
            hybrid.clone(),
        ))));
        hybrid.set_assistant(&assistant);
        let llm = Arc::new(FakeLanguageModel {
            delay: Duration::from_millis(20),
            ..Default::default()
        });
        assistant.set_llm(Some(llm.clone()));
        let capture: Arc<dyn EventSink> = Arc::new(AssistantFeed::new(
            Arc::new(HybridFeed::new(
                Arc::new(VoiceFeed::new(ui.clone(), teleprompter.clone())),
                hybrid.clone(),
            )),
            assistant.clone(),
        ));

        // Lo que hace `start_hybrid`: guion abierto, modo voz en marcha y sesión iniciada.
        teleprompter.load(&script(), None);
        teleprompter
            .control(&TeleprompterAction::SetMode {
                mode: TeleprompterMode::Voice,
            })
            .unwrap();
        teleprompter.control(&TeleprompterAction::Start).unwrap();
        hybrid.set_auto_pause(auto_pause);
        hybrid.start();
        Self {
            ui,
            llm,
            teleprompter,
            hybrid,
            assistant,
            capture,
            seq: RefCell::new(EventSequencer::new("captura")),
        }
    }

    fn emit(&self, event: AppEvent) {
        let env = self.seq.borrow_mut().wrap(event);
        self.capture.emit(&env);
    }

    fn say(&self, source: AudioSourceKind, id: &str, at_ms: u64, text: &str) {
        self.emit(AppEvent::TranscriptFinal(TranscriptSegment {
            segment_id: id.into(),
            source,
            start_ms: at_ms,
            end_ms: at_ms + 1_000,
            text: text.into(),
        }));
    }

    fn cursor(&self) -> (usize, usize) {
        let s = self.teleprompter.state().unwrap();
        (s.section, s.word)
    }

    fn wait(&self, what: &str, pred: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !pred(self) {
            assert!(
                Instant::now() < deadline,
                "tiempo agotado esperando: {what}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn published_phases(&self) -> Vec<HybridPhase> {
        self.ui
            .0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                AppEvent::HybridStateChanged(s) => Some(s.phase),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn remote_question_pauses_answers_and_resumes_at_the_same_word() {
    let w = World::new(true);
    assert_eq!(w.hybrid.state().phase, HybridPhase::Presenting);

    // El micrófono mueve el cursor mientras se expone.
    w.say(
        AudioSourceKind::LocalMic,
        "m-1",
        0,
        "buenos días a todos los miembros",
    );
    assert_eq!(w.cursor(), (0, 6));

    // Pregunta remota: el guion se congela y la captura sigue (nadie la detiene).
    w.llm.push_completion(Ok(Q1.into()));
    w.llm.push_stream(Ok(
        "BASE: general\nRust da seguridad de memoria sin recolector de basura.".into(),
    ));
    w.say(
        AudioSourceKind::RemoteAudio,
        "r-1",
        5_000,
        "¿Por qué elegiste Rust?",
    );
    w.wait("pausa por la pregunta", |w| {
        !w.teleprompter.state().unwrap().playing
    });
    assert!(w.hybrid.state().paused_by_question);

    // Mientras se responde de palabra, el micrófono no mueve el cursor.
    w.say(
        AudioSourceKind::LocalMic,
        "m-2",
        6_000,
        "del jurado hoy presento mi trabajo",
    );
    assert_eq!(w.cursor(), (0, 6), "cursor congelado");

    w.wait("respuesta completa", |w| {
        w.hybrid
            .state()
            .current
            .is_some_and(|q| q.status == HybridQuestionStatus::Answered)
    });
    let st = w.hybrid.state();
    assert_eq!(st.phase, HybridPhase::Answering, "no se retoma solo");
    assert_eq!(st.current.unwrap().text, "¿Por qué elegiste Rust?");

    // Otra pregunta mientras tanto: va a la cola, sin cortar la respuesta mostrada.
    w.llm.push_completion(Ok(Q2.into()));
    w.say(
        AudioSourceKind::RemoteAudio,
        "r-2",
        12_000,
        "¿Cuánto tiempo duró el proyecto?",
    );
    w.wait("pregunta en cola", |w| w.hybrid.state().queue.len() == 1);
    assert_eq!(
        w.hybrid.state().current.unwrap().status,
        HybridQuestionStatus::Answered
    );

    // Retomar: el guion sigue desde la misma palabra y la voz vuelve a moverlo.
    let st = w.hybrid.control(&HybridAction::Resume);
    assert_eq!(st.phase, HybridPhase::Presenting);
    assert!(st.current.is_none());
    assert_eq!(st.queue.len(), 1, "la cola no interrumpe al retomar");
    assert!(w.teleprompter.state().unwrap().playing);
    assert_eq!(w.cursor(), (0, 6));
    w.say(
        AudioSourceKind::LocalMic,
        "m-3",
        20_000,
        "del jurado hoy presento mi trabajo",
    );
    assert_eq!(w.cursor(), (1, 4));

    // La siguiente pregunta se responde cuando la persona la pide.
    w.llm
        .push_stream(Ok("BASE: conversación\nDuró unos seis meses.".into()));
    w.hybrid.control(&HybridAction::AnswerNext);
    w.wait("segunda respuesta", |w| {
        w.hybrid
            .state()
            .current
            .is_some_and(|q| q.status == HybridQuestionStatus::Answered)
    });

    // Detener la captura termina la sesión y el asistente vuelve a responder solo.
    w.emit(AppEvent::SessionStatus {
        status: SessionStatus::Stopped,
        demo: false,
    });
    assert_eq!(w.hybrid.state().phase, HybridPhase::Completed);
    let phases = w.published_phases();
    for p in [
        HybridPhase::Presenting,
        HybridPhase::QuestionPending,
        HybridPhase::Answering,
        HybridPhase::Completed,
    ] {
        assert!(phases.contains(&p), "{p:?} publicado: {phases:?}");
    }
    drop(w.assistant);
}

#[test]
fn without_auto_pause_the_script_keeps_following_the_voice() {
    let w = World::new(false);
    w.llm.push_completion(Ok(Q1.into()));
    w.say(
        AudioSourceKind::RemoteAudio,
        "r-1",
        0,
        "¿Por qué elegiste Rust?",
    );
    w.wait("aviso de pregunta", |w| w.hybrid.state().current.is_some());
    assert!(w.teleprompter.state().unwrap().playing);
    w.say(
        AudioSourceKind::LocalMic,
        "m-1",
        3_000,
        "buenos días a todos los miembros",
    );
    assert_eq!(w.cursor(), (0, 6));
    w.wait("respuesta", |w| {
        w.hybrid.state().phase == HybridPhase::Answering
    });
}

#[test]
fn questions_are_answered_automatically_again_after_the_session() {
    let w = World::new(false);
    w.hybrid.finish();
    w.llm.push_completion(Ok(Q1.into()));
    w.say(
        AudioSourceKind::RemoteAudio,
        "r-1",
        0,
        "¿Por qué elegiste Rust?",
    );
    w.wait("respuesta automática", |w| {
        w.ui.0
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, AppEvent::AnswerCompleted(_)))
    });
    assert_eq!(w.hybrid.state().phase, HybridPhase::Completed);
}
