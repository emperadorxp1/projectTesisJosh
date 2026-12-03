//! Seguimiento de la lectura por voz (SPEC §5.5, pasos 3–7): decide cuándo mover el cursor.
//!
//! - Consulta: las últimas palabras finales del micrófono más el parcial en curso.
//! - Avance normal (continuidad): basta la confianza mínima.
//! - Saltos grandes o hacia atrás: más confianza y dos hipótesis seguidas que coincidan.
//! - Los parciales nunca mueven el cursor hacia atrás (histéresis ante revisiones).
//! - Silencio o improvisación: el cursor se queda. Tras varios fallos, la búsqueda se amplía a
//!   todo el guion; `resync` la amplía a petición del usuario.
//!
//! Umbrales y ventanas son hipótesis de ingeniería ajustadas con la batería de regresión (D-025).

use std::collections::VecDeque;

use super::aligner::{AlignParams, Hit, align};
use super::normalize::{Token, normalize_text, tokenize};

#[derive(Debug, Clone, PartialEq)]
pub struct TrackerConfig {
    /// Palabras dichas que se alinean en cada consulta.
    pub query_words: usize,
    /// Mínimo de palabras para intentar alinear.
    pub min_query: usize,
    /// Ventana de búsqueda alrededor del cursor (tokens).
    pub window_back: usize,
    pub window_ahead: usize,
    /// Coincidencias mínimas para mover el cursor.
    pub min_matched: usize,
    /// Coincidencias mínimas en lo recién dicho (el parcial o el final nuevo).
    pub min_recent: usize,
    /// Confianza mínima (puntuación / palabras consultadas) para avanzar.
    pub advance_confidence: f32,
    /// Confianza mínima para saltos grandes o hacia atrás.
    pub jump_confidence: f32,
    /// Avance a partir del cual se considera salto (tokens).
    pub big_jump: usize,
    /// Retroceso que se ignora (revisiones de la transcripción).
    pub back_tolerance: usize,
    /// Penalización por token de distancia al cursor.
    pub distance_weight: f32,
    /// Otra coincidencia lejana con al menos esta fracción de la puntuación hace la hipótesis ambigua.
    pub ambiguity_ratio: f32,
    pub ambiguity_gap: usize,
    /// Hipótesis finales fallidas seguidas antes de ampliar la búsqueda.
    pub failures_before_expand: u32,
    pub align: AlignParams,
}

impl Default for TrackerConfig {
    fn default() -> Self {
        Self {
            query_words: 8,
            min_query: 3,
            window_back: 20,
            window_ahead: 60,
            min_matched: 3,
            min_recent: 2,
            advance_confidence: 0.45,
            jump_confidence: 0.65,
            big_jump: 30,
            back_tolerance: 3,
            distance_weight: 0.02,
            ambiguity_ratio: 0.9,
            ambiguity_gap: 8,
            failures_before_expand: 3,
            align: AlignParams::default(),
        }
    }
}

/// Resultado de procesar una transcripción.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Update {
    /// El cursor se movió a la palabra original `word` (la siguiente por leer).
    Moved { word: usize, confidence: f32 },
    /// No hay evidencia suficiente: el cursor se queda.
    Held { confidence: f32 },
}

pub struct VoiceTracker {
    tokens: Vec<Token>,
    total_words: usize,
    cfg: TrackerConfig,
    /// Token siguiente por leer.
    cursor: usize,
    committed: VecDeque<String>,
    partial: Option<(String, Vec<String>)>,
    failures: u32,
    expanded: bool,
    pending_jump: Option<usize>,
}

impl VoiceTracker {
    pub fn new<S: AsRef<str>>(words: &[S], cfg: TrackerConfig) -> Self {
        Self {
            tokens: tokenize(words),
            total_words: words.len(),
            cfg,
            cursor: 0,
            committed: VecDeque::new(),
            partial: None,
            failures: 0,
            expanded: false,
            pending_jump: None,
        }
    }

    /// Palabra original del cursor.
    pub fn word(&self) -> usize {
        self.tokens
            .get(self.cursor)
            .map(|t| t.start)
            .unwrap_or(self.total_words.saturating_sub(1))
    }

    /// Sincroniza el cursor con una posición elegida a mano (navegación, clic, secciones).
    /// Olvida lo dicho hasta ahora para no arrastrar coincidencias antiguas.
    pub fn set_word(&mut self, word: usize) {
        self.cursor = self
            .tokens
            .iter()
            .position(|t| t.end > word)
            .unwrap_or(self.tokens.len());
        self.committed.clear();
        self.partial = None;
        self.failures = 0;
        self.expanded = false;
        self.pending_jump = None;
    }

    /// Resincronización explícita: la próxima hipótesis se busca en todo el guion.
    pub fn resync(&mut self) {
        self.committed.clear();
        self.partial = None;
        self.expanded = true;
        self.pending_jump = None;
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    pub fn on_partial(&mut self, segment: &str, text: &str) -> Option<Update> {
        let words = normalize_text(text);
        let fresh = words.len();
        self.partial = Some((segment.to_string(), words));
        self.evaluate(false, fresh)
    }

    pub fn on_final(&mut self, segment: &str, text: &str) -> Option<Update> {
        if self.partial.as_ref().is_some_and(|(s, _)| s == segment) {
            self.partial = None;
        }
        let words = normalize_text(text);
        let fresh = words.len();
        if fresh == 0 {
            return None; // silencio
        }
        self.committed.extend(words);
        let keep = self.cfg.query_words * 3;
        while self.committed.len() > keep {
            self.committed.pop_front();
        }
        self.evaluate(true, fresh)
    }

    fn query(&self) -> Vec<String> {
        let partial = self
            .partial
            .as_ref()
            .map(|(_, w)| w.as_slice())
            .unwrap_or(&[]);
        let all: Vec<&String> = self.committed.iter().chain(partial.iter()).collect();
        let from = all.len().saturating_sub(self.cfg.query_words);
        all[from..].iter().map(|s| (*s).clone()).collect()
    }

    /// `fresh`: palabras nuevas de esta transcripción (al final de la consulta).
    fn evaluate(&mut self, is_final: bool, fresh: usize) -> Option<Update> {
        let q = self.query();
        if q.len() < self.cfg.min_query || self.tokens.is_empty() || fresh == 0 {
            return None;
        }
        let fresh = fresh.min(q.len());
        let n = self.tokens.len();
        let range = if self.expanded {
            0..n
        } else {
            self.cursor.saturating_sub(self.cfg.window_back)
                ..(self.cursor + self.cfg.window_ahead).min(n)
        };
        let hits = align(&self.tokens, range, &q, q.len() - fresh, &self.cfg.align);
        // La siguiente palabra por leer es la posterior a la última coincidencia.
        let target_of = |h: &Hit| (h.end + 1).min(n);
        let weight = if self.expanded {
            self.cfg.distance_weight * 0.1
        } else {
            self.cfg.distance_weight
        };
        let ranked = |h: &Hit| h.score - weight * target_of(h).abs_diff(self.cursor) as f32;
        let Some(best) = hits
            .iter()
            .copied()
            .max_by(|a, b| ranked(a).total_cmp(&ranked(b)))
        else {
            return Some(self.fail(is_final, 0.0));
        };
        let confidence = (best.score / q.len() as f32).clamp(0.0, 1.0);
        if confidence < self.cfg.advance_confidence || best.matched < self.cfg.min_matched {
            return Some(self.fail(is_final, confidence));
        }
        // La evidencia debe venir de lo recién dicho, no solo de palabras ya usadas.
        if best.recent < self.cfg.min_recent.min(fresh) {
            return Some(self.fail(is_final, confidence));
        }
        let ambiguous = hits.iter().any(|h| {
            h.end.abs_diff(best.end) > self.cfg.ambiguity_gap
                && h.score >= self.cfg.ambiguity_ratio * best.score
        });

        let target = target_of(&best);
        let forward = target >= self.cursor;
        let delta = target.abs_diff(self.cursor);
        let continuous = forward && delta <= self.cfg.big_jump;

        if !forward && delta <= self.cfg.back_tolerance {
            // Revisión de la transcripción o lectura repetida de un par de palabras.
            return Some(Update::Held { confidence });
        }
        if continuous && !(ambiguous && self.expanded) {
            return Some(self.accept(target, confidence));
        }
        // Salto grande o retroceso: solo con hipótesis finales, confianza alta y sin ambigüedad.
        if !is_final || confidence < self.cfg.jump_confidence || ambiguous {
            return Some(Update::Held { confidence });
        }
        // Con la búsqueda ampliada (resincronización o fallos repetidos) basta una hipótesis.
        let confirmed = self.expanded || self.pending_jump.is_some_and(|p| p.abs_diff(target) <= 3);
        if confirmed {
            return Some(self.accept(target, confidence));
        }
        self.pending_jump = Some(target);
        Some(Update::Held { confidence })
    }

    fn accept(&mut self, target: usize, confidence: f32) -> Update {
        let moved = target != self.cursor;
        self.cursor = target;
        self.failures = 0;
        self.expanded = false;
        self.pending_jump = None;
        if moved {
            Update::Moved {
                word: self.word(),
                confidence,
            }
        } else {
            Update::Held { confidence }
        }
    }

    fn fail(&mut self, is_final: bool, confidence: f32) -> Update {
        if is_final && self.query().len() > self.cfg.min_query {
            self.failures += 1;
            if self.failures >= self.cfg.failures_before_expand {
                self.expanded = true;
            }
        }
        Update::Held { confidence }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "Buenos días a todos los miembros del jurado. Hoy voy a presentar mi \
        trabajo de tesis sobre un asistente para reuniones. El sistema captura el audio del \
        micrófono y lo transcribe en tiempo real. Además incluye un teleprompter que sigue la \
        voz del presentador. Para terminar quiero agradecer a mi familia y a mis profesores.";

    fn tracker() -> (VoiceTracker, Vec<String>) {
        let words: Vec<String> = SCRIPT.split_whitespace().map(String::from).collect();
        (VoiceTracker::new(&words, TrackerConfig::default()), words)
    }

    fn word_index(words: &[String], w: &str) -> usize {
        words
            .iter()
            .position(|x| x.trim_end_matches(['.', ',']) == w)
            .unwrap()
    }

    #[test]
    fn follows_literal_reading() {
        let (mut t, words) = tracker();
        let u = t.on_final("m-1", "Buenos días a todos los miembros");
        assert!(matches!(u, Some(Update::Moved { .. })), "{u:?}");
        assert_eq!(t.word(), word_index(&words, "del"));
        t.on_final("m-2", "del jurado hoy voy a presentar");
        assert_eq!(t.word(), word_index(&words, "mi"));
    }

    #[test]
    fn partials_advance_but_never_go_back() {
        let (mut t, words) = tracker();
        t.on_final("m-1", "Buenos días a todos los miembros del jurado hoy voy");
        let at = t.word();
        assert_eq!(at, word_index(&words, "voy") + 1);
        // Un parcial que repite el principio no hace retroceder.
        t.on_partial("m-2", "buenos días a todos");
        assert_eq!(t.word(), at);
        t.on_partial("m-2", "a presentar mi trabajo");
        assert_eq!(t.word(), word_index(&words, "de"));
    }

    #[test]
    fn silence_and_improvisation_keep_the_cursor() {
        let (mut t, _) = tracker();
        t.on_final("m-1", "Buenos días a todos los miembros del jurado");
        let at = t.word();
        assert_eq!(t.on_final("m-2", ""), None);
        let u = t.on_final("m-3", "bueno perdón se me olvidó lo que iba a decir");
        assert!(matches!(u, Some(Update::Held { .. })), "{u:?}");
        assert_eq!(t.word(), at);
    }

    #[test]
    fn skipping_a_sentence_moves_forward() {
        let (mut t, words) = tracker();
        t.on_final("m-1", "Buenos días a todos los miembros del jurado");
        // Se salta «Hoy voy a presentar… reuniones.»
        t.on_final("m-2", "el sistema captura el audio del micrófono");
        assert_eq!(t.word(), word_index(&words, "y"));
    }

    #[test]
    fn far_jumps_need_confirmation_and_resync_expands() {
        let (mut t, words) = tracker();
        t.on_final("m-1", "Buenos días a todos los miembros del jurado");
        let at = t.word();
        // Salto al final del guion (fuera de la ventana): no se mueve.
        t.on_final("m-2", "para terminar quiero agradecer a mi familia");
        assert_eq!(t.word(), at);
        // Tras resincronizar, se busca en todo el guion.
        t.resync();
        assert!(t.is_expanded());
        t.on_final("m-3", "para terminar quiero agradecer a mi familia");
        assert_eq!(t.word(), word_index(&words, "familia") + 1);
    }

    #[test]
    fn repeated_failures_expand_the_search() {
        let (mut t, words) = tracker();
        t.on_final("m-1", "Buenos días a todos los miembros del jurado");
        for i in 0..3 {
            t.on_final(
                &format!("x-{i}"),
                "esto no tiene nada que ver con el guion de hoy",
            );
        }
        assert!(t.is_expanded());
        t.on_final("m-4", "además incluye un teleprompter que sigue la voz");
        assert_eq!(t.word(), word_index(&words, "voz") + 1);
    }

    #[test]
    fn manual_navigation_resets_the_cursor() {
        let (mut t, words) = tracker();
        t.set_word(word_index(&words, "Además"));
        t.on_final("m-1", "además incluye un teleprompter");
        assert_eq!(t.word(), word_index(&words, "que"));
    }
}
