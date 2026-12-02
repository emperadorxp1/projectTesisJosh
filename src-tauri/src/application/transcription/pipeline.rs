//! Transcripción de la captura: un trabajador y una conexión por fuente.
//!
//! El trabajador de captura solo deja bloques en una cola acotada (`try_send`); si se llena,
//! el bloque se descarta y se cuenta. Cada trabajador de transcripción remuestrea a 24 kHz,
//! detecta turnos, envía el audio en lotes y publica parciales y finales.
//!
//! Sin conexión no se acumula audio: se descarta (y se mide) hasta que vuelve. La conexión se
//! reintenta con espera creciente y jitter; agotados los intentos, la IA queda "no disponible"
//! y la captura sigue funcionando.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::application::publisher::Publisher;
use crate::application::transcription::segments::{SegmentTracker, Turn};
use crate::audio::resample::StreamResampler;
use crate::audio::turns::{GateAction, TurnConfig, TurnGate};
use crate::domain::audio::AudioFrame;
use crate::domain::events::{AppEvent, AudioSourceKind, TranscriptionState, TranscriptionStatus};
use crate::domain::ports::{FrameSink, RealtimeTranscriber, StreamEvent, TranscriptionStream};

/// Frecuencia que exige el proveedor (D-008).
pub const TARGET_RATE: u32 = 24_000;

#[derive(Debug, Clone)]
pub struct TranscriptionOptions {
    /// Idiomas ISO 639-1 que se indican al proveedor.
    pub languages: Vec<String>,
    /// Esperas entre intentos de conexión; agotadas, la IA queda no disponible.
    pub backoff: Vec<Duration>,
    /// Una conexión que dura más que esto reinicia el contador de intentos.
    pub stable_after: Duration,
    /// Bloques en cola por fuente (~20 ms cada uno).
    pub queue_frames: usize,
    /// Audio que se agrupa en cada envío.
    pub batch_ms: u32,
    /// Espera máxima a los finales pendientes al terminar.
    pub drain_timeout: Duration,
    pub poll: Duration,
    pub stats_interval: Duration,
    pub turns: TurnConfig,
}

impl Default for TranscriptionOptions {
    fn default() -> Self {
        Self {
            languages: vec!["es".into()],
            backoff: [500, 1_000, 2_000, 4_000, 8_000, 16_000]
                .map(Duration::from_millis)
                .to_vec(),
            stable_after: Duration::from_secs(30),
            queue_frames: 100,
            batch_ms: 100,
            drain_timeout: Duration::from_secs(3),
            poll: Duration::from_millis(20),
            stats_interval: Duration::from_secs(60),
            turns: TurnConfig::default(),
        }
    }
}

pub fn publish_status(
    publisher: &Publisher,
    source: AudioSourceKind,
    state: TranscriptionState,
    message: Option<String>,
) {
    publisher.publish(AppEvent::TranscriptionStatus(TranscriptionStatus {
        source,
        state,
        message,
    }));
}

/// Destino que no transcribe: descarta los bloques.
pub struct NoTranscription;

impl FrameSink for NoTranscription {
    fn push(&mut self, _frame: AudioFrame) {}
}

enum Msg {
    Frame(AudioFrame),
    Finish,
}

struct Route {
    source: AudioSourceKind,
    tx: SyncSender<Msg>,
    full_drops: Arc<AtomicU64>,
}

pub struct TranscriptionSink {
    routes: Vec<Route>,
    workers: Vec<JoinHandle<()>>,
    finish_timeout: Duration,
}

impl TranscriptionSink {
    pub fn start(
        publisher: Arc<Publisher>,
        connector: Arc<dyn RealtimeTranscriber>,
        sources: &[AudioSourceKind],
        opts: TranscriptionOptions,
    ) -> Self {
        let mut routes = Vec::new();
        let mut workers = Vec::new();
        for &source in sources {
            let (tx, rx) = mpsc::sync_channel(opts.queue_frames.max(1));
            let full_drops = Arc::new(AtomicU64::new(0));
            let worker = SourceWorker::new(
                source,
                publisher.clone(),
                connector.clone(),
                rx,
                full_drops.clone(),
                opts.clone(),
            );
            match std::thread::Builder::new()
                .name("transcription".into())
                .spawn(move || worker.run())
            {
                Ok(handle) => {
                    workers.push(handle);
                    routes.push(Route {
                        source,
                        tx,
                        full_drops,
                    });
                }
                Err(e) => {
                    tracing::error!(
                        ?source,
                        "no se pudo lanzar el trabajador de transcripción: {e}"
                    );
                    publish_status(
                        &publisher,
                        source,
                        TranscriptionState::Unavailable,
                        Some("No se pudo iniciar la transcripción.".into()),
                    );
                }
            }
        }
        Self {
            routes,
            workers,
            finish_timeout: opts.drain_timeout + Duration::from_secs(2),
        }
    }
}

impl FrameSink for TranscriptionSink {
    fn push(&mut self, frame: AudioFrame) {
        if let Some(r) = self.routes.iter().find(|r| r.source == frame.source) {
            match r.tx.try_send(Msg::Frame(frame)) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => {
                    r.full_drops.fetch_add(1, Ordering::Relaxed);
                }
                Err(TrySendError::Disconnected(_)) => {}
            }
        }
    }

    /// Pide a cada trabajador que cierre su turno y espera, como mucho `finish_timeout`.
    /// Un trabajador bloqueado (p. ej. conectando) se suelta: terminará solo.
    fn finish(&mut self) {
        for r in self.routes.drain(..) {
            let _ = r.tx.send(Msg::Finish);
        }
        let deadline = Instant::now() + self.finish_timeout;
        for w in self.workers.drain(..) {
            while !w.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if w.is_finished() {
                let _ = w.join();
            } else {
                tracing::warn!("un trabajador de transcripción no terminó a tiempo; se suelta");
            }
        }
    }
}

impl Drop for TranscriptionSink {
    fn drop(&mut self) {
        if !self.workers.is_empty() {
            self.finish();
        }
    }
}

struct SourceWorker {
    source: AudioSourceKind,
    publisher: Arc<Publisher>,
    connector: Arc<dyn RealtimeTranscriber>,
    rx: Receiver<Msg>,
    full_drops: Arc<AtomicU64>,
    opts: TranscriptionOptions,
    stream: Option<Box<dyn TranscriptionStream>>,
    gate: TurnGate,
    resampler: Option<StreamResampler>,
    tracker: SegmentTracker,
    resampled: Vec<f32>,
    pcm: Vec<i16>,
    pending: Vec<i16>,
    attempts: usize,
    next_attempt: Instant,
    gave_up: bool,
    ever_connected: bool,
    connected_since: Option<Instant>,
    /// Audio descartado por no haber conexión (ms).
    offline_ms: u64,
    turns_lost: usize,
    rng: u64,
}

impl SourceWorker {
    fn new(
        source: AudioSourceKind,
        publisher: Arc<Publisher>,
        connector: Arc<dyn RealtimeTranscriber>,
        rx: Receiver<Msg>,
        full_drops: Arc<AtomicU64>,
        opts: TranscriptionOptions,
    ) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9)
            ^ (source as u64).wrapping_mul(0x2545_F491_4F6C_DD1D);
        Self {
            source,
            publisher,
            connector,
            rx,
            full_drops,
            gate: TurnGate::new(opts.turns.clone()),
            opts,
            stream: None,
            resampler: None,
            tracker: SegmentTracker::new(source),
            resampled: Vec::new(),
            pcm: Vec::new(),
            pending: Vec::new(),
            attempts: 0,
            next_attempt: Instant::now(),
            gave_up: false,
            ever_connected: false,
            connected_since: None,
            offline_ms: 0,
            turns_lost: 0,
            rng: seed | 1,
        }
    }

    fn status(&self, state: TranscriptionState, message: Option<String>) {
        publish_status(&self.publisher, self.source, state, message);
    }

    /// Factor aleatorio en [0,8; 1,2] (xorshift; no necesita calidad criptográfica).
    fn jitter(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        0.8 + (self.rng % 1_000) as f64 / 1_000.0 * 0.4
    }

    fn run(mut self) {
        let mut last_stats = Instant::now();
        loop {
            if self.stream.is_none() && !self.gave_up && Instant::now() >= self.next_attempt {
                self.try_connect();
            }
            match self.rx.recv_timeout(self.opts.poll) {
                Ok(Msg::Frame(f)) => self.on_frame(f),
                Ok(Msg::Finish) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.poll_stream();
            if last_stats.elapsed() >= self.opts.stats_interval {
                last_stats = Instant::now();
                self.log_stats("estado de transcripción");
            }
        }
        self.finish();
    }

    fn try_connect(&mut self) {
        if !self.ever_connected && self.attempts == 0 {
            self.status(TranscriptionState::Connecting, None);
        }
        match self.connector.connect(&self.opts.languages) {
            Ok(stream) => {
                self.stream = Some(stream);
                self.tracker.new_connection();
                self.ever_connected = true;
                self.connected_since = Some(Instant::now());
                self.gate.reset();
                self.pending.clear();
                tracing::info!(source = ?self.source, "transcripción conectada");
                self.status(TranscriptionState::Connected, None);
            }
            Err(e) if !e.retryable => {
                self.gave_up = true;
                tracing::warn!(source = ?self.source, "transcripción no disponible: {}", e.message);
                self.status(TranscriptionState::Unavailable, Some(e.message));
            }
            Err(e) => self.schedule_retry(e.message),
        }
    }

    fn schedule_retry(&mut self, reason: String) {
        let Some(base) = self.opts.backoff.get(self.attempts).copied() else {
            self.gave_up = true;
            tracing::warn!(source = ?self.source, attempts = self.attempts, "transcripción no disponible: {reason}");
            self.status(
                TranscriptionState::Unavailable,
                Some(format!(
                    "No se pudo conectar tras {} intentos: {reason}",
                    self.attempts
                )),
            );
            return;
        };
        let delay = base.mul_f64(self.jitter());
        self.attempts += 1;
        self.next_attempt = Instant::now() + delay;
        tracing::info!(source = ?self.source, attempt = self.attempts, delay_ms = delay.as_millis() as u64, "reintentando la transcripción: {reason}");
        self.status(TranscriptionState::Reconnecting, Some(reason));
    }

    fn on_closed(&mut self, reason: String) {
        self.stream = None;
        self.gate.reset();
        self.pending.clear();
        let (events, lost) = self.tracker.abandon_pending();
        self.turns_lost += lost;
        events.into_iter().for_each(|e| self.publisher.publish(e));
        if self
            .connected_since
            .take()
            .is_some_and(|t| t.elapsed() >= self.opts.stable_after)
        {
            self.attempts = 0;
        }
        tracing::warn!(source = ?self.source, lost_turns = lost, "conexión de transcripción perdida: {reason}");
        self.schedule_retry(reason);
    }

    fn on_frame(&mut self, frame: AudioFrame) {
        if frame.samples.is_empty() || frame.sample_rate == 0 {
            return;
        }
        if self.stream.is_none() {
            self.offline_ms += frame.samples.len() as u64 * 1000 / frame.sample_rate as u64;
            return;
        }
        // Desfase entre el reloj del detector y el de la sesión, para fechar los turnos.
        let offset = frame.start_ms as i64 - self.gate.clock_ms() as i64;
        if frame.discontinuity
            && let Some(commit) = self.gate.flush()
        {
            self.handle(commit, offset);
        }
        if self.resampler.as_ref().map(|r| r.in_rate()) != Some(frame.sample_rate) {
            match StreamResampler::new(frame.sample_rate, TARGET_RATE) {
                Ok(r) => self.resampler = Some(r),
                Err(e) => {
                    tracing::error!(source = ?self.source, "remuestreo imposible: {e}");
                    return;
                }
            }
        }
        self.resampled.clear();
        if let Some(r) = self.resampler.as_mut()
            && let Err(e) = r.process(&frame.samples, &mut self.resampled)
        {
            tracing::error!(source = ?self.source, "error de remuestreo: {e}");
            return;
        }
        self.pcm.clear();
        self.pcm.extend(
            self.resampled
                .iter()
                .map(|&s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16),
        );
        let pcm = std::mem::take(&mut self.pcm);
        for action in self.gate.push(&pcm) {
            self.handle(action, offset);
        }
        self.pcm = pcm;
    }

    fn handle(&mut self, action: GateAction, offset: i64) {
        match action {
            GateAction::Append(samples) => {
                self.pending.extend_from_slice(&samples);
                let batch = (self.opts.batch_ms as usize * TARGET_RATE as usize) / 1000;
                if self.pending.len() >= batch {
                    self.flush_pending();
                }
            }
            GateAction::Commit { start_ms, end_ms } => {
                self.flush_pending();
                let Some(stream) = self.stream.as_mut() else {
                    return;
                };
                if !stream.commit() {
                    self.on_closed("la conexión se cerró".into());
                    return;
                }
                let behind = self.gate.clock_ms().saturating_sub(end_ms);
                let shift = |ms: u64| (ms as i64 + offset).max(0) as u64;
                self.tracker.on_commit(Turn {
                    start_ms: shift(start_ms),
                    end_ms: shift(end_ms),
                    speech_end: Instant::now()
                        .checked_sub(Duration::from_millis(behind))
                        .unwrap_or_else(Instant::now),
                });
            }
        }
    }

    fn flush_pending(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let ok = self
            .stream
            .as_mut()
            .is_some_and(|s| s.append(&self.pending));
        self.pending.clear();
        if !ok && self.stream.is_some() {
            self.on_closed("la conexión se cerró".into());
        }
    }

    fn poll_stream(&mut self) {
        let Some(stream) = self.stream.as_mut() else {
            return;
        };
        let now = Instant::now();
        for ev in stream.poll() {
            if let StreamEvent::Closed { reason } = ev {
                self.on_closed(reason);
                return;
            }
            for out in self.tracker.on_event(ev, now) {
                self.publisher.publish(out);
            }
        }
    }

    fn finish(&mut self) {
        if self.stream.is_some() {
            if let Some(commit) = self.gate.flush() {
                self.handle(commit, 0);
            }
            self.flush_pending();
            let deadline = Instant::now() + self.opts.drain_timeout;
            while self.stream.is_some() && self.tracker.has_pending() && Instant::now() < deadline {
                self.poll_stream();
                std::thread::sleep(self.opts.poll);
            }
        }
        let (events, lost) = self.tracker.abandon_pending();
        self.turns_lost += lost;
        events.into_iter().for_each(|e| self.publisher.publish(e));
        self.stream = None;
        self.log_stats("transcripción terminada");
    }

    /// Solo métricas: nunca audio ni texto.
    fn log_stats(&self, msg: &str) {
        let (f, l) = (&self.tracker.first_text, &self.tracker.final_text);
        tracing::info!(
            source = ?self.source,
            turns = l.len(),
            first_text_p50_ms = f.percentile(50.0),
            first_text_p95_ms = f.percentile(95.0),
            final_p50_ms = l.percentile(50.0),
            final_p95_ms = l.percentile(95.0),
            offline_ms = self.offline_ms,
            queue_full_drops = self.full_drops.load(Ordering::Relaxed),
            lost_turns = self.turns_lost,
            "{msg}"
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::domain::events::{EventEnvelope, TranscriptSegment};
    use crate::domain::ports::EventSink;
    use crate::infrastructure::transcription::fake::FakeTranscriber;
    use AudioSourceKind::{LocalMic, RemoteAudio};

    #[derive(Default)]
    struct MemorySink(Mutex<Vec<EventEnvelope>>);
    impl EventSink for MemorySink {
        fn emit(&self, envelope: &EventEnvelope) {
            self.0.lock().unwrap().push(envelope.clone());
        }
    }
    impl MemorySink {
        fn events(&self) -> Vec<AppEvent> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .map(|e| e.event.clone())
                .collect()
        }
        fn finals(&self, source: AudioSourceKind) -> Vec<TranscriptSegment> {
            self.events()
                .into_iter()
                .filter_map(|e| match e {
                    AppEvent::TranscriptFinal(s) if s.source == source => Some(s),
                    _ => None,
                })
                .collect()
        }
        fn states(&self, source: AudioSourceKind) -> Vec<TranscriptionState> {
            self.events()
                .into_iter()
                .filter_map(|e| match e {
                    AppEvent::TranscriptionStatus(s) if s.source == source => Some(s.state),
                    _ => None,
                })
                .collect()
        }
    }

    /// Genera bloques de 20 ms a 48 kHz, como la sesión de captura.
    struct Feeder {
        source: AudioSourceKind,
        seq: u64,
        ms: u64,
    }
    impl Feeder {
        fn new(source: AudioSourceKind) -> Self {
            Self {
                source,
                seq: 0,
                ms: 0,
            }
        }
        fn feed(&mut self, sink: &mut TranscriptionSink, voiced: bool, ms: u64) {
            for _ in 0..ms / 20 {
                let samples = (0..960)
                    .map(|i| {
                        if voiced {
                            ((self.seq * 960 + i) as f32 * 0.06).sin() * 0.25
                        } else {
                            0.0
                        }
                    })
                    .collect();
                sink.push(AudioFrame {
                    source: self.source,
                    sequence: self.seq,
                    start_ms: self.ms,
                    sample_rate: 48_000,
                    samples,
                    discontinuity: false,
                });
                self.seq += 1;
                self.ms += 20;
            }
        }
        /// Una intervención de 1,5 s seguida de 1,2 s de silencio (cierra el turno).
        fn turn(&mut self, sink: &mut TranscriptionSink) {
            self.feed(sink, true, 1_500);
            self.feed(sink, false, 1_200);
        }
    }

    fn opts() -> TranscriptionOptions {
        TranscriptionOptions {
            languages: vec!["es".into(), "en".into()],
            backoff: vec![Duration::from_millis(5); 3],
            queue_frames: 100_000,
            drain_timeout: Duration::from_millis(500),
            poll: Duration::from_millis(2),
            ..Default::default()
        }
    }

    fn start(
        fake: &FakeTranscriber,
        sources: &[AudioSourceKind],
        opts: TranscriptionOptions,
    ) -> (Arc<MemorySink>, TranscriptionSink) {
        let sink = Arc::new(MemorySink::default());
        let publisher = Arc::new(Publisher::new(sink.clone(), "s1"));
        let t = TranscriptionSink::start(publisher, Arc::new(fake.clone()), sources, opts);
        (sink, t)
    }

    fn wait_until(cond: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if cond() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn partials_then_one_final_per_turn_without_duplicates() {
        let fake = FakeTranscriber::default();
        let (sink, mut t) = start(&fake, &[RemoteAudio], opts());
        let mut f = Feeder::new(RemoteAudio);
        for _ in 0..3 {
            f.turn(&mut t);
        }
        assert!(wait_until(|| sink.finals(RemoteAudio).len() == 3));
        t.finish();

        let finals = sink.finals(RemoteAudio);
        let texts: Vec<&str> = finals.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Turno 1 completo.",
                "Turno 2 completo.",
                "Turno 3 completo."
            ]
        );
        // Un final por segmento y ningún parcial después de su final.
        let mut seen_final = std::collections::HashSet::new();
        for e in sink.events() {
            match e {
                AppEvent::TranscriptPartial(s) => assert!(!seen_final.contains(&s.segment_id)),
                AppEvent::TranscriptFinal(s) => assert!(seen_final.insert(s.segment_id)),
                _ => {}
            }
        }
        // Turnos fechados en el reloj de la sesión (voz en 0, 2,7 y 5,4 s; pre-roll de 300 ms).
        // El remuestreador añade unas decenas de ms de retardo: se admite un margen.
        let starts: Vec<u64> = finals.iter().map(|s| s.start_ms).collect();
        for (got, want) in starts.iter().zip([0u64, 2_400, 5_100]) {
            assert!(
                got.abs_diff(want) <= 60,
                "inicio {got} ms, esperado {want} ms"
            );
        }
        assert!(finals.iter().all(|s| s.end_ms > s.start_ms));
        assert_eq!(
            sink.states(RemoteAudio)[..2],
            [
                TranscriptionState::Connecting,
                TranscriptionState::Connected
            ]
        );
        assert_eq!(*fake.shared.languages.lock().unwrap(), vec!["es", "en"]);
        // Solo se envía audio con voz (+ pre-roll y cierre), no los silencios.
        let sent_ms = fake.shared.appended_samples.load(Ordering::SeqCst) * 1000 / 24_000;
        assert!(sent_ms < 3 * 2_700, "enviados {sent_ms} ms");
        assert_eq!(fake.shared.open_streams.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn out_of_order_finals_keep_their_turn_times() {
        let fake = FakeTranscriber::default();
        fake.shared.reverse_finals.store(true, Ordering::SeqCst);
        let (sink, mut t) = start(&fake, &[LocalMic], opts());
        let mut f = Feeder::new(LocalMic);
        f.turn(&mut t);
        f.turn(&mut t);
        assert!(wait_until(|| sink.finals(LocalMic).len() == 2));
        t.finish();
        let finals = sink.finals(LocalMic);
        assert_eq!(finals[0].text, "Turno 2 completo.");
        assert!(finals[0].start_ms > finals[1].start_ms);
    }

    #[test]
    fn reconnects_after_a_drop_and_does_not_buffer_offline_audio() {
        let fake = FakeTranscriber::default();
        let (sink, mut t) = start(&fake, &[RemoteAudio], opts());
        let mut f = Feeder::new(RemoteAudio);
        f.turn(&mut t);
        assert!(wait_until(|| sink.finals(RemoteAudio).len() == 1));

        fake.shared.fail_next_connects.store(1, Ordering::SeqCst);
        fake.shared.kill_epoch.fetch_add(1, Ordering::SeqCst);
        f.feed(&mut t, true, 200); // se detecta el corte al enviar
        assert!(wait_until(
            || fake.shared.connects.load(Ordering::SeqCst) == 3
        ));
        assert!(wait_until(
            || sink.states(RemoteAudio).last() == Some(&TranscriptionState::Connected)
        ));

        f.turn(&mut t);
        assert!(wait_until(|| sink.finals(RemoteAudio).len() == 2));
        t.finish();
        let states = sink.states(RemoteAudio);
        assert!(states.contains(&TranscriptionState::Reconnecting));
        // Ningún segmento se repite tras reconectar.
        let ids: Vec<String> = sink
            .finals(RemoteAudio)
            .into_iter()
            .map(|s| s.segment_id)
            .collect();
        assert_ne!(ids[0], ids[1]);
    }

    #[test]
    fn gives_up_after_bounded_retries_and_capture_keeps_working() {
        let fake = FakeTranscriber::default();
        fake.shared
            .fail_next_connects
            .store(1_000, Ordering::SeqCst);
        let (sink, mut t) = start(&fake, &[RemoteAudio], opts());
        assert!(wait_until(
            || sink.states(RemoteAudio).last() == Some(&TranscriptionState::Unavailable)
        ));
        // 1 intento inicial + 3 reintentos, y nada más.
        assert_eq!(fake.shared.connects.load(Ordering::SeqCst), 4);
        let mut f = Feeder::new(RemoteAudio);
        f.turn(&mut t); // la captura sigue entregando bloques sin bloquearse
        let started = Instant::now();
        t.finish();
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(sink.finals(RemoteAudio).is_empty());
        let msg = sink.events().into_iter().rev().find_map(|e| match e {
            AppEvent::TranscriptionStatus(s) => s.message,
            _ => None,
        });
        assert!(msg.unwrap().contains("tras 3 intentos"));
    }

    #[test]
    fn invalid_key_is_not_retried() {
        let fake = FakeTranscriber::default();
        fake.shared.reject_auth.store(true, Ordering::SeqCst);
        let (sink, mut t) = start(&fake, &[LocalMic, RemoteAudio], opts());
        assert!(wait_until(|| {
            sink.states(LocalMic).last() == Some(&TranscriptionState::Unavailable)
                && sink.states(RemoteAudio).last() == Some(&TranscriptionState::Unavailable)
        }));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(
            fake.shared.connects.load(Ordering::SeqCst),
            2,
            "uno por fuente"
        );
        t.finish();
    }

    #[test]
    fn finish_closes_the_open_turn_and_waits_for_its_final() {
        let fake = FakeTranscriber::default();
        let (sink, mut t) = start(&fake, &[LocalMic], opts());
        let mut f = Feeder::new(LocalMic);
        f.feed(&mut t, true, 1_500); // se detiene la captura mientras se habla
        t.finish();
        assert_eq!(sink.finals(LocalMic).len(), 1);
    }

    #[test]
    fn full_queue_drops_frames_instead_of_blocking_capture() {
        let fake = FakeTranscriber::default();
        fake.shared.connect_delay_ms.store(300, Ordering::SeqCst);
        let (_sink, mut t) = start(
            &fake,
            &[LocalMic],
            TranscriptionOptions {
                queue_frames: 5,
                ..opts()
            },
        );
        let started = Instant::now();
        let mut f = Feeder::new(LocalMic);
        f.feed(&mut t, true, 1_000);
        assert!(
            started.elapsed() < Duration::from_millis(200),
            "push no bloquea"
        );
        let drops: u64 = t
            .routes
            .iter()
            .map(|r| r.full_drops.load(Ordering::Relaxed))
            .sum();
        assert!(drops > 0);
        t.finish();
    }
}
