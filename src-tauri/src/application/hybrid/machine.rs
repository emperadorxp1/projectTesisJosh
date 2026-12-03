//! Máquina de estados del modo híbrido (SPEC §5.6). Lógica pura: recibe entradas y devuelve los
//! efectos que el servicio ejecuta (pausar/reanudar el teleprompter, pedir o cancelar respuestas).
//!
//! Separa los tres estados: la captura nunca se toca aquí, el teleprompter solo se pausa o reanuda
//! mediante efectos y la respuesta la genera el asistente.

use std::collections::VecDeque;

use crate::domain::assistant::AnswerStatus;
use crate::domain::hybrid::{HybridPhase, HybridQuestion, HybridQuestionStatus, HybridState};

/// Máximo de preguntas en cola; al llenarse se descarta la más antigua.
pub const MAX_QUEUE: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Start,
    /// El teleprompter quedó en marcha o parado por una acción del usuario.
    TeleprompterPlaying(bool),
    /// Retomar el guion (botón o Ctrl+Shift+R).
    Resume,
    /// Pregunta remota detectada.
    Question {
        id: u64,
        text: String,
    },
    /// Primer texto de la respuesta.
    AnswerStarted(u64),
    AnswerFinished {
        id: u64,
        status: AnswerStatus,
        message: Option<String>,
    },
    Dismiss(u64),
    AnswerNext,
    Retry,
    SetAutoPause(bool),
    Finish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    PauseTeleprompter,
    ResumeTeleprompter,
    Answer(u64),
    Cancel(u64),
}

#[derive(Debug, Clone)]
pub struct HybridMachine {
    phase: HybridPhase,
    current: Option<HybridQuestion>,
    queue: VecDeque<HybridQuestion>,
    dropped: u32,
    auto_pause: bool,
    paused_by_question: bool,
    /// Último estado conocido del teleprompter.
    playing: bool,
}

impl Default for HybridMachine {
    fn default() -> Self {
        Self::new(false)
    }
}

fn pending(id: u64, text: String) -> HybridQuestion {
    HybridQuestion {
        question_id: id,
        text,
        status: HybridQuestionStatus::Pending,
        message: None,
    }
}

impl HybridMachine {
    pub fn new(auto_pause: bool) -> Self {
        Self {
            phase: HybridPhase::Idle,
            current: None,
            queue: VecDeque::new(),
            dropped: 0,
            auto_pause,
            paused_by_question: false,
            playing: false,
        }
    }

    pub fn phase(&self) -> HybridPhase {
        self.phase
    }

    pub fn is_active(&self) -> bool {
        self.phase.is_active()
    }

    pub fn state(&self) -> HybridState {
        HybridState {
            phase: self.phase,
            current: self.current.clone(),
            queue: self.queue.iter().cloned().collect(),
            dropped: self.dropped,
            auto_pause: self.auto_pause,
            paused_by_question: self.paused_by_question,
        }
    }

    pub fn apply(&mut self, input: Input) -> Vec<Effect> {
        let mut fx = Vec::new();
        if let Input::SetAutoPause(on) = input {
            self.auto_pause = on;
            return fx;
        }
        if let Input::Start = input {
            *self = Self {
                phase: HybridPhase::Presenting,
                playing: true,
                ..Self::new(self.auto_pause)
            };
            return fx;
        }
        if !self.is_active() {
            return fx;
        }
        match input {
            Input::Start | Input::SetAutoPause(_) => {}
            Input::Finish => {
                self.close_current(&mut fx);
                self.queue.clear();
                self.paused_by_question = false;
                self.phase = HybridPhase::Completed;
            }
            Input::TeleprompterPlaying(playing) => {
                self.playing = playing;
                if playing {
                    self.paused_by_question = false;
                }
                self.phase = match (self.phase, playing) {
                    (HybridPhase::Presenting, false) => HybridPhase::Paused,
                    (HybridPhase::Paused, true) => HybridPhase::Presenting,
                    (p, _) => p,
                };
            }
            Input::Resume => {
                self.close_current(&mut fx);
                self.resume(&mut fx);
            }
            Input::Question { id, text } => {
                if self.current.is_some() {
                    if self.queue.len() >= MAX_QUEUE {
                        self.queue.pop_front();
                        self.dropped += 1;
                    }
                    self.queue.push_back(pending(id, text));
                } else {
                    self.take(pending(id, text), &mut fx);
                }
            }
            Input::AnswerStarted(id) => {
                if let Some(q) = self.current.as_mut().filter(|q| q.question_id == id)
                    && q.status == HybridQuestionStatus::Pending
                {
                    q.status = HybridQuestionStatus::Answering;
                    self.phase = HybridPhase::Answering;
                }
            }
            Input::AnswerFinished {
                id,
                status,
                message,
            } => {
                let Some(q) = self.current.as_mut().filter(|q| q.question_id == id) else {
                    return fx;
                };
                match status {
                    AnswerStatus::Completed => {
                        q.status = HybridQuestionStatus::Answered;
                        self.phase = HybridPhase::Answering;
                    }
                    AnswerStatus::Failed | AnswerStatus::Cancelled => {
                        q.status = HybridQuestionStatus::Failed;
                        q.message = message.or_else(|| {
                            (status == AnswerStatus::Cancelled)
                                .then(|| "respuesta cancelada".to_string())
                        });
                        // Diagrama: QuestionPending → Paused al cancelar o fallar. Se espera a
                        // que la persona reintente, descarte o retome.
                        if self.phase == HybridPhase::QuestionPending {
                            self.phase = HybridPhase::Paused;
                        }
                    }
                }
            }
            Input::Dismiss(id) => {
                if self.current.as_ref().is_some_and(|q| q.question_id == id) {
                    let we_paused = self.paused_by_question;
                    self.close_current(&mut fx);
                    if we_paused {
                        self.resume(&mut fx);
                    } else {
                        self.phase = if self.playing {
                            HybridPhase::Presenting
                        } else {
                            HybridPhase::Paused
                        };
                    }
                } else {
                    self.queue.retain(|q| q.question_id != id);
                }
            }
            Input::AnswerNext => {
                if let Some(next) = self.queue.pop_front() {
                    self.close_current(&mut fx);
                    self.take(next, &mut fx);
                }
            }
            Input::Retry => {
                if let Some(q) = self
                    .current
                    .as_mut()
                    .filter(|q| q.status == HybridQuestionStatus::Failed)
                {
                    q.status = HybridQuestionStatus::Pending;
                    q.message = None;
                    fx.push(Effect::Answer(q.question_id));
                    self.phase = HybridPhase::QuestionPending;
                }
            }
        }
        fx
    }

    /// Muestra una pregunta y pide su respuesta; con pausa automática, congela el guion.
    fn take(&mut self, q: HybridQuestion, fx: &mut Vec<Effect>) {
        fx.push(Effect::Answer(q.question_id));
        self.current = Some(q);
        self.phase = HybridPhase::QuestionPending;
        if self.auto_pause && self.playing {
            fx.push(Effect::PauseTeleprompter);
            self.playing = false;
            self.paused_by_question = true;
        }
    }

    /// Quita la pregunta actual y cancela su respuesta si sigue generándose.
    fn close_current(&mut self, fx: &mut Vec<Effect>) {
        if let Some(q) = self.current.take()
            && matches!(
                q.status,
                HybridQuestionStatus::Pending | HybridQuestionStatus::Answering
            )
        {
            fx.push(Effect::Cancel(q.question_id));
        }
    }

    /// Vuelve a presentar desde el cursor guardado (nunca se llama sola al acabar la respuesta).
    fn resume(&mut self, fx: &mut Vec<Effect>) {
        if !self.playing {
            fx.push(Effect::ResumeTeleprompter);
            self.playing = true;
        }
        self.paused_by_question = false;
        self.phase = HybridPhase::Presenting;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use HybridPhase::*;

    fn q(id: u64) -> Input {
        Input::Question {
            id,
            text: format!("¿pregunta {id}?"),
        }
    }

    fn done(id: u64, status: AnswerStatus) -> Input {
        Input::AnswerFinished {
            id,
            status,
            message: None,
        }
    }

    fn started(auto_pause: bool) -> HybridMachine {
        let mut m = HybridMachine::new(auto_pause);
        assert!(m.apply(Input::Start).is_empty());
        assert_eq!(m.phase(), Presenting);
        m
    }

    #[test]
    fn ignores_everything_until_started() {
        let mut m = HybridMachine::default();
        assert!(m.apply(q(1)).is_empty());
        assert!(m.apply(Input::Resume).is_empty());
        assert_eq!(m.phase(), Idle);
        assert!(m.state().current.is_none());
    }

    #[test]
    fn question_without_auto_pause_keeps_the_script_running() {
        let mut m = started(false);
        assert_eq!(m.apply(q(1)), vec![Effect::Answer(1)]);
        assert_eq!(m.phase(), QuestionPending);
        assert!(!m.state().paused_by_question);
        m.apply(Input::AnswerStarted(1));
        assert_eq!(m.phase(), Answering);
        m.apply(done(1, AnswerStatus::Completed));
        assert_eq!(m.phase(), Answering, "no se retoma solo al terminar");
        assert_eq!(
            m.state().current.unwrap().status,
            HybridQuestionStatus::Answered
        );
        // Retomar con el guion en marcha no lo vuelve a reanudar.
        assert!(m.apply(Input::Resume).is_empty());
        assert_eq!(m.phase(), Presenting);
        assert!(m.state().current.is_none());
    }

    #[test]
    fn auto_pause_freezes_and_resume_continues() {
        let mut m = started(true);
        assert_eq!(
            m.apply(q(1)),
            vec![Effect::Answer(1), Effect::PauseTeleprompter]
        );
        assert!(m.state().paused_by_question);
        m.apply(Input::AnswerStarted(1));
        m.apply(done(1, AnswerStatus::Completed));
        assert_eq!(m.apply(Input::Resume), vec![Effect::ResumeTeleprompter]);
        assert_eq!(m.phase(), Presenting);
        assert!(!m.state().paused_by_question);
    }

    #[test]
    fn resume_before_the_answer_ends_cancels_it() {
        let mut m = started(true);
        m.apply(q(1));
        m.apply(Input::AnswerStarted(1));
        assert_eq!(
            m.apply(Input::Resume),
            vec![Effect::Cancel(1), Effect::ResumeTeleprompter]
        );
    }

    #[test]
    fn manual_pause_and_continue() {
        let mut m = started(false);
        m.apply(Input::TeleprompterPlaying(false));
        assert_eq!(m.phase(), Paused);
        m.apply(Input::TeleprompterPlaying(true));
        assert_eq!(m.phase(), Presenting);
        // Retomar desde la pausa manual reanuda el guion.
        m.apply(Input::TeleprompterPlaying(false));
        assert_eq!(m.apply(Input::Resume), vec![Effect::ResumeTeleprompter]);
        assert_eq!(m.phase(), Presenting);
    }

    #[test]
    fn error_while_pending_goes_to_paused_and_can_retry() {
        let mut m = started(false);
        m.apply(q(1));
        m.apply(Input::AnswerFinished {
            id: 1,
            status: AnswerStatus::Failed,
            message: Some("sin red".into()),
        });
        assert_eq!(m.phase(), Paused);
        let cur = m.state().current.unwrap();
        assert_eq!(cur.status, HybridQuestionStatus::Failed);
        assert_eq!(cur.message.as_deref(), Some("sin red"));
        assert_eq!(m.apply(Input::Retry), vec![Effect::Answer(1)]);
        assert_eq!(m.phase(), QuestionPending);
        // Cancelar también lleva a Paused.
        m.apply(done(1, AnswerStatus::Cancelled));
        assert_eq!(m.phase(), Paused);
        // Retry solo vale para preguntas fallidas.
        m.apply(Input::Retry);
        m.apply(Input::AnswerStarted(1));
        m.apply(done(1, AnswerStatus::Completed));
        assert!(m.apply(Input::Retry).is_empty());
    }

    #[test]
    fn later_questions_queue_and_stale_ids_are_ignored() {
        let mut m = started(false);
        m.apply(q(1));
        assert!(
            m.apply(q(2)).is_empty(),
            "no interrumpe la respuesta actual"
        );
        assert_eq!(m.state().queue.len(), 1);
        // Eventos de otra pregunta no cambian la actual.
        m.apply(Input::AnswerStarted(2));
        m.apply(done(2, AnswerStatus::Completed));
        assert_eq!(m.phase(), QuestionPending);
        m.apply(Input::AnswerStarted(1));
        m.apply(done(1, AnswerStatus::Completed));
        // Retomar no responde la siguiente: queda en cola.
        assert!(m.apply(Input::Resume).is_empty());
        assert_eq!(m.state().queue.len(), 1);
        assert_eq!(m.apply(Input::AnswerNext), vec![Effect::Answer(2)]);
        assert_eq!(m.state().current.unwrap().question_id, 2);
        assert!(m.state().queue.is_empty());
    }

    #[test]
    fn queue_is_bounded() {
        let mut m = started(false);
        m.apply(q(1));
        for id in 2..=(2 + MAX_QUEUE as u64) {
            m.apply(q(id));
        }
        let s = m.state();
        assert_eq!(s.queue.len(), MAX_QUEUE);
        assert_eq!(s.dropped, 1);
        assert_eq!(s.queue[0].question_id, 3, "se descarta la más antigua");
    }

    #[test]
    fn dismiss_current_or_queued() {
        let mut m = started(true);
        m.apply(q(1));
        m.apply(q(2));
        m.apply(Input::Dismiss(2));
        assert!(m.state().queue.is_empty());
        // Descartar la actual cancela su respuesta y reanuda si la pausó la pregunta.
        assert_eq!(
            m.apply(Input::Dismiss(1)),
            vec![Effect::Cancel(1), Effect::ResumeTeleprompter]
        );
        assert_eq!(m.phase(), Presenting);

        // Si el guion estaba pausado a mano, descartar no lo reanuda.
        let mut m = started(false);
        m.apply(Input::TeleprompterPlaying(false));
        m.apply(q(3));
        assert_eq!(m.phase(), QuestionPending);
        assert_eq!(m.apply(Input::Dismiss(3)), vec![Effect::Cancel(3)]);
        assert_eq!(m.phase(), Paused);
    }

    #[test]
    fn manual_resume_of_the_script_keeps_the_question_visible() {
        let mut m = started(true);
        m.apply(q(1));
        m.apply(Input::TeleprompterPlaying(true));
        assert_eq!(m.phase(), QuestionPending);
        assert!(!m.state().paused_by_question);
        assert!(m.state().current.is_some());
    }

    #[test]
    fn finish_from_any_active_state() {
        for setup in [
            vec![],
            vec![Input::TeleprompterPlaying(false)],
            vec![q(1), Input::AnswerStarted(1)],
        ] {
            let mut m = started(false);
            for i in setup {
                m.apply(i);
            }
            let answering = m.phase() == Answering;
            let fx = m.apply(Input::Finish);
            assert_eq!(m.phase(), Completed);
            assert_eq!(
                fx,
                if answering {
                    vec![Effect::Cancel(1)]
                } else {
                    vec![]
                }
            );
            assert!(m.apply(q(9)).is_empty(), "completada ignora preguntas");
        }
        // Nueva sesión.
        let mut m = started(false);
        m.apply(Input::Finish);
        m.apply(Input::Start);
        assert_eq!(m.phase(), Presenting);
    }

    #[test]
    fn auto_pause_setting_applies_to_next_question() {
        let mut m = started(false);
        m.apply(Input::SetAutoPause(true));
        assert!(m.apply(q(1)).contains(&Effect::PauseTeleprompter));
        assert!(m.state().auto_pause);
    }
}
