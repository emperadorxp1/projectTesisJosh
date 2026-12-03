//! Motor del teleprompter (modos manual y temporizado). Lógica pura: el instante actual se pasa
//! en cada llamada, así que se prueba con un reloj simulado.
//!
//! La posición es un índice de palabra global (con fracción). En modo temporizado se calcula
//! desde un ancla: `posición = palabra_ancla + (ahora − instante_ancla) × ppm / 60 000`. No se
//! suman incrementos de temporizador, así que no hay deriva (SPEC §5.5). Cada cambio (pausa,
//! velocidad, salto) fija la posición actual como nueva ancla.

use std::time::{Duration, Instant};

use crate::domain::script::{Script, words};
pub use crate::domain::teleprompter::{
    DEFAULT_WPM, MAX_WPM, MIN_WPM, TeleprompterAction, TeleprompterMode, TeleprompterState,
};

#[derive(Debug, Clone, Copy)]
enum Run {
    Stopped,
    Playing { since: Instant },
}

pub struct Teleprompter {
    script_id: String,
    revision: i64,
    /// Palabra global en la que empieza cada sección.
    section_starts: Vec<usize>,
    total: usize,
    target_ms: Option<u64>,
    mode: TeleprompterMode,
    wpm: u32,
    /// Posición en el ancla (palabra global con fracción).
    anchor: f64,
    run: Run,
    elapsed_before: Duration,
    /// Confianza de la última hipótesis de voz.
    confidence: Option<f32>,
}

impl Teleprompter {
    pub fn new(script: &Script) -> Self {
        let mut section_starts = Vec::with_capacity(script.sections.len());
        let mut total = 0;
        for s in &script.sections {
            section_starts.push(total);
            total += words(&s.content).len();
        }
        Self {
            script_id: script.id.clone(),
            revision: script.revision,
            section_starts,
            total,
            target_ms: script.target_minutes.map(|m| (m * 60_000.0) as u64),
            mode: TeleprompterMode::Manual,
            wpm: DEFAULT_WPM,
            anchor: 0.0,
            run: Run::Stopped,
            elapsed_before: Duration::ZERO,
            confidence: None,
        }
    }

    pub fn script_id(&self) -> &str {
        &self.script_id
    }

    pub fn revision(&self) -> i64 {
        self.revision
    }

    fn max_pos(&self) -> f64 {
        self.total.saturating_sub(1) as f64
    }

    /// Posición actual, sin deriva: se deriva del ancla y del tiempo transcurrido.
    pub fn position(&self, now: Instant) -> f64 {
        match (self.run, self.mode) {
            (Run::Playing { since }, TeleprompterMode::Timed) => {
                let ms = now.saturating_duration_since(since).as_secs_f64() * 1000.0;
                (self.anchor + ms * self.wpm as f64 / 60_000.0).min(self.max_pos())
            }
            _ => self.anchor,
        }
    }

    fn elapsed(&self, now: Instant) -> Duration {
        match self.run {
            Run::Playing { since } => self.elapsed_before + now.saturating_duration_since(since),
            Run::Stopped => self.elapsed_before,
        }
    }

    pub fn is_playing(&self) -> bool {
        matches!(self.run, Run::Playing { .. })
    }

    /// Fija la posición y el tiempo actuales como nueva ancla.
    fn rebase(&mut self, now: Instant) {
        self.anchor = self.position(now);
        if let Run::Playing { since } = self.run {
            self.elapsed_before += now.saturating_duration_since(since);
            self.run = Run::Playing { since: now };
        }
    }

    fn set_anchor(&mut self, pos: f64, now: Instant) {
        self.rebase(now);
        self.anchor = pos.clamp(0.0, self.max_pos());
    }

    fn section_of(&self, pos: usize) -> usize {
        match self.section_starts.binary_search(&pos) {
            Ok(mut i) => {
                // Secciones vacías comparten inicio: la última con ese inicio es la que tiene texto.
                while i + 1 < self.section_starts.len() && self.section_starts[i + 1] == pos {
                    i += 1;
                }
                i
            }
            Err(i) => i.saturating_sub(1),
        }
    }

    /// Palabra global de una sección y un índice dentro de ella.
    pub fn global(&self, section: usize, word: usize) -> Option<usize> {
        let start = *self.section_starts.get(section)?;
        let end = self
            .section_starts
            .get(section + 1)
            .copied()
            .unwrap_or(self.total);
        Some((start + word).min(end.saturating_sub(1).max(start)))
    }

    /// Restaura una posición guardada (solo si es de la misma revisión).
    pub fn restore(&mut self, revision: i64, position: f64) {
        if revision == self.revision && position.is_finite() {
            self.anchor = position.clamp(0.0, self.max_pos());
        }
    }

    pub fn apply(&mut self, action: &TeleprompterAction, now: Instant) {
        match action {
            TeleprompterAction::Start | TeleprompterAction::Resume => self.play(now),
            TeleprompterAction::Pause => self.pause(now),
            TeleprompterAction::Toggle => {
                if self.is_playing() {
                    self.pause(now)
                } else {
                    self.play(now)
                }
            }
            TeleprompterAction::Restart => {
                self.anchor = 0.0;
                self.elapsed_before = Duration::ZERO;
                self.run = Run::Stopped;
            }
            TeleprompterAction::NextSection => {
                let cur = self.section_of(self.position(now) as usize);
                let next = (cur + 1..self.section_starts.len())
                    .find(|&i| self.section_starts[i] < self.total);
                if let Some(i) = next {
                    let p = self.section_starts[i] as f64;
                    self.set_anchor(p, now);
                }
            }
            TeleprompterAction::PrevSection => {
                let pos = self.position(now) as usize;
                let cur = self.section_of(pos);
                // Como en un reproductor: si ya se leyó parte de la sección, vuelve a su inicio.
                let target = if pos > self.section_starts[cur] || cur == 0 {
                    cur
                } else {
                    self.section_of(self.section_starts[cur].saturating_sub(1))
                };
                let p = self.section_starts.get(target).copied().unwrap_or(0) as f64;
                self.set_anchor(p, now);
            }
            TeleprompterAction::Step { delta } => {
                let p = self.position(now).floor() + *delta as f64;
                self.set_anchor(p, now);
            }
            TeleprompterAction::Seek { section, word } => {
                if let Some(g) = self.global(*section, *word) {
                    self.set_anchor(g as f64, now);
                }
            }
            TeleprompterAction::SetMode { mode } => {
                self.rebase(now);
                self.mode = *mode;
            }
            TeleprompterAction::SetWpm { wpm } => {
                self.rebase(now);
                self.wpm = (*wpm).clamp(MIN_WPM, MAX_WPM);
            }
            // La resincronización la gestiona el seguidor de voz; el cursor no cambia aquí.
            TeleprompterAction::Resync => {}
        }
        // Al llegar al final en modo temporizado, se detiene solo.
        if self.mode == TeleprompterMode::Timed
            && self.is_playing()
            && self.position(now) >= self.max_pos()
        {
            self.pause(now);
        }
    }

    fn play(&mut self, now: Instant) {
        if !self.is_playing() && self.total > 0 {
            if self.mode == TeleprompterMode::Timed && self.anchor >= self.max_pos() {
                self.anchor = 0.0; // empezar de nuevo si estaba al final
            }
            self.run = Run::Playing { since: now };
        }
    }

    fn pause(&mut self, now: Instant) {
        self.rebase(now);
        self.run = Run::Stopped;
    }

    /// Comprueba el final en modo temporizado (llamar periódicamente).
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.mode == TeleprompterMode::Timed
            && self.is_playing()
            && self.position(now) >= self.max_pos()
        {
            self.pause(now);
            return true;
        }
        false
    }

    pub fn state(&self, now: Instant) -> TeleprompterState {
        let position = self.position(now);
        let g = position as usize;
        let section = self.section_of(g);
        let remaining_words = (self.total as f64 - position).max(0.0);
        TeleprompterState {
            script_id: self.script_id.clone(),
            revision: self.revision,
            mode: self.mode,
            wpm: self.wpm,
            playing: self.is_playing(),
            section,
            word: g.saturating_sub(self.section_starts.get(section).copied().unwrap_or(0)),
            position,
            total_words: self.total,
            elapsed_ms: self.elapsed(now).as_millis() as u64,
            remaining_ms: (remaining_words * 60_000.0 / self.wpm as f64) as u64,
            target_ms: self.target_ms,
            confidence: if self.mode == TeleprompterMode::Voice {
                self.confidence
            } else {
                None
            },
            // Los rellena el servicio, que conoce la captura y el seguidor de voz.
            listening: false,
            searching: false,
        }
    }

    pub fn mode(&self) -> TeleprompterMode {
        self.mode
    }

    /// Modo voz: el seguidor fija la palabra siguiente por leer.
    pub fn set_voice_position(&mut self, word: Option<usize>, confidence: f32, now: Instant) {
        if let Some(word) = word {
            self.set_anchor(word as f64, now);
        }
        self.confidence = Some(confidence);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::script::Section;

    fn script(sections: &[&str]) -> Script {
        Script {
            id: "s1".into(),
            title: "T".into(),
            language: "es".into(),
            target_minutes: Some(2.0),
            revision: 3,
            sections: sections
                .iter()
                .enumerate()
                .map(|(i, c)| Section {
                    id: format!("sec{i}"),
                    title: format!("S{i}"),
                    content: (*c).into(),
                })
                .collect(),
        }
    }
    fn n_words(n: usize) -> String {
        (0..n)
            .map(|i| format!("w{i}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
    fn ms(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    #[test]
    fn timed_mode_has_no_drift() {
        let text = n_words(1_000);
        let mut t = Teleprompter::new(&script(&[&text]));
        let t0 = Instant::now();
        t.apply(
            &TeleprompterAction::SetMode {
                mode: TeleprompterMode::Timed,
            },
            t0,
        );
        t.apply(&TeleprompterAction::SetWpm { wpm: 120 }, t0);
        t.apply(&TeleprompterAction::Start, t0);
        // Muchas consultas intermedias no acumulan error: solo cuenta el tiempo total.
        for i in 0..10_000 {
            t.tick(ms(t0, i * 17));
        }
        let pos = t.position(ms(t0, 5 * 60_000 / 10)); // 30 s a 120 ppm = 60 palabras
        assert!((pos - 60.0).abs() < 1e-9, "{pos}");
    }

    #[test]
    fn pause_keeps_cursor_and_resume_continues() {
        let text = n_words(500);
        let mut t = Teleprompter::new(&script(&[&text]));
        let t0 = Instant::now();
        t.apply(
            &TeleprompterAction::SetMode {
                mode: TeleprompterMode::Timed,
            },
            t0,
        );
        t.apply(&TeleprompterAction::SetWpm { wpm: 120 }, t0);
        t.apply(&TeleprompterAction::Start, t0);
        t.apply(&TeleprompterAction::Pause, ms(t0, 10_000)); // 20 palabras
        assert_eq!(t.position(ms(t0, 60_000)), 20.0, "en pausa no avanza");
        assert_eq!(t.state(ms(t0, 60_000)).elapsed_ms, 10_000);
        t.apply(&TeleprompterAction::Resume, ms(t0, 60_000));
        assert_eq!(t.position(ms(t0, 65_000)), 30.0);
        assert_eq!(t.state(ms(t0, 65_000)).elapsed_ms, 15_000);
    }

    #[test]
    fn changing_speed_or_mode_keeps_position() {
        let text = n_words(500);
        let mut t = Teleprompter::new(&script(&[&text]));
        let t0 = Instant::now();
        t.apply(
            &TeleprompterAction::SetMode {
                mode: TeleprompterMode::Timed,
            },
            t0,
        );
        t.apply(&TeleprompterAction::SetWpm { wpm: 120 }, t0);
        t.apply(&TeleprompterAction::Start, t0);
        t.apply(&TeleprompterAction::SetWpm { wpm: 180 }, ms(t0, 10_000)); // en 20
        assert_eq!(t.position(ms(t0, 20_000)), 50.0); // +30 a 180 ppm
        t.apply(
            &TeleprompterAction::SetMode {
                mode: TeleprompterMode::Manual,
            },
            ms(t0, 20_000),
        );
        assert_eq!(t.position(ms(t0, 90_000)), 50.0, "en manual no avanza solo");
        t.apply(&TeleprompterAction::SetWpm { wpm: 1_000 }, ms(t0, 90_000));
        assert_eq!(t.state(ms(t0, 90_000)).wpm, MAX_WPM);
    }

    #[test]
    fn sections_navigation_and_seek() {
        let mut t = Teleprompter::new(&script(&["a b c", "", "d e", "f g h i"]));
        let t0 = Instant::now();
        let st = |t: &Teleprompter| {
            let s = t.state(t0);
            (s.section, s.word)
        };
        t.apply(&TeleprompterAction::NextSection, t0);
        assert_eq!(st(&t), (2, 0), "salta la sección vacía");
        t.apply(&TeleprompterAction::NextSection, t0);
        assert_eq!(st(&t), (3, 0));
        t.apply(&TeleprompterAction::NextSection, t0);
        assert_eq!(st(&t), (3, 0), "no hay más secciones");
        t.apply(&TeleprompterAction::Step { delta: 2 }, t0);
        assert_eq!(st(&t), (3, 2));
        t.apply(&TeleprompterAction::PrevSection, t0);
        assert_eq!(st(&t), (3, 0), "primero vuelve al inicio de la sección");
        t.apply(&TeleprompterAction::PrevSection, t0);
        assert_eq!(st(&t), (2, 0));
        t.apply(
            &TeleprompterAction::Seek {
                section: 0,
                word: 2,
            },
            t0,
        );
        assert_eq!(st(&t), (0, 2));
        t.apply(
            &TeleprompterAction::Seek {
                section: 0,
                word: 99,
            },
            t0,
        );
        assert_eq!(st(&t), (0, 2), "se limita a la sección");
        t.apply(&TeleprompterAction::Step { delta: -50 }, t0);
        assert_eq!(st(&t), (0, 0));
        t.apply(
            &TeleprompterAction::Seek {
                section: 9,
                word: 0,
            },
            t0,
        );
        assert_eq!(st(&t), (0, 0), "sección inexistente: sin cambios");
    }

    #[test]
    fn timed_stops_at_the_end_and_restart_resets() {
        let mut t = Teleprompter::new(&script(&["a b c d e"]));
        let t0 = Instant::now();
        t.apply(
            &TeleprompterAction::SetMode {
                mode: TeleprompterMode::Timed,
            },
            t0,
        );
        t.apply(&TeleprompterAction::SetWpm { wpm: 120 }, t0);
        t.apply(&TeleprompterAction::Start, t0);
        assert!(t.tick(ms(t0, 60_000)));
        let s = t.state(ms(t0, 60_000));
        assert!(!s.playing);
        assert_eq!(s.position, 4.0);
        t.apply(&TeleprompterAction::Restart, ms(t0, 61_000));
        let s = t.state(ms(t0, 61_000));
        assert_eq!((s.position, s.elapsed_ms, s.playing), (0.0, 0, false));
    }

    #[test]
    fn state_reports_progress_and_estimates() {
        let text = n_words(280);
        let mut t = Teleprompter::new(&script(&[&text]));
        let t0 = Instant::now();
        t.apply(
            &TeleprompterAction::Seek {
                section: 0,
                word: 140,
            },
            t0,
        );
        let s = t.state(t0);
        assert_eq!(s.total_words, 280);
        assert_eq!(s.remaining_ms, 60_000, "140 palabras a 140 ppm");
        assert_eq!(s.target_ms, Some(120_000));
        assert_eq!((s.script_id.as_str(), s.revision), ("s1", 3));
    }

    #[test]
    fn restore_only_for_the_same_revision() {
        let text = n_words(100);
        let mut t = Teleprompter::new(&script(&[&text]));
        t.restore(2, 50.0);
        assert_eq!(t.position(Instant::now()), 0.0);
        t.restore(3, 50.0);
        assert_eq!(t.position(Instant::now()), 50.0);
        t.restore(3, 1e9);
        assert_eq!(t.position(Instant::now()), 99.0);
    }

    #[test]
    fn voice_mode_moves_only_by_voice() {
        let text = n_words(100);
        let mut t = Teleprompter::new(&script(&[&text]));
        let t0 = Instant::now();
        t.apply(
            &TeleprompterAction::SetMode {
                mode: TeleprompterMode::Voice,
            },
            t0,
        );
        t.apply(&TeleprompterAction::Start, t0);
        assert_eq!(
            t.position(ms(t0, 60_000)),
            0.0,
            "el tiempo no mueve el cursor"
        );
        t.set_voice_position(Some(40), 0.8, ms(t0, 1_000));
        let s = t.state(ms(t0, 2_000));
        assert_eq!(
            (s.position, s.confidence, s.playing),
            (40.0, Some(0.8), true)
        );
        assert_eq!(s.elapsed_ms, 2_000, "el cronómetro sigue");
        t.set_voice_position(None, 0.2, ms(t0, 3_000));
        assert_eq!(t.state(ms(t0, 3_000)).position, 40.0);
        t.apply(
            &TeleprompterAction::SetMode {
                mode: TeleprompterMode::Manual,
            },
            ms(t0, 3_000),
        );
        assert_eq!(t.state(ms(t0, 3_000)).confidence, None);
    }

    #[test]
    fn empty_script_is_safe() {
        let mut t = Teleprompter::new(&script(&[""]));
        let t0 = Instant::now();
        for a in [
            TeleprompterAction::Start,
            TeleprompterAction::NextSection,
            TeleprompterAction::PrevSection,
            TeleprompterAction::Step { delta: 3 },
        ] {
            t.apply(&a, t0);
        }
        let s = t.state(t0);
        assert_eq!((s.total_words, s.position, s.playing), (0, 0.0, false));
    }
}
