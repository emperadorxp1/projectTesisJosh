//! Contexto de la conversación (SPEC §5.4): intervenciones recientes, resumen acumulativo de lo
//! anterior y últimas preguntas respondidas, con límites de tamaño. Solo en memoria.

use std::collections::VecDeque;

use crate::domain::events::AudioSourceKind;

#[derive(Debug, Clone, PartialEq)]
pub struct Utterance {
    pub source: AudioSourceKind,
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContextLimits {
    /// Caracteres máximos de la ventana reciente.
    pub recent_chars: usize,
    /// Caracteres desplazados que disparan un nuevo resumen.
    pub summarize_after: usize,
    pub summary_chars: usize,
    /// Preguntas y respuestas anteriores que se conservan.
    pub qa_items: usize,
    pub qa_answer_chars: usize,
}

impl Default for ContextLimits {
    fn default() -> Self {
        Self {
            recent_chars: 6_000,
            summarize_after: 4_000,
            summary_chars: 1_500,
            qa_items: 3,
            qa_answer_chars: 600,
        }
    }
}

#[derive(Debug, Default)]
pub struct Context {
    limits: ContextLimits,
    recent: VecDeque<Utterance>,
    recent_len: usize,
    /// Texto desplazado de la ventana, pendiente de resumir.
    evicted: Vec<String>,
    evicted_len: usize,
    summary: String,
    qa: VecDeque<(String, String)>,
}

/// Instantánea del contexto para una petición.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub summary: String,
    pub recent: Vec<Utterance>,
    pub qa: Vec<(String, String)>,
}

fn speaker(source: AudioSourceKind) -> &'static str {
    match source {
        AudioSourceKind::LocalMic => "Usuario",
        AudioSourceKind::RemoteAudio => "Reunión",
    }
}

pub fn format_utterance(u: &Utterance) -> String {
    format!("{}: {}", speaker(u.source), u.text)
}

impl Context {
    pub fn new(limits: ContextLimits) -> Self {
        Self {
            limits,
            ..Default::default()
        }
    }

    pub fn push(&mut self, u: Utterance) {
        self.recent_len += u.text.len();
        self.recent.push_back(u);
        while self.recent_len > self.limits.recent_chars && self.recent.len() > 1 {
            if let Some(old) = self.recent.pop_front() {
                self.recent_len -= old.text.len();
                let line = format_utterance(&old);
                self.evicted_len += line.len();
                self.evicted.push(line);
            }
        }
    }

    /// ¿Hay suficiente texto desplazado para resumir?
    pub fn needs_summary(&self) -> bool {
        self.evicted_len >= self.limits.summarize_after
    }

    /// Resumen anterior y texto desplazado, para pedir un resumen nuevo.
    pub fn summary_input(&self) -> (String, String) {
        (self.summary.clone(), self.evicted.join("\n"))
    }

    /// Sustituye el resumen y descarta el texto ya resumido.
    pub fn apply_summary(&mut self, summary: &str) {
        self.summary = summary.chars().take(self.limits.summary_chars).collect();
        self.evicted.clear();
        self.evicted_len = 0;
    }

    /// Si no se puede resumir (sin IA), se descarta lo más antiguo para no crecer sin límite.
    pub fn drop_evicted(&mut self) {
        self.evicted.clear();
        self.evicted_len = 0;
    }

    pub fn record_answer(&mut self, question: &str, answer: &str) {
        let answer: String = answer.chars().take(self.limits.qa_answer_chars).collect();
        self.qa.push_back((question.to_string(), answer));
        while self.qa.len() > self.limits.qa_items {
            self.qa.pop_front();
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            summary: self.summary.clone(),
            recent: self.recent.iter().cloned().collect(),
            qa: self.qa.iter().cloned().collect(),
        }
    }

    /// Últimas `n` intervenciones (para clasificar con algo de contexto).
    pub fn last(&self, n: usize) -> Vec<Utterance> {
        let skip = self.recent.len().saturating_sub(n);
        self.recent.iter().skip(skip).cloned().collect()
    }

    pub fn clear(&mut self) {
        *self = Self::new(self.limits.clone());
    }
}

/// Une fragmentos consecutivos de una misma fuente en una intervención (SPEC §5.3).
#[derive(Debug, Default)]
pub struct Segmenter {
    current: Vec<(AudioSourceKind, u64, Utterance)>,
    next_id: u64,
    /// Pausa máxima entre fragmentos de la misma intervención.
    pub max_gap_ms: u64,
}

impl Segmenter {
    pub fn new(max_gap_ms: u64) -> Self {
        Self {
            max_gap_ms,
            ..Default::default()
        }
    }

    /// Añade un fragmento final y devuelve (id de intervención, texto completo de la intervención).
    pub fn push(&mut self, u: &Utterance) -> (u64, String) {
        if let Some((_, id, cur)) = self.current.iter_mut().find(|(s, _, _)| *s == u.source)
            && u.start_ms <= cur.end_ms + self.max_gap_ms
            && u.start_ms + 1 >= cur.start_ms
        {
            cur.text.push(' ');
            cur.text.push_str(&u.text);
            cur.end_ms = cur.end_ms.max(u.end_ms);
            return (*id, cur.text.clone());
        }
        self.next_id += 1;
        let id = self.next_id;
        self.current.retain(|(s, _, _)| *s != u.source);
        self.current.push((u.source, id, u.clone()));
        (id, u.text.clone())
    }
}

/// Palabras normalizadas de una pregunta, para deduplicar.
fn word_set(text: &str) -> std::collections::BTreeSet<String> {
    text.split_whitespace()
        .map(crate::application::voice::normalize::normalize_word)
        .filter(|w| w.len() > 2)
        .collect()
}

/// Similitud de Jaccard entre dos preguntas (0–1).
pub fn question_similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (word_set(a), word_set(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(&b).count();
    let union = a.union(&b).count();
    inter as f32 / union as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use AudioSourceKind::{LocalMic, RemoteAudio};

    fn u(source: AudioSourceKind, text: &str, start: u64, end: u64) -> Utterance {
        Utterance {
            source,
            text: text.into(),
            start_ms: start,
            end_ms: end,
        }
    }

    #[test]
    fn window_is_bounded_and_evicted_text_is_summarized() {
        let mut c = Context::new(ContextLimits {
            recent_chars: 20,
            summarize_after: 15,
            ..Default::default()
        });
        c.push(u(RemoteAudio, "primera frase", 0, 1));
        c.push(u(RemoteAudio, "segunda frase", 1, 2));
        assert_eq!(c.snapshot().recent.len(), 1);
        assert!(c.needs_summary());
        let (prev, input) = c.summary_input();
        assert_eq!(
            (prev.as_str(), input.as_str()),
            ("", "Reunión: primera frase")
        );
        c.apply_summary("Se habló de la primera frase.");
        assert!(!c.needs_summary());
        assert_eq!(c.snapshot().summary, "Se habló de la primera frase.");
    }

    #[test]
    fn qa_history_is_limited() {
        let mut c = Context::new(ContextLimits::default());
        for i in 0..5 {
            c.record_answer(&format!("p{i}"), &"r".repeat(1000));
        }
        let s = c.snapshot();
        assert_eq!(s.qa.len(), 3);
        assert_eq!(s.qa[0].0, "p2");
        assert_eq!(s.qa[0].1.len(), 600);
    }

    #[test]
    fn segmenter_merges_close_fragments_per_source() {
        let mut s = Segmenter::new(2_000);
        let (a, _) = s.push(&u(RemoteAudio, "Quería preguntarte", 0, 1_000));
        let (b, text) = s.push(&u(RemoteAudio, "cómo hiciste la migración", 1_800, 3_000));
        assert_eq!(a, b);
        assert_eq!(text, "Quería preguntarte cómo hiciste la migración");
        let (c, _) = s.push(&u(LocalMic, "vale", 3_100, 3_500));
        assert_ne!(c, a, "otra fuente, otra intervención");
        let (d, text) = s.push(&u(RemoteAudio, "otra cosa", 9_000, 10_000));
        assert_ne!(d, a, "tras una pausa larga empieza otra");
        assert_eq!(text, "otra cosa");
    }

    #[test]
    fn similar_questions_are_detected() {
        assert!(
            question_similarity(
                "¿Cómo funciona el ORM de Odoo?",
                "cómo funciona el ORM de Odoo"
            ) > 0.9
        );
        assert!(question_similarity("¿Cómo funciona el ORM?", "¿Cuánto cuesta la licencia?") < 0.3);
        assert_eq!(question_similarity("", "algo"), 0.0);
    }
}
