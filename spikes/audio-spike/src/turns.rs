//! Detección de turnos en el cliente (VAD por energía).
//!
//! `gpt-live-transcribe` no admite VAD del servidor: el cliente decide cuándo termina un turno
//! y envía `input_audio_buffer.commit`. Solo se envía audio con voz (más un pre-roll),
//! lo que además reduce el coste.

use std::collections::VecDeque;

use crate::level::rms;

#[derive(Debug, Clone, PartialEq)]
pub enum GateAction {
    Append(Vec<i16>),
    Commit,
}

#[derive(Debug, Clone)]
pub struct TurnConfig {
    pub sample_rate: u32,
    /// Umbral de RMS (0..1) para considerar que hay voz.
    pub threshold: f32,
    /// Silencio continuo tras el que se cierra el turno.
    pub hangover_ms: u32,
    /// Audio previo al inicio de voz que también se envía, para no cortar la primera sílaba.
    pub preroll_ms: u32,
    /// Duración máxima de un turno antes de forzar un commit.
    pub max_turn_ms: u32,
}

impl Default for TurnConfig {
    fn default() -> Self {
        Self {
            sample_rate: 24_000,
            threshold: 0.01,
            hangover_ms: 700,
            preroll_ms: 300,
            max_turn_ms: 15_000,
        }
    }
}

pub struct TurnGate {
    cfg: TurnConfig,
    speaking: bool,
    silence_ms: f64,
    turn_ms: f64,
    preroll: VecDeque<i16>,
}

impl TurnGate {
    pub fn new(cfg: TurnConfig) -> Self {
        Self {
            cfg,
            speaking: false,
            silence_ms: 0.0,
            turn_ms: 0.0,
            preroll: VecDeque::new(),
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking
    }

    pub fn push(&mut self, chunk: &[i16]) -> Vec<GateAction> {
        let mut actions = Vec::new();
        if chunk.is_empty() {
            return actions;
        }
        let as_f32: Vec<f32> = chunk.iter().map(|&s| s as f32 / i16::MAX as f32).collect();
        let voiced = rms(&as_f32) >= self.cfg.threshold;
        let dur_ms = chunk.len() as f64 * 1000.0 / self.cfg.sample_rate as f64;

        if self.speaking {
            actions.push(GateAction::Append(chunk.to_vec()));
            self.turn_ms += dur_ms;
            if voiced {
                self.silence_ms = 0.0;
            } else {
                self.silence_ms += dur_ms;
            }
            if self.silence_ms >= self.cfg.hangover_ms as f64 {
                actions.push(GateAction::Commit);
                self.speaking = false;
                self.silence_ms = 0.0;
                self.turn_ms = 0.0;
            } else if self.turn_ms >= self.cfg.max_turn_ms as f64 {
                actions.push(GateAction::Commit);
                self.turn_ms = 0.0;
            }
        } else if voiced {
            self.speaking = true;
            self.silence_ms = 0.0;
            self.turn_ms = dur_ms;
            let mut first: Vec<i16> = self.preroll.drain(..).collect();
            first.extend_from_slice(chunk);
            actions.push(GateAction::Append(first));
        } else {
            let max = (self.cfg.preroll_ms as usize * self.cfg.sample_rate as usize) / 1000;
            self.preroll.extend(chunk.iter().copied());
            while self.preroll.len() > max {
                self.preroll.pop_front();
            }
        }
        actions
    }

    /// Cierra el turno en curso, si lo hay (p. ej. al parar la captura).
    pub fn flush(&mut self) -> Option<GateAction> {
        if self.speaking {
            self.speaking = false;
            self.silence_ms = 0.0;
            self.turn_ms = 0.0;
            Some(GateAction::Commit)
        } else {
            None
        }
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
    fn commits(a: &[GateAction]) -> usize {
        a.iter().filter(|x| **x == GateAction::Commit).count()
    }

    #[test]
    fn silence_sends_nothing() {
        let mut g = TurnGate::new(TurnConfig::default());
        for _ in 0..20 {
            assert!(g.push(&silence(100)).is_empty());
        }
    }

    #[test]
    fn voice_then_silence_commits_once() {
        let mut g = TurnGate::new(TurnConfig::default());
        let mut all = Vec::new();
        for _ in 0..10 {
            all.extend(g.push(&voice(100)));
        }
        for _ in 0..10 {
            all.extend(g.push(&silence(100)));
        }
        assert_eq!(commits(&all), 1);
        assert!(!g.is_speaking());
        assert!(matches!(all.last(), Some(GateAction::Commit)) || commits(&all) == 1);
    }

    #[test]
    fn preroll_is_prepended() {
        let mut g = TurnGate::new(TurnConfig::default());
        g.push(&silence(500));
        let a = g.push(&voice(100));
        match &a[0] {
            GateAction::Append(s) => assert_eq!(s.len(), SR * 300 / 1000 + SR * 100 / 1000),
            _ => panic!("se esperaba Append"),
        }
    }

    #[test]
    fn short_pause_does_not_split_turn() {
        let mut g = TurnGate::new(TurnConfig::default());
        let mut all = Vec::new();
        all.extend(g.push(&voice(500)));
        all.extend(g.push(&silence(300)));
        all.extend(g.push(&voice(500)));
        assert_eq!(commits(&all), 0);
        assert!(g.is_speaking());
    }

    #[test]
    fn long_turn_is_force_committed() {
        let cfg = TurnConfig {
            max_turn_ms: 1000,
            ..Default::default()
        };
        let mut g = TurnGate::new(cfg);
        let mut all = Vec::new();
        for _ in 0..25 {
            all.extend(g.push(&voice(100)));
        }
        assert_eq!(commits(&all), 2);
    }

    #[test]
    fn flush_commits_open_turn() {
        let mut g = TurnGate::new(TurnConfig::default());
        assert_eq!(g.flush(), None);
        g.push(&voice(100));
        assert_eq!(g.flush(), Some(GateAction::Commit));
    }
}
