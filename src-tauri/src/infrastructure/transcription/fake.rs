//! Transcriptor simulado para tests: responde a cada `commit` con parciales y un final,
//! y permite provocar fallos de conexión, cortes y finales desordenados.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::domain::ports::{ConnectError, RealtimeTranscriber, StreamEvent, TranscriptionStream};

#[derive(Default)]
pub struct FakeShared {
    pub connects: AtomicUsize,
    /// Las próximas N conexiones fallan con un error reintentable.
    pub fail_next_connects: AtomicUsize,
    /// Todas las conexiones fallan con un error no reintentable (clave inválida).
    pub reject_auth: AtomicBool,
    /// Al incrementarla se cortan las conexiones abiertas antes.
    pub kill_epoch: AtomicUsize,
    /// Los finales se entregan de dos en dos y en orden inverso.
    pub reverse_finals: AtomicBool,
    pub appended_samples: AtomicUsize,
    pub commits: AtomicUsize,
    pub open_streams: AtomicUsize,
    /// Retraso artificial al conectar (red lenta).
    pub connect_delay_ms: AtomicUsize,
    /// Idiomas recibidos en la última conexión.
    pub languages: Mutex<Vec<String>>,
}

#[derive(Default, Clone)]
pub struct FakeTranscriber {
    pub shared: Arc<FakeShared>,
}

impl RealtimeTranscriber for FakeTranscriber {
    fn connect(&self, languages: &[String]) -> Result<Box<dyn TranscriptionStream>, ConnectError> {
        let s = &self.shared;
        s.connects.fetch_add(1, Ordering::SeqCst);
        let delay = s.connect_delay_ms.load(Ordering::SeqCst);
        if delay > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay as u64));
        }
        *s.languages.lock().unwrap() = languages.to_vec();
        if s.reject_auth.load(Ordering::SeqCst) {
            return Err(ConnectError {
                message: "La clave de OpenAI no es válida.".into(),
                retryable: false,
            });
        }
        if s.fail_next_connects.load(Ordering::SeqCst) > 0 {
            s.fail_next_connects.fetch_sub(1, Ordering::SeqCst);
            return Err(ConnectError {
                message: "sin red".into(),
                retryable: true,
            });
        }
        s.open_streams.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeStream {
            shared: s.clone(),
            epoch: s.kill_epoch.load(Ordering::SeqCst),
            buffered: 0,
            next_item: 0,
            out: VecDeque::new(),
            held: Vec::new(),
            closed: false,
        }))
    }
}

struct FakeStream {
    shared: Arc<FakeShared>,
    epoch: usize,
    buffered: usize,
    next_item: usize,
    out: VecDeque<StreamEvent>,
    held: Vec<StreamEvent>,
    closed: bool,
}

impl FakeStream {
    fn alive(&mut self) -> bool {
        if !self.closed && self.shared.kill_epoch.load(Ordering::SeqCst) > self.epoch {
            self.closed = true;
            self.out.push_back(StreamEvent::Closed {
                reason: "conexión cortada".into(),
            });
        }
        !self.closed
    }
}

impl TranscriptionStream for FakeStream {
    fn append(&mut self, pcm16: &[i16]) -> bool {
        if !self.alive() {
            return false;
        }
        self.buffered += pcm16.len();
        self.shared
            .appended_samples
            .fetch_add(pcm16.len(), Ordering::SeqCst);
        true
    }

    fn commit(&mut self) -> bool {
        if !self.alive() {
            return false;
        }
        self.shared.commits.fetch_add(1, Ordering::SeqCst);
        self.next_item += 1;
        let id = format!("item_{}", self.next_item);
        let n = self.next_item;
        self.out.push_back(StreamEvent::Committed {
            item_id: id.clone(),
        });
        self.out.push_back(StreamEvent::Delta {
            item_id: id.clone(),
            delta: format!("Turno {n} "),
        });
        self.out.push_back(StreamEvent::Delta {
            item_id: id.clone(),
            delta: "en curso".into(),
        });
        let completed = StreamEvent::Completed {
            item_id: id,
            transcript: format!("Turno {n} completo."),
        };
        if self.shared.reverse_finals.load(Ordering::SeqCst) {
            self.held.push(completed);
            if self.held.len() == 2 {
                while let Some(e) = self.held.pop() {
                    self.out.push_back(e);
                }
            }
        } else {
            self.out.push_back(completed);
        }
        self.buffered = 0;
        true
    }

    fn poll(&mut self) -> Vec<StreamEvent> {
        self.alive();
        self.out.drain(..).collect()
    }
}

impl Drop for FakeStream {
    fn drop(&mut self) {
        self.shared.open_streams.fetch_sub(1, Ordering::SeqCst);
    }
}
