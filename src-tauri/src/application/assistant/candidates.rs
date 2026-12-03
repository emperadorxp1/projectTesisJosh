//! Reglas de candidatura (SPEC §5.3): filtro amplio y barato antes de la clasificación con IA.
//!
//! No depende solo de los signos de interrogación: también reconoce palabras interrogativas al
//! principio, preguntas de sí/no y peticiones implícitas («explícame…», «tell me…»). Prioriza no
//! perder preguntas (exhaustividad); la precisión la aporta la clasificación posterior.

use crate::application::voice::normalize::normalize_word;

/// Por qué una intervención es candidata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// Signo de interrogación.
    QuestionMark,
    /// Empieza por una palabra interrogativa.
    Interrogative,
    /// Pregunta de sí/no («¿puedes…», «can you…»).
    YesNo,
    /// Petición implícita («explícame», «tell me about»).
    Request,
    /// Expresión de duda («tengo una duda», «mi pregunta es»).
    Doubt,
}

const FILLERS: &[&str] = &[
    "y", "bueno", "oye", "entonces", "pero", "pues", "a", "ver", "vale", "ok", "okay", "so", "and",
    "but", "well", "hey", "now", "um", "uh", "eh", "mira", "perdon", "disculpa", "sorry", "then",
    "also", "ademas", "otra", "cosa", "una", "pregunta",
];

const INTERROGATIVES: &[&str] = &[
    "que", "como", "cuando", "donde", "adonde", "quien", "quienes", "cual", "cuales", "cuanto",
    "cuanta", "cuantos", "cuantas", "porque", "what", "how", "why", "when", "where", "who", "whom",
    "which", "whose",
];

const YES_NO: &[&str] = &[
    "puedes",
    "puede",
    "pueden",
    "podrias",
    "podria",
    "podrian",
    "sabes",
    "sabe",
    "sabrias",
    "tienes",
    "tiene",
    "tienen",
    "hay",
    "crees",
    "cree",
    "has",
    "han",
    "habeis",
    "conoces",
    "conoce",
    "usas",
    "usan",
    "utilizas",
    "seria",
    "harias",
    "haria",
    "deberiamos",
    "can",
    "could",
    "would",
    "will",
    "do",
    "does",
    "did",
    "is",
    "are",
    "was",
    "were",
    "have",
    "has",
    "should",
    "shall",
    "may",
    "might",
];

/// Peticiones implícitas: secuencias de palabras normalizadas en cualquier posición.
const REQUESTS: &[&[&str]] = &[
    &["explicame"],
    &["explicanos"],
    &["explica"],
    &["cuentame"],
    &["cuentanos"],
    &["dime"],
    &["dinos"],
    &["describe"],
    &["describeme"],
    &["describenos"],
    &["hablame"],
    &["hablanos"],
    &["comentame"],
    &["comentanos"],
    &["detallame"],
    &["muestrame"],
    &["ensename"],
    &["dame"],
    &["danos"],
    &["me", "gustaria", "saber"],
    &["nos", "gustaria", "saber"],
    &["quisiera", "saber"],
    &["quiero", "saber"],
    &["queremos", "saber"],
    &["necesito", "saber"],
    &["me", "interesa", "saber"],
    &["me", "puedes"],
    &["nos", "puedes"],
    &["me", "podrias"],
    &["nos", "podrias"],
    &["como", "resolverias"],
    &["como", "harias"],
    &["que", "opinas"],
    &["que", "piensas"],
    &["explain"],
    &["tell", "me"],
    &["tell", "us"],
    &["walk", "me", "through"],
    &["walk", "us", "through"],
    &["describe"],
    &["id", "like", "to", "know"],
    &["i", "would", "like", "to", "know"],
    &["i", "wonder"],
    &["can", "you"],
    &["could", "you"],
    &["would", "you"],
];

const DOUBTS: &[&[&str]] = &[
    &["tengo", "una", "duda"],
    &["tengo", "una", "pregunta"],
    &["mi", "pregunta", "es"],
    &["la", "pregunta", "es"],
    &["me", "pregunto"],
    &["no", "me", "queda", "claro"],
    &["no", "entiendo"],
    &["my", "question", "is"],
    &["i", "have", "a", "question"],
    &["not", "sure", "i", "understand"],
];

fn contains_seq(words: &[String], seq: &[&str]) -> bool {
    words
        .windows(seq.len())
        .any(|w| w.iter().zip(seq).all(|(a, b)| a == b))
}

/// Mínimo de palabras para considerar una intervención (evita «¿sí?», «¿qué?»).
pub const MIN_WORDS: usize = 3;

/// Devuelve la señal principal si la intervención puede contener una pregunta.
pub fn candidate(text: &str) -> Option<Cue> {
    let words: Vec<String> = text
        .split_whitespace()
        .map(normalize_word)
        .filter(|w| !w.is_empty())
        .collect();
    if words.len() < MIN_WORDS {
        return None;
    }
    if text.contains('?') || text.contains('¿') {
        return Some(Cue::QuestionMark);
    }
    // Primera palabra significativa, saltando muletillas.
    let first = words.iter().position(|w| !FILLERS.contains(&w.as_str()));
    if let Some(i) = first {
        let w = words[i].as_str();
        let next = words.get(i + 1).map(String::as_str);
        if INTERROGATIVES.contains(&w)
            || (w == "por" && next == Some("que"))
            || (w == "para" && next == Some("que"))
        {
            return Some(Cue::Interrogative);
        }
        if YES_NO.contains(&w) {
            return Some(Cue::YesNo);
        }
    }
    if REQUESTS.iter().any(|seq| contains_seq(&words, seq)) {
        return Some(Cue::Request);
    }
    if DOUBTS.iter().any(|seq| contains_seq(&words, seq)) {
        return Some(Cue::Doubt);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_and_implicit_questions() {
        assert_eq!(candidate("¿Cómo funciona el ORM?"), Some(Cue::QuestionMark));
        assert_eq!(
            candidate("Explícame cómo resolverías este problema"),
            Some(Cue::Request)
        );
        assert_eq!(
            candidate("bueno y cómo lo desplegaste en producción"),
            Some(Cue::Interrogative)
        );
        assert_eq!(candidate("por qué elegiste Rust"), Some(Cue::Interrogative));
        assert_eq!(candidate("puedes contarnos un poco más"), Some(Cue::YesNo));
        assert_eq!(
            candidate("tell me about your last project"),
            Some(Cue::Request)
        );
        assert_eq!(
            candidate("how would you scale this service"),
            Some(Cue::Interrogative)
        );
        assert_eq!(
            candidate("tengo una duda sobre la base de datos"),
            Some(Cue::Doubt)
        );
    }

    #[test]
    fn statements_and_short_fillers_are_not_candidates() {
        assert_eq!(candidate("Hoy vamos a revisar el presupuesto."), None);
        assert_eq!(candidate("Perfecto, seguimos con el siguiente punto"), None);
        assert_eq!(candidate("¿Sí?"), None);
        assert_eq!(candidate("vale"), None);
        assert_eq!(candidate("I think that's a good idea"), None);
    }
}
