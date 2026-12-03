//! Batería de regresión del seguimiento por voz (QA de la fase 5).
//!
//! Simula lecturas de un guion propio con transcripciones por turnos (parciales y finales) y
//! distintos tipos de ruido, con un generador pseudoaleatorio con semilla (reproducible). En cada
//! final se compara el cursor con la posición real del lector: acierto si la diferencia es de
//! ±5 palabras como máximo (objetivo inicial de SPEC §5.5: ≥ 95 % de aciertos).

use super::tracker::{TrackerConfig, VoiceTracker};

pub const SCRIPT: &str = "Buenos días a todos los miembros del jurado y a las personas que nos \
acompañan. Mi nombre es Joshua y hoy presento mi trabajo de tesis titulado Meeting Copilot, un \
asistente de escritorio para reuniones y exposiciones. El problema que aborda este trabajo es \
conocido por cualquiera que haya participado en una reunión importante: es difícil escuchar, tomar \
notas y pensar una buena respuesta al mismo tiempo. Lo mismo ocurre cuando damos una exposición y \
debemos recordar el orden de las ideas sin perder el contacto con el público. \
La solución propuesta es una aplicación de escritorio que captura el audio de forma explícita y con \
consentimiento, lo transcribe en tiempo real y ayuda a seguir el guion de la exposición. La \
aplicación está construida con Rust y Tauri en el núcleo, y con React en la interfaz. Rust controla \
la captura de audio, la transcripción en tiempo real, la alineación del guion y la comunicación con \
los proveedores. La interfaz solo presenta la información y nunca accede a las credenciales. \
El teleprompter tiene tres modos de funcionamiento. En el modo manual, el presentador avanza con el \
teclado o con el ratón. En el modo temporizado, el texto avanza a una velocidad configurable entre \
ochenta y doscientas veinte palabras por minuto. En el modo por voz, el sistema escucha al \
presentador y alinea lo que dice con el guion, palabra por palabra, sin usar modelos de lenguaje. \
Para medir la calidad del seguimiento se construyó una batería de pruebas con lecturas simuladas. \
En el año 2024 se realizaron las primeras pruebas y en 2025 se completó la implementación. Los \
resultados muestran que la latencia de la transcripción es inferior a dos segundos en el percentil \
noventa y cinco. Como trabajo futuro se propone el seguimiento de paráfrasis y la sugerencia de \
respuestas a preguntas del público. Para terminar, quiero agradecer a mi familia, a mis profesores y \
a todas las personas que hicieron posible este trabajo. Muchas gracias por su atención.";

/// Generador congruencial lineal: determinista y sin dependencias.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Noise {
    /// % de palabras mal transcritas (una letra cambiada).
    pub typo: u64,
    /// % de palabras que el reconocedor omite.
    pub drop: u64,
    /// % de muletillas insertadas.
    pub filler: u64,
    /// % de turnos vacíos (pausas).
    pub pause: u64,
    /// % de turnos en los que el lector se salta una frase.
    pub skip: u64,
    /// % de turnos en los que el lector repite las últimas palabras antes de seguir.
    pub repeat: u64,
    /// % de turnos de improvisación (palabras ajenas al guion).
    pub improvise: u64,
    /// El lector dice los números con palabras («dos mil veinticuatro»).
    pub spoken_numbers: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Score {
    pub checkpoints: usize,
    pub hits: usize,
    pub max_error: usize,
}

fn typo(word: &str, rng: &mut Rng) -> String {
    let mut chars: Vec<char> = word.chars().collect();
    if chars.len() > 4 {
        let i = 1 + rng.below(chars.len() as u64 - 2) as usize;
        chars[i] = if chars[i] == 'e' { 'a' } else { 'e' };
    }
    chars.into_iter().collect()
}

fn spoken_form(word: &str, numbers: bool) -> String {
    let w = word.trim_end_matches(['.', ',', ':']);
    match (numbers, w) {
        (true, "2024") => "dos mil veinticuatro".into(),
        (true, "2025") => "dos mil veinticinco".into(),
        _ => word.to_string(),
    }
}

const FILLERS: [&str; 4] = ["eh", "este", "bueno", "o sea"];
const IMPROVISED: &str = "y aquí quiero hacer un paréntesis para comentarles una anécdota que \
    me pasó durante el desarrollo del proyecto con el equipo";

/// Simula una lectura completa y puntúa el cursor en cada final.
pub fn simulate(seed: u64, noise: Noise, cfg: TrackerConfig) -> Score {
    let words: Vec<String> = SCRIPT.split_whitespace().map(String::from).collect();
    let mut tracker = VoiceTracker::new(&words, cfg);
    let mut rng = Rng(seed);
    let mut pos = 0; // siguiente palabra del guion que va a leer
    let mut turn = 0;
    let mut score = Score {
        checkpoints: 0,
        hits: 0,
        max_error: 0,
    };
    while pos < words.len() {
        turn += 1;
        let segment = format!("mic-1-{turn}");
        let mut spoken: Vec<String> = Vec::new();
        if rng.chance(noise.pause) {
            tracker.on_final(&segment, "");
        } else if rng.chance(noise.improvise) {
            spoken.extend(
                IMPROVISED
                    .split_whitespace()
                    .take(6 + rng.below(8) as usize)
                    .map(String::from),
            );
        } else {
            if rng.chance(noise.skip) {
                pos = (pos + 10 + rng.below(10) as usize).min(words.len() - 1);
            }
            if rng.chance(noise.repeat) && pos > 6 {
                let back = 3 + rng.below(4) as usize;
                for w in &words[pos - back..pos] {
                    spoken.push(w.clone());
                }
            }
            let len = 3 + rng.below(9) as usize;
            let end = (pos + len).min(words.len());
            for w in &words[pos..end] {
                if rng.chance(noise.drop) {
                    continue;
                }
                if rng.chance(noise.filler) {
                    spoken.push(FILLERS[rng.below(4) as usize].into());
                }
                let w = spoken_form(w, noise.spoken_numbers);
                spoken.push(if rng.chance(noise.typo) {
                    typo(&w, &mut rng)
                } else {
                    w
                });
            }
            pos = end;
        }
        if spoken.is_empty() {
            continue;
        }
        // Parciales crecientes y final, como en el proveedor.
        for k in [spoken.len() / 3, (2 * spoken.len()) / 3] {
            if k > 0 {
                tracker.on_partial(&segment, &spoken[..k].join(" "));
            }
        }
        tracker.on_final(&segment, &spoken.join(" "));
        let error = tracker.word().abs_diff(pos.min(words.len() - 1));
        score.checkpoints += 1;
        score.max_error = score.max_error.max(error);
        if error <= 5 {
            score.hits += 1;
        }
    }
    score
}

/// Escenarios de la batería: (nombre, ruido).
pub fn scenarios() -> Vec<(&'static str, Noise)> {
    vec![
        ("literal", Noise::default()),
        (
            "errores de transcripción",
            Noise {
                typo: 12,
                drop: 5,
                filler: 6,
                ..Default::default()
            },
        ),
        (
            "pausas",
            Noise {
                pause: 25,
                ..Default::default()
            },
        ),
        (
            "omisiones",
            Noise {
                skip: 12,
                ..Default::default()
            },
        ),
        (
            "repeticiones",
            Noise {
                repeat: 20,
                ..Default::default()
            },
        ),
        (
            "improvisación",
            Noise {
                improvise: 12,
                ..Default::default()
            },
        ),
        (
            "números dichos con palabras",
            Noise {
                spoken_numbers: true,
                ..Default::default()
            },
        ),
        (
            "todo combinado",
            Noise {
                typo: 8,
                drop: 3,
                filler: 4,
                pause: 10,
                skip: 5,
                repeat: 8,
                improvise: 5,
                spoken_numbers: true,
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Promedio de 20 lecturas (semillas distintas) por escenario. Ejecutar con
    /// `cargo test corpus -- --nocapture` para ver la tabla.
    #[test]
    fn regression_battery_meets_target() {
        let mut failures = Vec::new();
        for (name, noise) in scenarios() {
            let (mut checkpoints, mut hits, mut max_error) = (0, 0, 0);
            for seed in 1..=20 {
                let s = simulate(seed, noise, TrackerConfig::default());
                checkpoints += s.checkpoints;
                hits += s.hits;
                max_error = max_error.max(s.max_error);
            }
            let rate = hits as f64 / checkpoints as f64;
            eprintln!(
                "{name:<28} {:>5.1} %  ({hits}/{checkpoints} puntos, error máx. {max_error} palabras)",
                rate * 100.0
            );
            if rate < 0.95 {
                failures.push(format!("{name}: {:.1} %", rate * 100.0));
            }
        }
        assert!(failures.is_empty(), "por debajo del 95 %: {failures:?}");
    }
}
