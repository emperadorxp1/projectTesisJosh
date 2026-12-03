//! Detección de turnos en el cliente (VAD por energía), sobre PCM16 mono.
//!
//! `gpt-live-transcribe` no admite VAD del servidor: el cliente decide cuándo termina un turno
//! (D-008). Solo se envía audio con voz más un pre-roll, lo que además reduce el coste.
//!
//! Ajustes respecto al spike (D-017):
//! - cierre tras 900 ms de silencio, en lugar de 700, para no partir frases en pausas breves;
//! - un turno con menos de `min_turn_ms` de voz no se cierra en la primera pausa: espera a la
//!   siguiente intervención (así el modelo tiene contexto) salvo que el silencio supere
//!   `max_gap_ms`;
//! - al llegar a `max_turn_ms`, el corte espera a una pausa corta (`soft_cut_ms`) y solo se
//!   fuerza a mitad de palabra pasado `hard_extra_ms`.

use std::collections::VecDeque;

use crate::audio::level::rms;

#[derive(Debug, Clone, PartialEq)]
pub enum GateAction {
    Append(Vec<i16>),
    /// Fin de turno. Tiempos en ms del reloj del detector (muestras procesadas).
    Commit {
        start_ms: u64,
        end_ms: u64,
    },
}

#[derive(Debug, Clone)]
pub struct TurnConfig {
    pub sample_rate: u32,
    /// Umbral de RMS (0..1) para considerar que hay voz (0,01 ≈ -40 dBFS).
    pub threshold: f32,
    /// Silencio continuo tras el que se cierra el turno.
    pub hangover_ms: u32,
    /// Audio previo al inicio de voz que también se envía, para no cortar la primera sílaba.
    pub preroll_ms: u32,
    /// Voz mínima para cerrar un turno en la primera pausa.
    pub min_turn_ms: u32,
    /// Silencio a partir del cual un turno corto se cierra igualmente.
    pub max_gap_ms: u32,
    /// Duración a partir de la cual se busca una pausa para cortar.
    pub max_turn_ms: u32,
    /// Pausa que basta para cortar un turno que ya superó `max_turn_ms`.
    pub soft_cut_ms: u32,
    /// Margen tras `max_turn_ms` antes de cortar aunque no haya pausa.
    pub hard_extra_ms: u32,
}

impl Default for TurnConfig {
    fn default() -> Self {
        Self {
            sample_rate: 24_000,
            threshold: 0.01,
            hangover_ms: 900,
            preroll_ms: 300,
            min_turn_ms: 1_200,
            max_gap_ms: 3_000,
            max_turn_ms: 15_000,
            soft_cut_ms: 250,
            hard_extra_ms: 5_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Idle,
    /// Enviando audio de un turno abierto.
    Speaking,
    /// Turno corto en espera: no se envía el silencio, pero el turno sigue abierto.
    Holding,
}

pub struct TurnGate {
    cfg: TurnConfig,
    state: State,
    /// Muestras procesadas desde el inicio (reloj del detector).
    clock: u64,
    turn_start: u64,
    last_voice_end: u64,
    voiced_samples: u64,
    silence_samples: u64,
    preroll: VecDeque<i16>,
    scratch: Vec<f32>,
}

impl TurnGate {
    pub fn new(cfg: TurnConfig) -> Self {
        Self {
            cfg,
            state: State::Idle,
            clock: 0,
            turn_start: 0,
            last_voice_end: 0,
            voiced_samples: 0,
            silence_samples: 0,
            preroll: VecDeque::new(),
            scratch: Vec::new(),
        }
    }

    fn ms(&self, samples: u64) -> u64 {
        samples * 1000 / self.cfg.sample_rate.max(1) as u64
    }

    fn samples(&self, ms: u32) -> u64 {
        ms as u64 * self.cfg.sample_rate as u64 / 1000
    }

    /// Reloj del detector en ms (para traducir tiempos al reloj de la sesión).
    pub fn clock_ms(&self) -> u64 {
        self.ms(self.clock)
    }

    /// Hay un turno abierto (enviando o en espera).
    pub fn in_turn(&self) -> bool {
        self.state != State::Idle
    }

    fn commit(&mut self) -> GateAction {
        let action = GateAction::Commit {
            start_ms: self.ms(self.turn_start),
            end_ms: self.ms(self.last_voice_end),
        };
        self.state = State::Idle;
        self.voiced_samples = 0;
        self.silence_samples = 0;
        action
    }

    pub fn push(&mut self, chunk: &[i16]) -> Vec<GateAction> {
        let mut actions = Vec::new();
        if chunk.is_empty() {
            return actions;
        }
        self.scratch.clear();
        self.scratch
            .extend(chunk.iter().map(|&s| s as f32 / i16::MAX as f32));
        let voiced = rms(&self.scratch) >= self.cfg.threshold;
        let n = chunk.len() as u64;
        let chunk_start = self.clock;
        self.clock += n;

        match self.state {
            State::Idle => {
                if voiced {
                    let mut first: Vec<i16> = self.preroll.drain(..).collect();
                    self.turn_start = chunk_start - first.len() as u64;
                    first.extend_from_slice(chunk);
                    actions.push(GateAction::Append(first));
                    self.state = State::Speaking;
                    self.voiced_samples = n;
                    self.silence_samples = 0;
                    self.last_voice_end = self.clock;
                } else {
                    self.keep_preroll(chunk);
                }
            }
            State::Holding => {
                if voiced {
                    // Continúa el mismo turno: el silencio intermedio no se envía, solo el pre-roll.
                    let mut first: Vec<i16> = self.preroll.drain(..).collect();
                    first.extend_from_slice(chunk);
                    actions.push(GateAction::Append(first));
                    self.state = State::Speaking;
                    self.voiced_samples += n;
                    self.silence_samples = 0;
                    self.last_voice_end = self.clock;
                } else {
                    self.keep_preroll(chunk);
                    self.silence_samples += n;
                    if self.silence_samples >= self.samples(self.cfg.max_gap_ms) {
                        actions.push(self.commit());
                    }
                }
            }
            State::Speaking => {
                actions.push(GateAction::Append(chunk.to_vec()));
                if voiced {
                    self.voiced_samples += n;
                    self.silence_samples = 0;
                    self.last_voice_end = self.clock;
                } else {
                    self.silence_samples += n;
                }
                let turn_len = self.clock - self.turn_start;
                let long = turn_len >= self.samples(self.cfg.max_turn_ms);
                if self.silence_samples >= self.samples(self.cfg.hangover_ms) {
                    if self.voiced_samples >= self.samples(self.cfg.min_turn_ms) {
                        actions.push(self.commit());
                    } else {
                        self.state = State::Holding;
                        self.preroll.clear();
                    }
                } else if long && self.silence_samples >= self.samples(self.cfg.soft_cut_ms) {
                    actions.push(self.commit());
                } else if turn_len
                    >= self.samples(self.cfg.max_turn_ms) + self.samples(self.cfg.hard_extra_ms)
                {
                    self.last_voice_end = self.clock;
                    actions.push(self.commit());
                    // El habla sigue: el siguiente bloque abre un turno nuevo sin pre-roll.
                    self.preroll.clear();
                }
            }
        }
        actions
    }

    fn keep_preroll(&mut self, chunk: &[i16]) {
        let max = self.samples(self.cfg.preroll_ms) as usize;
        self.preroll.extend(chunk.iter().copied());
        while self.preroll.len() > max {
            self.preroll.pop_front();
        }
    }

    /// Cierra el turno abierto, si lo hay (al parar, pausar o tras una discontinuidad).
    pub fn flush(&mut self) -> Option<GateAction> {
        self.in_turn().then(|| self.commit())
    }

    /// Olvida el turno abierto sin cerrarlo (p. ej. si se perdió la conexión).
    pub fn reset(&mut self) {
        self.state = State::Idle;
        self.voiced_samples = 0;
        self.silence_samples = 0;
        self.preroll.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: usize = 24_000;

    fn voice(ms: usize) -> Vec<i16> {
        (0..SR * ms / 1000)
            .map(|i| ((i as f32 * 0.2).sin() * 8000.0) as i16)
            .collect()
    }
    fn silence(ms: usize) -> Vec<i16> {
        vec![0; SR * ms / 1000]
    }
    /// Empuja `ms` de audio en bloques de 20 ms, como la sesión de captura.
    fn feed(g: &mut TurnGate, out: &mut Vec<GateAction>, voiced: bool, ms: usize) {
        for _ in 0..ms / 20 {
            out.extend(g.push(&if voiced { voice(20) } else { silence(20) }));
        }
    }
    fn commits(a: &[GateAction]) -> Vec<(u64, u64)> {
        a.iter()
            .filter_map(|x| match x {
                GateAction::Commit { start_ms, end_ms } => Some((*start_ms, *end_ms)),
                _ => None,
            })
            .collect()
    }
    fn sent_ms(a: &[GateAction]) -> usize {
        a.iter()
            .map(|x| match x {
                GateAction::Append(s) => s.len() * 1000 / SR,
                _ => 0,
            })
            .sum()
    }

    #[test]
    fn silence_sends_nothing() {
        let mut g = TurnGate::new(TurnConfig::default());
        let mut a = Vec::new();
        feed(&mut g, &mut a, false, 5_000);
        assert!(a.is_empty());
    }

    #[test]
    fn sentence_then_silence_commits_with_times() {
        let mut g = TurnGate::new(TurnConfig::default());
        let mut a = Vec::new();
        feed(&mut g, &mut a, false, 1_000);
        feed(&mut g, &mut a, true, 2_000);
        feed(&mut g, &mut a, false, 1_000);
        // Empieza 300 ms antes de la voz (pre-roll) y acaba al final de la voz.
        assert_eq!(commits(&a), vec![(700, 3_000)]);
        assert!(!g.in_turn());
    }

    #[test]
    fn pause_under_hangover_does_not_split() {
        let mut g = TurnGate::new(TurnConfig::default());
        let mut a = Vec::new();
        feed(&mut g, &mut a, true, 1_500);
        feed(&mut g, &mut a, false, 800); // pausa al respirar: antes partía la frase
        feed(&mut g, &mut a, true, 1_500);
        assert!(commits(&a).is_empty());
        assert!(g.in_turn());
    }

    #[test]
    fn short_turn_waits_for_the_next_one() {
        let mut g = TurnGate::new(TurnConfig::default());
        let mut a = Vec::new();
        feed(&mut g, &mut a, true, 500); // "Hot Wheels"
        feed(&mut g, &mut a, false, 1_500);
        assert!(commits(&a).is_empty(), "un turno corto no se cierra solo");
        feed(&mut g, &mut a, true, 1_500);
        feed(&mut g, &mut a, false, 1_000);
        // Un único turno con las dos intervenciones; el silencio largo intermedio no se envía.
        assert_eq!(commits(&a), vec![(0, 3_500)]);
        // 500 voz + 900 de espera + 300 pre-roll + 1500 voz + 900 de cierre: los 600 ms en espera no.
        assert_eq!(sent_ms(&a), 4_100);
    }

    #[test]
    fn short_turn_commits_after_a_long_gap() {
        let mut g = TurnGate::new(TurnConfig::default());
        let mut a = Vec::new();
        feed(&mut g, &mut a, true, 400); // "Sí."
        feed(&mut g, &mut a, false, 4_000);
        assert_eq!(commits(&a), vec![(0, 400)]);
    }

    #[test]
    fn long_turn_cuts_at_a_short_pause() {
        let cfg = TurnConfig {
            max_turn_ms: 3_000,
            ..Default::default()
        };
        let mut g = TurnGate::new(cfg);
        let mut a = Vec::new();
        feed(&mut g, &mut a, true, 3_500);
        assert!(commits(&a).is_empty(), "no corta a mitad de palabra");
        feed(&mut g, &mut a, false, 300);
        assert_eq!(commits(&a).len(), 1);
    }

    #[test]
    fn long_turn_without_pauses_is_hard_cut() {
        let cfg = TurnConfig {
            max_turn_ms: 2_000,
            hard_extra_ms: 1_000,
            ..Default::default()
        };
        let mut g = TurnGate::new(cfg);
        let mut a = Vec::new();
        feed(&mut g, &mut a, true, 6_100);
        assert_eq!(commits(&a).len(), 2);
    }

    #[test]
    fn preroll_is_prepended() {
        let mut g = TurnGate::new(TurnConfig::default());
        g.push(&silence(500));
        match &g.push(&voice(100))[0] {
            GateAction::Append(s) => assert_eq!(s.len(), SR * 400 / 1000),
            _ => panic!("se esperaba Append"),
        }
    }

    #[test]
    fn flush_and_reset() {
        let mut g = TurnGate::new(TurnConfig::default());
        assert_eq!(g.flush(), None);
        g.push(&voice(100));
        assert!(matches!(g.flush(), Some(GateAction::Commit { .. })));
        g.push(&voice(100));
        g.reset();
        assert!(!g.in_turn());
        assert_eq!(g.flush(), None);
    }
}
