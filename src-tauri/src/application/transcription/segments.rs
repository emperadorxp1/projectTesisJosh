//! Convierte los eventos del proveedor en segmentos de transcripción para la interfaz.
//!
//! - Cada turno cerrado (`commit`) se asocia, en orden, al `item_id` que confirma el proveedor.
//! - Los parciales acumulan texto por `item_id` y llevan el mismo `segment_id` que el final:
//!   la interfaz reemplaza en lugar de duplicar. Los finales pueden llegar desordenados.
//! - Mide la latencia desde el fin de la voz hasta el primer texto y hasta el texto final.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use crate::domain::events::{AppEvent, AudioSourceKind, TranscriptSegment};
use crate::domain::ports::StreamEvent;

/// Turno enviado: tiempos en ms de la sesión e instante en que terminó la voz.
#[derive(Debug, Clone)]
pub struct Turn {
    pub start_ms: u64,
    pub end_ms: u64,
    pub speech_end: Instant,
}

#[derive(Debug)]
struct Item {
    turn: Option<Turn>,
    text: String,
    had_text: bool,
}

/// Percentiles de una serie de latencias (ms). Guarda como mucho las últimas `CAP` muestras.
#[derive(Debug, Default, Clone)]
pub struct LatencyStats {
    samples: VecDeque<u64>,
}

impl LatencyStats {
    const CAP: usize = 2_000;

    pub fn push(&mut self, ms: u64) {
        if self.samples.len() == Self::CAP {
            self.samples.pop_front();
        }
        self.samples.push_back(ms);
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Percentil por el método del rango más cercano (`p` en 0–100).
    pub fn percentile(&self, p: f64) -> Option<u64> {
        if self.samples.is_empty() {
            return None;
        }
        let mut v: Vec<u64> = self.samples.iter().copied().collect();
        v.sort_unstable();
        let rank = ((p / 100.0) * v.len() as f64).ceil() as usize;
        Some(v[rank.clamp(1, v.len()) - 1])
    }
}

pub struct SegmentTracker {
    source: AudioSourceKind,
    /// Número de conexión: el proveedor puede repetir `item_id` entre conexiones.
    connection: u32,
    turns: VecDeque<Turn>,
    items: HashMap<String, Item>,
    /// Fin de voz → primer texto del turno.
    pub first_text: LatencyStats,
    /// Fin de voz → texto final.
    pub final_text: LatencyStats,
}

impl SegmentTracker {
    pub fn new(source: AudioSourceKind) -> Self {
        Self {
            source,
            connection: 0,
            turns: VecDeque::new(),
            items: HashMap::new(),
            first_text: LatencyStats::default(),
            final_text: LatencyStats::default(),
        }
    }

    fn segment_id(&self, item_id: &str) -> String {
        let prefix = match self.source {
            AudioSourceKind::LocalMic => "mic",
            AudioSourceKind::RemoteAudio => "remote",
        };
        format!("{prefix}-{}-{item_id}", self.connection)
    }

    /// Empieza una conexión nueva: sus segmentos no colisionan con los anteriores.
    pub fn new_connection(&mut self) {
        self.connection += 1;
    }

    fn segment(&self, item_id: &str, item: &Item) -> TranscriptSegment {
        let (start_ms, end_ms) = item
            .turn
            .as_ref()
            .map(|t| (t.start_ms, t.end_ms))
            .unwrap_or_default();
        TranscriptSegment {
            segment_id: self.segment_id(item_id),
            source: self.source,
            start_ms,
            end_ms,
            text: item.text.clone(),
        }
    }

    /// Se envió `commit` para este turno.
    pub fn on_commit(&mut self, turn: Turn) {
        self.turns.push_back(turn);
    }

    /// Hay turnos esperando confirmación o texto final.
    pub fn has_pending(&self) -> bool {
        !self.turns.is_empty() || !self.items.is_empty()
    }

    pub fn on_event(&mut self, ev: StreamEvent, now: Instant) -> Vec<AppEvent> {
        match ev {
            StreamEvent::Committed { item_id } => {
                let turn = self.turns.pop_front();
                self.items.insert(
                    item_id,
                    Item {
                        turn,
                        text: String::new(),
                        had_text: false,
                    },
                );
                Vec::new()
            }
            StreamEvent::Delta { item_id, delta } => {
                let item = self.items.entry(item_id.clone()).or_insert(Item {
                    turn: None,
                    text: String::new(),
                    had_text: false,
                });
                item.text.push_str(&delta);
                if !item.had_text {
                    item.had_text = true;
                    if let Some(t) = &item.turn {
                        let ms = now.saturating_duration_since(t.speech_end).as_millis() as u64;
                        self.first_text.push(ms);
                    }
                }
                let item = &self.items[&item_id];
                vec![AppEvent::TranscriptPartial(self.segment(&item_id, item))]
            }
            StreamEvent::Completed {
                item_id,
                transcript,
            } => {
                let mut item = self.items.remove(&item_id).unwrap_or(Item {
                    turn: None,
                    text: String::new(),
                    had_text: false,
                });
                if let Some(t) = &item.turn {
                    let ms = now.saturating_duration_since(t.speech_end).as_millis() as u64;
                    if !item.had_text {
                        self.first_text.push(ms);
                    }
                    self.final_text.push(ms);
                }
                item.text = transcript.trim().to_string();
                if item.text.is_empty() && !item.had_text {
                    return Vec::new(); // turno sin voz reconocible: nada que mostrar
                }
                vec![AppEvent::TranscriptFinal(self.segment(&item_id, &item))]
            }
            StreamEvent::Failed { item_id, message } => {
                let mut out = Vec::new();
                if let Some(item) = self.items.remove(&item_id)
                    && item.had_text
                {
                    // No dejar un parcial colgado: se fija con el texto que había.
                    out.push(AppEvent::TranscriptFinal(self.segment(&item_id, &item)));
                }
                out.push(AppEvent::SessionError {
                    code: "transcription".into(),
                    message: format!("No se pudo transcribir un fragmento: {message}"),
                });
                out
            }
            StreamEvent::Error { message } => vec![AppEvent::SessionError {
                code: "transcription".into(),
                message: format!("El servicio de transcripción informó de un error: {message}"),
            }],
            StreamEvent::Closed { .. } => Vec::new(),
        }
    }

    /// La conexión se perdió: los turnos sin final ya no llegarán. Fija los parciales
    /// mostrados con su texto y olvida el resto. Devuelve cuántos turnos se perdieron.
    pub fn abandon_pending(&mut self) -> (Vec<AppEvent>, usize) {
        let lost = self.turns.len() + self.items.len();
        self.turns.clear();
        let mut ids: Vec<String> = self.items.keys().cloned().collect();
        ids.sort();
        let out = ids
            .into_iter()
            .filter_map(|id| {
                let item = self.items.remove(&id)?;
                item.had_text
                    .then(|| AppEvent::TranscriptFinal(self.segment(&id, &item)))
            })
            .collect();
        (out, lost)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn turn(start_ms: u64, end_ms: u64, at: Instant) -> Turn {
        Turn {
            start_ms,
            end_ms,
            speech_end: at,
        }
    }
    fn committed(id: &str) -> StreamEvent {
        StreamEvent::Committed { item_id: id.into() }
    }
    fn delta(id: &str, d: &str) -> StreamEvent {
        StreamEvent::Delta {
            item_id: id.into(),
            delta: d.into(),
        }
    }
    fn completed(id: &str, t: &str) -> StreamEvent {
        StreamEvent::Completed {
            item_id: id.into(),
            transcript: t.into(),
        }
    }
    fn text_of(ev: &AppEvent) -> (&'static str, String, String) {
        match ev {
            AppEvent::TranscriptPartial(s) => ("partial", s.segment_id.clone(), s.text.clone()),
            AppEvent::TranscriptFinal(s) => ("final", s.segment_id.clone(), s.text.clone()),
            other => panic!("evento inesperado {other:?}"),
        }
    }

    #[test]
    fn partials_accumulate_and_final_replaces_with_same_id() {
        let t0 = Instant::now();
        let mut tr = SegmentTracker::new(AudioSourceKind::RemoteAudio);
        tr.on_commit(turn(1_000, 2_500, t0));
        assert!(tr.on_event(committed("item_1"), t0).is_empty());
        let a = tr.on_event(delta("item_1", "¿Cómo "), t0 + Duration::from_millis(400));
        let b = tr.on_event(
            delta("item_1", "funciona?"),
            t0 + Duration::from_millis(500),
        );
        let f = tr.on_event(
            completed("item_1", " ¿Cómo funciona el ORM? "),
            t0 + Duration::from_millis(900),
        );
        assert_eq!(
            text_of(&a[0]),
            ("partial", "remote-0-item_1".into(), "¿Cómo ".into())
        );
        assert_eq!(text_of(&b[0]).2, "¿Cómo funciona?");
        assert_eq!(
            text_of(&f[0]),
            (
                "final",
                "remote-0-item_1".into(),
                "¿Cómo funciona el ORM?".into()
            )
        );
        let AppEvent::TranscriptFinal(seg) = &f[0] else {
            unreachable!()
        };
        assert_eq!((seg.start_ms, seg.end_ms), (1_000, 2_500));
        assert_eq!(tr.first_text.percentile(50.0), Some(400));
        assert_eq!(tr.final_text.percentile(50.0), Some(900));
        assert!(!tr.has_pending());
    }

    #[test]
    fn out_of_order_finals_keep_their_own_turn() {
        let t0 = Instant::now();
        let mut tr = SegmentTracker::new(AudioSourceKind::LocalMic);
        tr.on_commit(turn(0, 1_000, t0));
        tr.on_commit(turn(2_000, 3_000, t0));
        tr.on_event(committed("a"), t0);
        tr.on_event(committed("b"), t0);
        let fb = tr.on_event(completed("b", "B"), t0);
        let fa = tr.on_event(completed("a", "A"), t0);
        let (AppEvent::TranscriptFinal(sb), AppEvent::TranscriptFinal(sa)) = (&fb[0], &fa[0])
        else {
            panic!("se esperaban finales")
        };
        assert_eq!((sb.segment_id.as_str(), sb.start_ms), ("mic-0-b", 2_000));
        assert_eq!((sa.segment_id.as_str(), sa.start_ms), ("mic-0-a", 0));
    }

    #[test]
    fn empty_turn_produces_nothing() {
        let t0 = Instant::now();
        let mut tr = SegmentTracker::new(AudioSourceKind::LocalMic);
        tr.on_commit(turn(0, 500, t0));
        tr.on_event(committed("a"), t0);
        assert!(tr.on_event(completed("a", "  "), t0).is_empty());
    }

    #[test]
    fn failed_turn_fixes_partial_and_reports() {
        let t0 = Instant::now();
        let mut tr = SegmentTracker::new(AudioSourceKind::RemoteAudio);
        tr.on_commit(turn(0, 500, t0));
        tr.on_event(committed("a"), t0);
        tr.on_event(delta("a", "Hola"), t0);
        let out = tr.on_event(
            StreamEvent::Failed {
                item_id: "a".into(),
                message: "x".into(),
            },
            t0,
        );
        assert_eq!(
            text_of(&out[0]),
            ("final", "remote-0-a".into(), "Hola".into())
        );
        assert!(matches!(&out[1], AppEvent::SessionError { code, .. } if code == "transcription"));
    }

    #[test]
    fn abandon_fixes_shown_partials_and_counts_lost_turns() {
        let t0 = Instant::now();
        let mut tr = SegmentTracker::new(AudioSourceKind::RemoteAudio);
        tr.on_commit(turn(0, 500, t0));
        tr.on_commit(turn(600, 900, t0));
        tr.on_event(committed("a"), t0);
        tr.on_event(delta("a", "Hola"), t0);
        let (out, lost) = tr.abandon_pending();
        assert_eq!(lost, 2);
        assert_eq!(out.len(), 1);
        assert!(!tr.has_pending());
    }

    #[test]
    fn segment_ids_do_not_collide_across_connections() {
        let t0 = Instant::now();
        let mut tr = SegmentTracker::new(AudioSourceKind::LocalMic);
        tr.on_event(committed("item_1"), t0);
        let a = tr.on_event(completed("item_1", "A"), t0);
        tr.new_connection();
        tr.on_event(committed("item_1"), t0);
        let b = tr.on_event(completed("item_1", "B"), t0);
        assert_ne!(text_of(&a[0]).1, text_of(&b[0]).1);
    }

    #[test]
    fn percentiles() {
        let mut s = LatencyStats::default();
        assert_eq!(s.percentile(50.0), None);
        for v in 1..=100 {
            s.push(v);
        }
        assert_eq!(s.percentile(50.0), Some(50));
        assert_eq!(s.percentile(95.0), Some(95));
        assert_eq!(s.percentile(100.0), Some(100));
    }
}
