//! Alineación de las últimas palabras dichas con una ventana del guion (SPEC §5.5, pasos 4–5).
//!
//! Alineación local (Smith-Waterman) a nivel de palabra: el fragmento dicho puede empezar y
//! terminar en cualquier punto de la ventana, tolera palabras mal transcritas (similitud por
//! caracteres), palabras añadidas al hablar y palabras del guion saltadas. Es determinista y no
//! usa modelos de lenguaje (D-004).

use std::ops::Range;

use super::normalize::Token;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlignParams {
    /// Similitud mínima (0–1) para considerar que dos palabras coinciden.
    pub match_threshold: f32,
    /// Puntuación de dos palabras alineadas que no coinciden.
    pub mismatch: f32,
    /// Palabra dicha que no está en el guion (improvisación, muletilla).
    pub gap_spoken: f32,
    /// Palabra del guion que no se dijo (omisión).
    pub gap_script: f32,
    /// Penalización por cada palabra dicha después del final de la coincidencia.
    pub trailing: f32,
}

impl Default for AlignParams {
    fn default() -> Self {
        Self {
            match_threshold: 0.75,
            mismatch: -0.6,
            gap_spoken: -0.4,
            gap_script: -0.5,
            trailing: 0.25,
        }
    }
}

/// Coincidencia que termina en la palabra `end` del guion (índice de token, absoluto).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub end: usize,
    pub score: f32,
    /// Palabras que coinciden en la alineación.
    pub matched: usize,
    /// Palabras dichas después de `end` (aún sin alinear).
    pub trailing: usize,
    /// Coincidencias entre las palabras recientes (desde `recent_from`).
    pub recent: usize,
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != cb);
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Similitud entre dos palabras normalizadas (0–1). Las cifras y las palabras cortas solo
/// coinciden si son idénticas.
pub fn similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    let numeric = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if numeric(a) || numeric(b) {
        return 0.0;
    }
    let (la, lb) = (a.chars().count(), b.chars().count());
    let max = la.max(lb);
    // Descartes rápidos: palabras cortas solo exactas; con mucha diferencia de longitud la
    // similitud no puede llegar al umbral habitual.
    if la.min(lb) <= 3 || (la.abs_diff(lb) as f32) > 0.3 * max as f32 {
        return 0.0;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    1.0 - levenshtein(&a, &b) as f32 / max as f32
}

#[derive(Clone, Copy, Default)]
struct Cell {
    score: f32,
    matched: usize,
    recent: usize,
}

/// Mejor coincidencia que termina en cada palabra de `range`, ordenadas de mayor a menor
/// puntuación. Solo se devuelven finales en una palabra que coincide. `recent_from` marca desde
/// qué palabra dicha se cuentan las coincidencias recientes (`Hit::recent`).
pub fn align(
    script: &[Token],
    range: Range<usize>,
    spoken: &[String],
    recent_from: usize,
    p: &AlignParams,
) -> Vec<Hit> {
    let range = range.start.min(script.len())..range.end.min(script.len());
    let window = &script[range.clone()];
    let (m, n) = (spoken.len(), window.len());
    if m == 0 || n == 0 {
        return Vec::new();
    }
    let mut prev = vec![Cell::default(); n + 1];
    let mut cur = vec![Cell::default(); n + 1];
    // Mejor final por columna: (puntuación ajustada, coincidencias, palabras posteriores).
    let mut best: Vec<Option<(f32, usize, usize, usize)>> = vec![None; n];
    for (i, word) in spoken.iter().enumerate() {
        cur[0] = Cell::default();
        for j in 0..n {
            let sim = similarity(word, &window[j].norm);
            let is_match = sim >= p.match_threshold;
            let diag = Cell {
                score: prev[j].score + if is_match { sim } else { p.mismatch },
                matched: prev[j].matched + usize::from(is_match),
                recent: prev[j].recent + usize::from(is_match && i >= recent_from),
            };
            let up = Cell {
                score: prev[j + 1].score + p.gap_spoken,
                ..prev[j + 1]
            };
            let left = Cell {
                score: cur[j].score + p.gap_script,
                ..cur[j]
            };
            let mut c = [diag, up, left]
                .into_iter()
                .max_by(|a, b| a.score.total_cmp(&b.score))
                .unwrap_or_default();
            if c.score <= 0.0 {
                c = Cell::default();
            }
            cur[j + 1] = c;
            if is_match && c.score > 0.0 && c.score == diag.score {
                let trailing = m - 1 - i;
                let adjusted = c.score - p.trailing * trailing as f32;
                if best[j].is_none_or(|(s, ..)| adjusted > s) {
                    best[j] = Some((adjusted, c.matched, trailing, c.recent));
                }
            }
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    let mut hits: Vec<Hit> = best
        .into_iter()
        .enumerate()
        .filter_map(|(j, b)| {
            b.map(|(score, matched, trailing, recent)| Hit {
                end: range.start + j,
                score,
                matched,
                trailing,
                recent,
            })
        })
        .filter(|h| h.score > 0.0)
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.end.cmp(&b.end)));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::voice::normalize::{normalize_text, tokenize};

    fn script(text: &str) -> Vec<Token> {
        let words: Vec<&str> = text.split_whitespace().collect();
        tokenize(&words)
    }

    #[test]
    fn similarity_tolerates_small_transcription_errors() {
        assert_eq!(similarity("presentacion", "presentacion"), 1.0);
        assert!(similarity("presentacion", "presentasion") >= 0.9);
        assert!(similarity("tesis", "tesis") == 1.0);
        assert_eq!(similarity("los", "las"), 0.0, "palabras cortas: exactas");
        assert_eq!(similarity("2024", "2025"), 0.0, "cifras: exactas");
        assert!(similarity("casa", "perro") < 0.75);
    }

    #[test]
    fn finds_the_spoken_fragment() {
        let s = script("buenos dias a todos hoy presento mi trabajo de tesis sobre reuniones");
        let spoken = normalize_text("presento mi trabajo de tesis");
        let hits = align(&s, 0..s.len(), &spoken, 0, &AlignParams::default());
        assert_eq!(hits[0].end, 9);
        assert_eq!(hits[0].matched, 5);
        assert_eq!(hits[0].trailing, 0);
    }

    #[test]
    fn tolerates_errors_insertions_and_omissions() {
        let s = script("el sistema captura el audio del microfono y lo transcribe en tiempo real");
        // «mmm» añadida, «microfono» mal transcrita y «del» omitida.
        let spoken = normalize_text("captura el mmm audio microfomo y lo transcribe");
        let hits = align(&s, 0..s.len(), &spoken, 0, &AlignParams::default());
        assert_eq!(s[hits[0].end].norm, "transcribe");
        assert!(hits[0].matched >= 6, "{:?}", hits[0]);
    }

    #[test]
    fn respects_the_window_and_trailing_words() {
        let s = script("uno dos tres cuatro cinco seis siete ocho nueve diez");
        let spoken = normalize_text("seis siete y entonces");
        let hits = align(&s, 0..s.len(), &spoken, 0, &AlignParams::default());
        assert_eq!((hits[0].end, hits[0].trailing), (6, 2));
        assert!(align(&s, 0..3, &spoken, 0, &AlignParams::default()).is_empty());
        assert!(align(&s, 0..s.len(), &[], 0, &AlignParams::default()).is_empty());
    }
}
