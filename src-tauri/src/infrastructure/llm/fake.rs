//! Modelo de lenguaje simulado para tests: respuestas programadas, errores y retardos.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use crate::domain::ports::{LanguageModel, LlmError, LlmRequest};

#[derive(Default)]
pub struct FakeLanguageModel {
    /// Respuestas de `complete`, en orden (si se agotan, `{}`).
    pub completions: Mutex<VecDeque<Result<String, LlmError>>>,
    /// Respuestas de `stream`, en orden; cada una se entrega por palabras.
    pub streams: Mutex<VecDeque<Result<String, LlmError>>>,
    /// Retardo entre fragmentos del streaming.
    pub delay: Duration,
    /// Peticiones recibidas (para comprobar qué se envía al proveedor).
    pub requests: Mutex<Vec<LlmRequest>>,
}

impl FakeLanguageModel {
    pub fn push_completion(&self, r: Result<String, LlmError>) {
        self.completions.lock().unwrap().push_back(r);
    }
    pub fn push_stream(&self, r: Result<String, LlmError>) {
        self.streams.lock().unwrap().push_back(r);
    }
    pub fn requests(&self) -> Vec<LlmRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl LanguageModel for FakeLanguageModel {
    fn complete(&self, req: &LlmRequest) -> Result<String, LlmError> {
        self.requests.lock().unwrap().push(req.clone());
        self.completions
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Ok("{}".into()))
    }

    fn stream(
        &self,
        req: &LlmRequest,
        on_delta: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, LlmError> {
        self.requests.lock().unwrap().push(req.clone());
        let next = self
            .streams
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Ok("BASE: general\nRespuesta.".into()));
        let text = next?;
        let mut out = String::new();
        for (i, piece) in text.split_inclusive(' ').enumerate() {
            if i > 0 && !self.delay.is_zero() {
                std::thread::sleep(self.delay);
            }
            out.push_str(piece);
            if !on_delta(piece) {
                return Err(LlmError::new(
                    crate::domain::ports::LlmErrorKind::Cancelled,
                    "respuesta cancelada",
                ));
            }
        }
        Ok(out)
    }
}
