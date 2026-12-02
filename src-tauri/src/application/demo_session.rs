//! Sesión de demostración: orquesta transcriptores (simulados) y publica eventos versionados.
//! Misma estructura que tendrá la sesión real: transcriptor por fuente → sobre de eventos → sink.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::task::JoinHandle;

use crate::domain::events::{
    AppEvent, AudioSourceKind, EventSequencer, SessionStatus, TranscriptSegment,
};
use crate::domain::ports::{EventSink, Transcriber, TranscriberEvent};
use crate::infrastructure::demo::{DemoLine, DemoTranscriber};

pub struct DemoSession {
    pub session_id: String,
    sequencer: Arc<Mutex<EventSequencer>>,
    sink: Arc<dyn EventSink>,
    task: JoinHandle<()>,
}

impl DemoSession {
    /// Lanza la sesión en el runtime de tokio actual.
    pub fn start(sink: Arc<dyn EventSink>, script: Vec<DemoLine>, tick: Duration) -> Self {
        let session_id = uuid::Uuid::new_v4().to_string();
        let sequencer = Arc::new(Mutex::new(EventSequencer::new(session_id.clone())));
        let task = tokio::spawn(run(sink.clone(), sequencer.clone(), script, tick));
        Self {
            session_id,
            sequencer,
            sink,
            task,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }

    /// Detiene la sesión. Emite `stopped` si no había terminado sola.
    pub fn stop(self) {
        if !self.task.is_finished() {
            self.task.abort();
            publish(
                &self.sink,
                &self.sequencer,
                AppEvent::SessionStatus {
                    status: SessionStatus::Stopped,
                    demo: true,
                },
            );
        }
    }
}

fn publish(sink: &Arc<dyn EventSink>, sequencer: &Mutex<EventSequencer>, event: AppEvent) {
    let envelope = sequencer
        .lock()
        .expect("secuenciador envenenado")
        .wrap(event);
    sink.emit(&envelope);
}

fn to_app_event(source: AudioSourceKind, ev: TranscriberEvent) -> AppEvent {
    match ev {
        TranscriberEvent::Partial {
            segment_id,
            text,
            start_ms,
            end_ms,
        } => AppEvent::TranscriptPartial(TranscriptSegment {
            segment_id,
            source,
            start_ms,
            end_ms,
            text,
        }),
        TranscriberEvent::Final {
            segment_id,
            text,
            start_ms,
            end_ms,
        } => AppEvent::TranscriptFinal(TranscriptSegment {
            segment_id,
            source,
            start_ms,
            end_ms,
            text,
        }),
        TranscriberEvent::Error { message } => AppEvent::SessionError {
            code: "transcription".into(),
            message,
        },
    }
}

async fn run(
    sink: Arc<dyn EventSink>,
    sequencer: Arc<Mutex<EventSequencer>>,
    script: Vec<DemoLine>,
    tick: Duration,
) {
    publish(
        &sink,
        &sequencer,
        AppEvent::SessionStatus {
            status: SessionStatus::Starting,
            demo: true,
        },
    );
    let mut transcribers: Vec<DemoTranscriber> =
        [AudioSourceKind::RemoteAudio, AudioSourceKind::LocalMic]
            .into_iter()
            .map(|s| DemoTranscriber::new(s, &script))
            .collect();
    let total = transcribers
        .iter()
        .map(|t| t.total_duration())
        .max()
        .unwrap_or_default();
    publish(
        &sink,
        &sequencer,
        AppEvent::SessionStatus {
            status: SessionStatus::Running,
            demo: true,
        },
    );

    let started = tokio::time::Instant::now();
    loop {
        tokio::time::sleep(tick).await;
        for t in transcribers.iter_mut() {
            let source = t.source();
            for ev in t.poll_events() {
                publish(&sink, &sequencer, to_app_event(source, ev));
            }
        }
        if started.elapsed() > total + tick {
            break;
        }
    }
    publish(
        &sink,
        &sequencer,
        AppEvent::SessionStatus {
            status: SessionStatus::Stopped,
            demo: true,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::events::EventEnvelope;

    #[derive(Default)]
    struct MemorySink(Mutex<Vec<EventEnvelope>>);
    impl EventSink for MemorySink {
        fn emit(&self, envelope: &EventEnvelope) {
            self.0.lock().unwrap().push(envelope.clone());
        }
    }

    fn short_script() -> Vec<DemoLine> {
        vec![
            DemoLine {
                source: AudioSourceKind::RemoteAudio,
                start_ms: 0,
                duration_ms: 100,
                text: "¿Qué tal va todo?",
            },
            DemoLine {
                source: AudioSourceKind::LocalMic,
                start_ms: 50,
                duration_ms: 100,
                text: "Muy bien, gracias.",
            },
        ]
    }

    #[tokio::test]
    async fn emits_ordered_events_and_finishes() {
        let sink = Arc::new(MemorySink::default());
        let session = DemoSession::start(sink.clone(), short_script(), Duration::from_millis(10));
        for _ in 0..100 {
            if session.is_finished() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(session.is_finished());
        let events = sink.0.lock().unwrap().clone();

        let seqs: Vec<u64> = events.iter().map(|e| e.sequence).collect();
        assert_eq!(
            seqs,
            (1..=events.len() as u64).collect::<Vec<_>>(),
            "secuencia continua"
        );
        assert!(events.iter().all(|e| e.session_id == session.session_id));
        assert_eq!(events.first().unwrap().event.name(), "session_status");
        assert!(matches!(
            events.last().unwrap().event,
            AppEvent::SessionStatus {
                status: SessionStatus::Stopped,
                ..
            }
        ));

        let finals: Vec<(AudioSourceKind, String)> = events
            .iter()
            .filter_map(|e| match &e.event {
                AppEvent::TranscriptFinal(s) => Some((s.source, s.text.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(finals.len(), 2);
        assert!(finals.contains(&(AudioSourceKind::RemoteAudio, "¿Qué tal va todo?".into())));
        assert!(finals.contains(&(AudioSourceKind::LocalMic, "Muy bien, gracias.".into())));
    }

    #[tokio::test]
    async fn stop_emits_stopped_once() {
        let sink = Arc::new(MemorySink::default());
        let script = vec![DemoLine {
            source: AudioSourceKind::RemoteAudio,
            start_ms: 0,
            duration_ms: 60_000,
            text: "larga",
        }];
        let session = DemoSession::start(sink.clone(), script, Duration::from_millis(10));
        tokio::time::sleep(Duration::from_millis(50)).await;
        session.stop();
        let events = sink.0.lock().unwrap().clone();
        let stopped = events
            .iter()
            .filter(|e| {
                matches!(
                    e.event,
                    AppEvent::SessionStatus {
                        status: SessionStatus::Stopped,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(stopped, 1);
    }
}
