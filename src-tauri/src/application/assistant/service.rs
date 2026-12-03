//! Caso de uso del asistente de preguntas (SPEC §5.3, §5.4).
//!
//! - Hilo clasificador: une fragmentos en intervenciones, aplica las reglas de candidatura,
//!   clasifica con IA (JSON estricto), deduplica y mantiene el resumen del contexto.
//! - Hilo de respuestas: una respuesta a la vez, en streaming. Cada intento tiene un token; solo
//!   el intento activo publica texto, así una respuesta antigua nunca sustituye a la actual.
//!
//! Sin IA disponible (modo demo o sin clave) solo se guarda el contexto en memoria.

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::candidates::candidate;
use super::context::{Context, ContextLimits, Segmenter, Utterance, question_similarity};
use super::prompts::{
    BasisParser, CLASSIFY_INSTRUCTIONS, SUMMARY_INSTRUCTIONS, answer_input, answer_instructions,
    classify_input, classify_schema, parse_classification, summary_input,
};
use crate::application::publisher::Publisher;
use crate::domain::assistant::{
    AnswerBasis, AnswerCompleted, AnswerDelta, AnswerStatus, AssistantPrefs, DetectedQuestion,
    QuestionOrigin,
};
use crate::domain::events::{AppEvent, AudioSourceKind};
use crate::domain::ports::{EventSink, LanguageModel, LlmErrorKind, LlmRequest};
use crate::error::{AppError, AppResult};

const QUEUE: usize = 64;
const MAX_MANUAL_CHARS: usize = 1_000;
const DEDUP_WINDOW: Duration = Duration::from_secs(180);
const DEDUP_SIMILARITY: f32 = 0.7;
const RECENT_QUESTIONS: usize = 20;
const CLASSIFY_CONTEXT: usize = 4;
/// Una respuesta pedida en este margen tras detectar la pregunta cuenta como inmediata.
const IMMEDIATE: Duration = Duration::from_secs(2);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

enum Job {
    Final {
        utterance: Utterance,
        received: Instant,
    },
}

struct AnswerJob {
    question_id: u64,
    token: u64,
    question: String,
    /// Desde cuándo se mide la latencia hasta el primer texto.
    since: Instant,
}

#[derive(Clone)]
struct QuestionRecord {
    id: u64,
    text: String,
    source: Option<AudioSourceKind>,
    at: Instant,
    /// Cuándo llegó el final de la intervención (inicio de la latencia de punta a punta).
    heard: Instant,
}

struct Shared {
    publisher: Publisher,
    llm: Mutex<Option<Arc<dyn LanguageModel>>>,
    prefs: Mutex<AssistantPrefs>,
    context: Mutex<Context>,
    questions: Mutex<VecDeque<QuestionRecord>>,
    next_question: AtomicU64,
    next_token: AtomicU64,
    /// Token del intento de respuesta que puede publicar texto (0 = ninguno).
    active_token: AtomicU64,
    active_question: AtomicU64,
    slot: Mutex<Option<AnswerJob>>,
    wake: Condvar,
    closed: AtomicBool,
    /// Responder sola cada pregunta detectada. En el modo híbrido lo decide la sesión (cola).
    auto_answer: AtomicBool,
    first_token_ms: Mutex<Vec<u64>>,
}

pub struct AssistantService {
    shared: Arc<Shared>,
    jobs: SyncSender<Job>,
    dropped: AtomicU64,
}

impl AssistantService {
    pub fn new(sink: Arc<dyn EventSink>) -> Self {
        Self::with_limits(sink, ContextLimits::default())
    }

    pub fn with_limits(sink: Arc<dyn EventSink>, limits: ContextLimits) -> Self {
        let shared = Arc::new(Shared {
            publisher: Publisher::new(sink, "assistant"),
            llm: Mutex::new(None),
            prefs: Mutex::new(AssistantPrefs::default()),
            context: Mutex::new(Context::new(limits)),
            questions: Mutex::new(VecDeque::new()),
            next_question: AtomicU64::new(1),
            next_token: AtomicU64::new(1),
            active_token: AtomicU64::new(0),
            active_question: AtomicU64::new(0),
            slot: Mutex::new(None),
            wake: Condvar::new(),
            closed: AtomicBool::new(false),
            auto_answer: AtomicBool::new(true),
            first_token_ms: Mutex::new(Vec::new()),
        });
        let (tx, rx) = sync_channel(QUEUE);
        let s = shared.clone();
        let _ = std::thread::Builder::new()
            .name("assistant-classifier".into())
            .spawn(move || classifier_loop(s, rx));
        let s = shared.clone();
        let _ = std::thread::Builder::new()
            .name("assistant-answers".into())
            .spawn(move || answer_loop(s));
        Self {
            shared,
            jobs: tx,
            dropped: AtomicU64::new(0),
        }
    }

    /// Modelo de lenguaje disponible (o ninguno: modo demo o sin clave).
    pub fn set_llm(&self, llm: Option<Arc<dyn LanguageModel>>) {
        *lock(&self.shared.llm) = llm;
    }

    /// Con `false`, las preguntas detectadas se publican pero no se responden hasta que alguien
    /// llame a `retry` (modo híbrido). Las preguntas manuales se responden siempre.
    pub fn set_auto_answer(&self, on: bool) {
        self.shared.auto_answer.store(on, Ordering::SeqCst);
    }

    pub fn has_llm(&self) -> bool {
        lock(&self.shared.llm).is_some()
    }

    pub fn prefs(&self) -> AssistantPrefs {
        lock(&self.shared.prefs).clone()
    }

    pub fn set_prefs(&self, prefs: AssistantPrefs) {
        *lock(&self.shared.prefs) = prefs;
    }

    /// Fragmento final de la transcripción. No bloquea: si la cola está llena, se descarta.
    pub fn on_final(&self, source: AudioSourceKind, text: &str, start_ms: u64, end_ms: u64) {
        if text.trim().is_empty() {
            return;
        }
        let job = Job::Final {
            utterance: Utterance {
                source,
                text: text.trim().to_string(),
                start_ms,
                end_ms,
            },
            received: Instant::now(),
        };
        if let Err(TrySendError::Full(_)) = self.jobs.try_send(job) {
            let n = self.dropped.fetch_add(1, Ordering::Relaxed) + 1;
            tracing::warn!(descartados = n, "cola del asistente llena");
        }
    }

    /// Pregunta manual (escrita o seleccionada de la transcripción). Devuelve su id.
    pub fn ask(&self, text: &str) -> AppResult<u64> {
        let text = text.trim();
        if text.is_empty() {
            return Err(AppError::Validation("escribe una pregunta".into()));
        }
        if text.chars().count() > MAX_MANUAL_CHARS {
            return Err(AppError::Validation(
                "la pregunta es demasiado larga".into(),
            ));
        }
        if !self.has_llm() {
            return Err(AppError::Validation(
                "la IA no está disponible: desactiva el modo demo y guarda la clave de OpenAI"
                    .into(),
            ));
        }
        let id = self.shared.next_question.fetch_add(1, Ordering::SeqCst);
        self.shared.detected(
            QuestionRecord {
                id,
                text: text.to_string(),
                source: None,
                at: Instant::now(),
                heard: Instant::now(),
            },
            QuestionOrigin::Manual,
            None,
            None,
        );
        self.shared
            .start_answer(id, text.to_string(), Instant::now());
        Ok(id)
    }

    /// Responde una pregunta detectada cuyo turno decide otro (modo híbrido). Si se pide justo al
    /// detectarla, la latencia se mide desde el final de la intervención, como al responder solo;
    /// si esperó en cola, desde ahora.
    pub fn answer_detected(&self, question_id: u64) -> AppResult<()> {
        self.answer_recent(question_id, |q| {
            if q.at.elapsed() <= IMMEDIATE {
                q.heard
            } else {
                Instant::now()
            }
        })
    }

    /// Vuelve a generar la respuesta de una pregunta reciente.
    pub fn retry(&self, question_id: u64) -> AppResult<()> {
        self.answer_recent(question_id, |_| Instant::now())
    }

    fn answer_recent(
        &self,
        question_id: u64,
        since: impl Fn(&QuestionRecord) -> Instant,
    ) -> AppResult<()> {
        if !self.has_llm() {
            return Err(AppError::Validation("la IA no está disponible".into()));
        }
        let q = lock(&self.shared.questions)
            .iter()
            .find(|q| q.id == question_id)
            .cloned()
            .ok_or_else(|| AppError::Validation("la pregunta ya no está disponible".into()))?;
        let since = since(&q);
        self.shared.start_answer(q.id, q.text, since);
        Ok(())
    }

    /// Cancela la respuesta en curso si es de esa pregunta.
    pub fn cancel(&self, question_id: u64) {
        if self.shared.active_question.load(Ordering::SeqCst) == question_id {
            self.shared.active_token.store(0, Ordering::SeqCst);
        }
    }

    /// Olvida el contexto y las preguntas (historial temporal).
    pub fn clear(&self) {
        lock(&self.shared.context).clear();
        lock(&self.shared.questions).clear();
        self.shared.active_token.store(0, Ordering::SeqCst);
    }

    /// Latencias hasta el primer texto de cada respuesta (ms), para la QA.
    pub fn first_token_latencies(&self) -> Vec<u64> {
        lock(&self.shared.first_token_ms).clone()
    }
}

impl Drop for AssistantService {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
    }
}

impl Shared {
    fn detected(
        &self,
        record: QuestionRecord,
        origin: QuestionOrigin,
        confidence: Option<f32>,
        category: Option<String>,
    ) {
        let event = AppEvent::QuestionDetected(DetectedQuestion {
            question_id: record.id,
            text: record.text.clone(),
            source: record.source,
            origin,
            confidence,
            category,
        });
        // Se registra antes de publicar: quien reciba el evento puede pedir su respuesta.
        {
            let mut qs = lock(&self.questions);
            qs.push_back(record);
            while qs.len() > RECENT_QUESTIONS {
                qs.pop_front();
            }
        }
        self.publisher.publish(event);
    }

    /// La nueva respuesta pasa a ser la activa; la anterior deja de publicar.
    fn start_answer(&self, question_id: u64, question: String, since: Instant) {
        let token = self.next_token.fetch_add(1, Ordering::SeqCst);
        self.active_question.store(question_id, Ordering::SeqCst);
        self.active_token.store(token, Ordering::SeqCst);
        *lock(&self.slot) = Some(AnswerJob {
            question_id,
            token,
            question,
            since,
        });
        self.wake.notify_all();
    }

    fn is_duplicate(&self, text: &str) -> bool {
        let now = Instant::now();
        lock(&self.questions).iter().any(|q| {
            now.duration_since(q.at) <= DEDUP_WINDOW
                && question_similarity(&q.text, text) >= DEDUP_SIMILARITY
        })
    }

    fn completed(
        &self,
        question_id: u64,
        status: AnswerStatus,
        text: String,
        basis: AnswerBasis,
        message: Option<String>,
    ) {
        self.publisher
            .publish(AppEvent::AnswerCompleted(AnswerCompleted {
                question_id,
                status,
                text,
                basis,
                message,
            }));
    }
}

fn classifier_loop(shared: Arc<Shared>, rx: Receiver<Job>) {
    let mut segmenter = Segmenter::new(2_000);
    let mut answered: HashSet<u64> = HashSet::new();
    for job in rx {
        let Job::Final {
            utterance,
            received,
        } = job;
        let (intervention, text) = segmenter.push(&utterance);
        let context = {
            let mut ctx = lock(&shared.context);
            let before = ctx.last(CLASSIFY_CONTEXT);
            ctx.push(utterance.clone());
            before
        };
        classify(
            &shared,
            &utterance,
            intervention,
            &text,
            &context,
            received,
            &mut answered,
        );
        summarize_if_needed(&shared);
        if answered.len() > 1_000 {
            answered.clear();
        }
    }
}

fn classify(
    shared: &Shared,
    utterance: &Utterance,
    intervention: u64,
    text: &str,
    context: &[Utterance],
    received: Instant,
    answered: &mut HashSet<u64>,
) {
    let prefs = lock(&shared.prefs).clone();
    if !prefs.auto_detect || (utterance.source == AudioSourceKind::LocalMic && !prefs.include_mic) {
        return;
    }
    let Some(llm) = lock(&shared.llm).clone() else {
        return;
    };
    if candidate(text).is_none() {
        return;
    }
    // Una intervención ya respondida solo se vuelve a clasificar si el fragmento nuevo es candidato.
    if answered.contains(&intervention) && candidate(&utterance.text).is_none() {
        return;
    }
    let req = LlmRequest {
        model: prefs.classify_model.clone(),
        instructions: CLASSIFY_INSTRUCTIONS.into(),
        input: classify_input(context, text),
        max_output_tokens: 200,
        reasoning_effort: Some(prefs.reasoning_effort.clone()),
        json_schema: Some(("question_classification".into(), classify_schema())),
    };
    let started = Instant::now();
    let c = match llm.complete(&req).map(|raw| parse_classification(&raw)) {
        Ok(Some(c)) => c,
        Ok(None) => {
            tracing::warn!("clasificación con formato no válido");
            return;
        }
        Err(e) => {
            tracing::warn!(kind = ?e.kind, "clasificación fallida: {}", e.message);
            return;
        }
    };
    tracing::info!(ms = started.elapsed().as_millis() as u64, "clasificación");
    if !(c.is_question && c.requires_response && c.confidence >= prefs.min_confidence) {
        return;
    }
    let question = if c.question.trim().is_empty() {
        text.to_string()
    } else {
        c.question.trim().to_string()
    };
    if shared.is_duplicate(&question) {
        tracing::info!("pregunta duplicada: se ignora");
        return;
    }
    answered.insert(intervention);
    let id = shared.next_question.fetch_add(1, Ordering::SeqCst);
    shared.detected(
        QuestionRecord {
            id,
            text: question.clone(),
            source: Some(utterance.source),
            at: Instant::now(),
            heard: received,
        },
        QuestionOrigin::Auto,
        Some(c.confidence),
        Some(c.category),
    );
    if shared.auto_answer.load(Ordering::SeqCst) {
        shared.start_answer(id, question, received);
    }
}

fn summarize_if_needed(shared: &Shared) {
    let (prev, new_text) = {
        let ctx = lock(&shared.context);
        if !ctx.needs_summary() {
            return;
        }
        ctx.summary_input()
    };
    let llm = lock(&shared.llm).clone();
    let prefs = lock(&shared.prefs).clone();
    let result = llm.map(|llm| {
        llm.complete(&LlmRequest {
            model: prefs.classify_model.clone(),
            instructions: SUMMARY_INSTRUCTIONS.into(),
            input: summary_input(&prev, &new_text),
            max_output_tokens: 400,
            reasoning_effort: Some(prefs.reasoning_effort.clone()),
            json_schema: None,
        })
    });
    let mut ctx = lock(&shared.context);
    match result {
        Some(Ok(summary)) => ctx.apply_summary(summary.trim()),
        Some(Err(e)) => {
            tracing::warn!(kind = ?e.kind, "resumen fallido");
            ctx.drop_evicted();
        }
        None => ctx.drop_evicted(),
    }
}

fn answer_loop(shared: Arc<Shared>) {
    loop {
        let job = {
            let mut slot = lock(&shared.slot);
            loop {
                if shared.closed.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(job) = slot.take() {
                    break job;
                }
                slot = match shared.wake.wait(slot) {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
            }
        };
        answer(&shared, job);
    }
}

fn answer(shared: &Shared, job: AnswerJob) {
    let is_active = || shared.active_token.load(Ordering::SeqCst) == job.token;
    if !is_active() {
        return; // sustituida antes de empezar
    }
    let Some(llm) = lock(&shared.llm).clone() else {
        shared.completed(
            job.question_id,
            AnswerStatus::Failed,
            String::new(),
            AnswerBasis::Unknown,
            Some("la IA no está disponible".into()),
        );
        return;
    };
    let prefs = lock(&shared.prefs).clone();
    let snapshot = lock(&shared.context).snapshot();
    let req = LlmRequest {
        model: prefs.answer_model.clone(),
        instructions: answer_instructions(&prefs.answer_language),
        input: answer_input(&snapshot, &job.question),
        max_output_tokens: 400,
        reasoning_effort: Some(prefs.reasoning_effort.clone()),
        json_schema: None,
    };
    let mut parser = BasisParser::default();
    let mut visible = String::new();
    let mut first: Option<u64> = None;
    let emit = |text: &str, visible: &mut String, first: &mut Option<u64>| {
        if text.is_empty() {
            return;
        }
        if first.is_none() {
            *first = Some(job.since.elapsed().as_millis() as u64);
        }
        visible.push_str(text);
        shared.publisher.publish(AppEvent::AnswerDelta(AnswerDelta {
            question_id: job.question_id,
            delta: text.to_string(),
        }));
    };
    let result = llm.stream(&req, &mut |d| {
        if !is_active() {
            return false;
        }
        let v = parser.push(d);
        emit(&v, &mut visible, &mut first);
        true
    });
    let (status, message) = match result {
        Ok(_) if is_active() => {
            let tail = parser.finish();
            emit(&tail, &mut visible, &mut first);
            (AnswerStatus::Completed, None)
        }
        Ok(_) => (AnswerStatus::Cancelled, None),
        Err(e) if e.kind == LlmErrorKind::Cancelled => (AnswerStatus::Cancelled, None),
        Err(e) => {
            tracing::warn!(kind = ?e.kind, "respuesta fallida");
            (AnswerStatus::Failed, Some(e.message))
        }
    };
    if let Some(ms) = first {
        let mut all = lock(&shared.first_token_ms);
        all.push(ms);
        let mut sorted = all.clone();
        sorted.sort_unstable();
        let pct = |p: f64| sorted[((sorted.len() - 1) as f64 * p).round() as usize];
        tracing::info!(
            ms,
            p50 = pct(0.5),
            p95 = pct(0.95),
            n = sorted.len(),
            "primer texto de la respuesta"
        );
    }
    if status == AnswerStatus::Completed {
        lock(&shared.context).record_answer(&job.question, &visible);
    }
    if is_active() {
        shared.active_token.store(0, Ordering::SeqCst);
    }
    shared.completed(job.question_id, status, visible, parser.basis(), message);
}

/// Envía los eventos a la interfaz y pasa las transcripciones finales al asistente.
pub struct AssistantFeed {
    inner: Arc<dyn EventSink>,
    assistant: Arc<AssistantService>,
}

impl AssistantFeed {
    pub fn new(inner: Arc<dyn EventSink>, assistant: Arc<AssistantService>) -> Self {
        Self { inner, assistant }
    }
}

impl EventSink for AssistantFeed {
    fn emit(&self, envelope: &crate::domain::events::EventEnvelope) {
        self.inner.emit(envelope);
        if let AppEvent::TranscriptFinal(s) = &envelope.event {
            self.assistant
                .on_final(s.source, &s.text, s.start_ms, s.end_ms);
        }
    }
}
