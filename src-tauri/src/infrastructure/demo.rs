//! Transcriptor de demostración: reproduce un guion de eventos con tiempos fijos.
//! Permite probar la interfaz y el IPC sin audio, red ni servicios de pago.

use std::time::{Duration, Instant};

use crate::domain::events::AudioSourceKind;
use crate::domain::ports::{Transcriber, TranscriberEvent};

/// Una intervención del guion: texto, fuente, momento de inicio y duración.
#[derive(Debug, Clone)]
pub struct DemoLine {
    pub source: AudioSourceKind,
    pub start_ms: u64,
    pub duration_ms: u64,
    pub text: &'static str,
}

/// Guion de ejemplo: una reunión técnica breve con preguntas explícitas e implícitas.
pub fn sample_script() -> Vec<DemoLine> {
    use AudioSourceKind::*;
    vec![
        DemoLine {
            source: RemoteAudio,
            start_ms: 500,
            duration_ms: 2500,
            text: "Buenos días, gracias por venir a la revisión del proyecto.",
        },
        DemoLine {
            source: LocalMic,
            start_ms: 3500,
            duration_ms: 2000,
            text: "Gracias a vosotros. Empiezo con la arquitectura.",
        },
        DemoLine {
            source: RemoteAudio,
            start_ms: 6000,
            duration_ms: 2500,
            text: "¿Cómo funciona el ORM que estáis usando?",
        },
        DemoLine {
            source: LocalMic,
            start_ms: 9000,
            duration_ms: 3000,
            text: "Usamos SQLite con migraciones versionadas desde Rust.",
        },
        DemoLine {
            source: RemoteAudio,
            start_ms: 12500,
            duration_ms: 3000,
            text: "Explícame cómo resolverías una caída de la red durante la reunión.",
        },
    ]
}

pub struct DemoTranscriber {
    source: AudioSourceKind,
    lines: Vec<DemoLine>,
    started: Instant,
    /// Para cada línea: (palabras ya emitidas como parcial, final emitido).
    progress: Vec<(usize, bool)>,
}

impl DemoTranscriber {
    /// Transcriptor de una fuente con las líneas del guion que le corresponden.
    pub fn new(source: AudioSourceKind, script: &[DemoLine]) -> Self {
        let lines: Vec<DemoLine> = script
            .iter()
            .filter(|l| l.source == source)
            .cloned()
            .collect();
        let progress = vec![(0, false); lines.len()];
        Self {
            source,
            lines,
            started: Instant::now(),
            progress,
        }
    }

    /// Duración total del guion de esta fuente.
    pub fn total_duration(&self) -> Duration {
        Duration::from_millis(
            self.lines
                .iter()
                .map(|l| l.start_ms + l.duration_ms)
                .max()
                .unwrap_or(0),
        )
    }

    /// Eventos que corresponden al instante `elapsed_ms` (separado de `poll_events` para testear sin esperas).
    pub fn events_at(&mut self, elapsed_ms: u64) -> Vec<TranscriberEvent> {
        let mut out = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            let (words_sent, final_sent) = &mut self.progress[i];
            if *final_sent || elapsed_ms < line.start_ms {
                continue;
            }
            let segment_id = format!("{:?}-{i}", self.source).to_lowercase();
            let end_ms = line.start_ms + line.duration_ms;
            if elapsed_ms >= end_ms {
                out.push(TranscriberEvent::Final {
                    segment_id,
                    text: line.text.to_string(),
                    start_ms: line.start_ms,
                    end_ms,
                });
                *final_sent = true;
                continue;
            }
            let words: Vec<&str> = line.text.split_whitespace().collect();
            let fraction = (elapsed_ms - line.start_ms) as f64 / line.duration_ms as f64;
            let n = ((words.len() as f64 * fraction).ceil() as usize).clamp(1, words.len());
            if n > *words_sent {
                *words_sent = n;
                out.push(TranscriberEvent::Partial {
                    segment_id,
                    text: words[..n].join(" "),
                    start_ms: line.start_ms,
                    end_ms: elapsed_ms,
                });
            }
        }
        out
    }
}

impl Transcriber for DemoTranscriber {
    fn source(&self) -> AudioSourceKind {
        self.source
    }

    fn send_audio(&mut self, _pcm16: &[i16], _sample_rate: u32) {}

    fn poll_events(&mut self) -> Vec<TranscriberEvent> {
        let elapsed = self.started.elapsed().as_millis() as u64;
        self.events_at(elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finals(evs: &[TranscriberEvent]) -> Vec<&str> {
        evs.iter()
            .filter_map(|e| match e {
                TranscriberEvent::Final { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn filters_by_source() {
        let t = DemoTranscriber::new(AudioSourceKind::LocalMic, &sample_script());
        assert!(
            t.lines
                .iter()
                .all(|l| l.source == AudioSourceKind::LocalMic)
        );
        assert_eq!(t.lines.len(), 2);
    }

    #[test]
    fn partials_grow_then_final_once() {
        let mut t = DemoTranscriber::new(AudioSourceKind::RemoteAudio, &sample_script());
        assert!(t.events_at(100).is_empty());
        let p1 = t.events_at(1000);
        let p2 = t.events_at(2000);
        match (&p1[0], &p2[0]) {
            (
                TranscriberEvent::Partial { text: a, .. },
                TranscriberEvent::Partial { text: b, .. },
            ) => {
                assert!(b.len() > a.len() && b.starts_with(a.as_str()));
            }
            other => panic!("se esperaban parciales: {other:?}"),
        }
        let f = t.events_at(3000);
        assert_eq!(
            finals(&f),
            vec!["Buenos días, gracias por venir a la revisión del proyecto."]
        );
        // El final no se repite.
        assert!(finals(&t.events_at(3100)).is_empty());
    }

    #[test]
    fn all_finals_by_end() {
        let mut t = DemoTranscriber::new(AudioSourceKind::RemoteAudio, &sample_script());
        let end = t.total_duration().as_millis() as u64;
        let evs = t.events_at(end);
        assert_eq!(finals(&evs).len(), 3);
    }
}
