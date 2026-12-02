//! Puerto de transcripción y adaptador simulado.
//!
//! El adaptador real de OpenAI está en `openai.rs`.

#[derive(Debug, Clone, PartialEq)]
pub enum TranscriptEvent {
    /// Texto provisional acumulado del segmento (se reemplaza, no se concatena).
    Partial { segment_id: String, text: String },
    /// Texto definitivo. `latency_ms`: desde el fin del turno (commit) hasta el texto final.
    Final {
        segment_id: String,
        text: String,
        latency_ms: Option<u64>,
    },
    /// Error del proveedor o de la conexión.
    Error { message: String },
}

pub trait Transcriber {
    /// Envía audio mono PCM16 a la frecuencia `sample_rate`.
    fn send_audio(&mut self, pcm16: &[i16], sample_rate: u32);
    /// Devuelve los eventos producidos desde la última llamada.
    fn poll_events(&mut self) -> Vec<TranscriptEvent>;
    /// Cierra el turno en curso al terminar la captura (los finales pueden llegar después).
    fn finish(&mut self) {}
}

/// Transcriptor falso: detecta tramos con voz por energía y emite un parcial al empezar
/// y un final al acabar cada tramo. Sirve para probar el flujo sin red ni credenciales.
pub struct MockTranscriber {
    threshold: f32,
    min_silence_ms: u32,
    in_speech: bool,
    silence_ms: f64,
    speech_ms: f64,
    next_id: u64,
    events: Vec<TranscriptEvent>,
}

impl MockTranscriber {
    pub fn new(threshold: f32, min_silence_ms: u32) -> Self {
        Self {
            threshold,
            min_silence_ms,
            in_speech: false,
            silence_ms: 0.0,
            speech_ms: 0.0,
            next_id: 1,
            events: Vec::new(),
        }
    }
}

impl Transcriber for MockTranscriber {
    fn send_audio(&mut self, pcm16: &[i16], sample_rate: u32) {
        if pcm16.is_empty() || sample_rate == 0 {
            return;
        }
        let as_f32: Vec<f32> = pcm16.iter().map(|&s| s as f32 / i16::MAX as f32).collect();
        let level = crate::level::rms(&as_f32);
        let dur_ms = pcm16.len() as f64 * 1000.0 / sample_rate as f64;

        if level >= self.threshold {
            if !self.in_speech {
                self.in_speech = true;
                self.speech_ms = 0.0;
                self.events.push(TranscriptEvent::Partial {
                    segment_id: self.next_id.to_string(),
                    text: "[voz detectada]".into(),
                });
            }
            self.speech_ms += dur_ms;
            self.silence_ms = 0.0;
        } else if self.in_speech {
            self.silence_ms += dur_ms;
            if self.silence_ms >= self.min_silence_ms as f64 {
                self.events.push(TranscriptEvent::Final {
                    segment_id: self.next_id.to_string(),
                    text: format!("[segmento simulado de {:.1} s]", self.speech_ms / 1000.0),
                    latency_ms: None,
                });
                self.next_id += 1;
                self.in_speech = false;
            }
        }
    }

    fn poll_events(&mut self) -> Vec<TranscriptEvent> {
        std::mem::take(&mut self.events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: u32, amp: f32) -> Vec<i16> {
        let n = 16 * ms as usize; // 16 kHz
        (0..n)
            .map(|i| ((i as f32 * 0.1).sin() * amp * i16::MAX as f32) as i16)
            .collect()
    }

    #[test]
    fn silence_produces_no_events() {
        let mut t = MockTranscriber::new(0.02, 300);
        t.send_audio(&vec![0; 16_000], 16_000);
        assert!(t.poll_events().is_empty());
    }

    #[test]
    fn speech_then_silence_produces_partial_and_final() {
        let mut t = MockTranscriber::new(0.02, 300);
        for _ in 0..10 {
            t.send_audio(&tone(100, 0.5), 16_000);
        }
        for _ in 0..4 {
            t.send_audio(&vec![0; 1600], 16_000);
        }
        let ev = t.poll_events();
        assert_eq!(ev.len(), 2);
        assert!(matches!(
            &ev[0],
            TranscriptEvent::Partial { segment_id, .. } if segment_id == "1"
        ));
        assert!(matches!(
            &ev[1],
            TranscriptEvent::Final { segment_id, .. } if segment_id == "1"
        ));
    }

    #[test]
    fn segment_ids_increase() {
        let mut t = MockTranscriber::new(0.02, 200);
        for _ in 0..2 {
            t.send_audio(&tone(300, 0.5), 16_000);
            t.send_audio(&vec![0; 16 * 300], 16_000);
        }
        let finals: Vec<String> = t
            .poll_events()
            .into_iter()
            .filter_map(|e| match e {
                TranscriptEvent::Final { segment_id, .. } => Some(segment_id),
                _ => None,
            })
            .collect();
        assert_eq!(finals, vec!["1", "2"]);
    }
}
