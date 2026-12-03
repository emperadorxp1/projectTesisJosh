//! Sesión de captura real (SPEC §5.1): un hilo trabajador por sesión que, para cada fuente,
//! drena su cola acotada, convierte a mono, mide nivel y silencio, numera y marca en el tiempo
//! los bloques, y gestiona pausa, reconexión limitada y cambios del dispositivo predeterminado.
//!
//! Los callbacks de audio solo empujan muestras a la cola; todo lo demás ocurre aquí.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::application::publisher::Publisher;
use crate::audio::dsp::downmix_into;
use crate::audio::level::{LevelMeter, to_dbfs};
use crate::audio::queue::{SampleConsumer, sample_queue};
use crate::audio::silence::SilenceDetector;
use crate::domain::audio::{AudioFrame, SourceSpec, StreamFormat};
use crate::domain::events::{AppEvent, AudioLevel, AudioSourceKind, SessionStatus};
use crate::domain::ports::{ActiveCapture, AudioBackend, EventSink, FrameSink};
use crate::error::{AppError, AppResult};

/// 2 s de audio de 8 canales a 48 kHz: holgura de sobra para el trabajador (tick de 20 ms).
pub const QUEUE_CAPACITY: usize = 48_000 * 8 * 2;

#[derive(Debug, Clone)]
pub struct SessionOptions {
    pub tick: Duration,
    pub level_interval: Duration,
    pub default_poll: Duration,
    /// Esperas entre reintentos de reapertura; al agotarse, la sesión se detiene.
    pub reconnect_backoff: Vec<Duration>,
    pub silence_threshold_dbfs: f32,
    pub silence_hold_ms: u64,
    /// Cada cuánto se registra en el log el estado de las colas (evidencia para sesiones largas).
    pub stats_interval: Duration,
    /// Fallos de una fuente separados menos que esto cuentan como el mismo episodio.
    pub flap_window: Duration,
    pub queue_capacity: usize,
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            tick: Duration::from_millis(20),
            level_interval: Duration::from_millis(100),
            default_poll: Duration::from_secs(2),
            reconnect_backoff: [250, 500, 1_000, 2_000, 4_000]
                .into_iter()
                .map(Duration::from_millis)
                .collect(),
            silence_threshold_dbfs: -50.0,
            silence_hold_ms: 800,
            stats_interval: Duration::from_secs(60),
            flap_window: Duration::from_secs(30),
            queue_capacity: QUEUE_CAPACITY,
        }
    }
}

/// Crea el destino de los bloques una vez abiertas las fuentes (recibe el publicador de la
/// sesión para emitir sus propios eventos con la misma secuencia).
pub type FrameSinkFactory =
    Box<dyn FnOnce(Arc<Publisher>, &[AudioSourceKind]) -> Box<dyn FrameSink> + Send>;

#[derive(Default)]
struct Control {
    stop: AtomicBool,
    paused: AtomicBool,
}

pub struct CaptureSession {
    pub session_id: String,
    control: Arc<Control>,
    thread: Option<JoinHandle<()>>,
}

impl CaptureSession {
    /// Abre todas las fuentes y lanza el trabajador. Si alguna no abre, libera las demás y falla.
    pub fn start(
        backend: Arc<dyn AudioBackend>,
        sink: Arc<dyn EventSink>,
        make_frames: FrameSinkFactory,
        specs: Vec<SourceSpec>,
        opts: SessionOptions,
    ) -> AppResult<Self> {
        let session_id = uuid::Uuid::new_v4().to_string();
        let publisher = Arc::new(Publisher::new(sink, session_id.clone()));
        publisher.publish(status(SessionStatus::Starting));

        let started = Instant::now();
        let mut sources: Vec<Source> = specs.into_iter().map(|s| Source::new(s, &opts)).collect();
        for i in 0..sources.len() {
            if let Err(e) = sources[i].open(backend.as_ref(), &opts, started) {
                sources.iter_mut().for_each(Source::close);
                publisher.publish(status(SessionStatus::Stopped));
                return Err(e);
            }
        }
        for s in &sources {
            if let Some(f) = &s.format {
                tracing::info!(source = ?s.kind, "fuente abierta: {}", f.description);
            }
        }

        let kinds: Vec<AudioSourceKind> = sources.iter().map(|s| s.kind).collect();
        let frames = make_frames(publisher.clone(), &kinds);

        let control = Arc::new(Control::default());
        let worker = Worker {
            backend,
            publisher,
            frames,
            sources,
            opts,
            control: control.clone(),
            started,
            aborted: false,
        };
        let thread = std::thread::Builder::new()
            .name("capture-session".into())
            .spawn(move || worker.run())
            .map_err(|e| AppError::Internal(format!("no se pudo lanzar el trabajador: {e}")))?;
        Ok(Self {
            session_id,
            control,
            thread: Some(thread),
        })
    }

    pub fn set_paused(&self, paused: bool) {
        self.control.paused.store(paused, Ordering::Relaxed);
    }

    /// El trabajador terminó (parada pedida o fallo irrecuperable).
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(|t| t.is_finished())
    }

    /// Detiene la sesión, libera los dispositivos y espera al trabajador.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.control.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn status(status: SessionStatus) -> AppEvent {
    AppEvent::SessionStatus {
        status,
        demo: false,
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

fn source_label(kind: AudioSourceKind) -> &'static str {
    match kind {
        AudioSourceKind::LocalMic => "el micrófono",
        AudioSourceKind::RemoteAudio => "el audio remoto",
    }
}

struct Reconnect {
    attempt: usize,
    next_at: Instant,
}

struct Source {
    spec: SourceSpec,
    kind: AudioSourceKind,
    capture: Option<Box<dyn ActiveCapture>>,
    consumer: Option<SampleConsumer>,
    format: Option<StreamFormat>,
    default_id: Option<String>,
    reconnect: Option<Reconnect>,
    failure_streak: usize,
    last_failure: Option<Instant>,
    // Contadores (acumulan entre reaperturas).
    dropped_before: u64,
    seen_dropped: u64,
    seen_discontinuities: u64,
    pending_discontinuity: bool,
    // Marcas de tiempo.
    sequence: u64,
    epoch_ms: u64,
    frames_since_open: u64,
    // Medición.
    meter: LevelMeter,
    silence: SilenceDetector,
    fill_max: f32,
    /// Máximo de ocupación desde el último resumen periódico.
    fill_peak: f32,
    raw: Vec<f32>,
}

impl Source {
    fn new(spec: SourceSpec, opts: &SessionOptions) -> Self {
        Self {
            kind: spec.kind(),
            spec,
            capture: None,
            consumer: None,
            format: None,
            default_id: None,
            reconnect: None,
            failure_streak: 0,
            last_failure: None,
            dropped_before: 0,
            seen_dropped: 0,
            seen_discontinuities: 0,
            pending_discontinuity: false,
            sequence: 0,
            epoch_ms: 0,
            frames_since_open: 0,
            meter: LevelMeter::default(),
            silence: SilenceDetector::new(opts.silence_threshold_dbfs, opts.silence_hold_ms),
            fill_max: 0.0,
            fill_peak: 0.0,
            raw: Vec::with_capacity(48_000),
        }
    }

    fn is_input(&self) -> bool {
        self.kind == AudioSourceKind::LocalMic
    }

    fn open(
        &mut self,
        backend: &dyn AudioBackend,
        opts: &SessionOptions,
        started: Instant,
    ) -> AppResult<()> {
        let (producer, consumer) = sample_queue(opts.queue_capacity);
        let capture = backend.open(&self.spec, producer)?;
        self.format = Some(capture.format().clone());
        self.capture = Some(capture);
        self.consumer = Some(consumer);
        self.seen_dropped = 0;
        self.seen_discontinuities = 0;
        self.epoch_ms = started.elapsed().as_millis() as u64;
        self.frames_since_open = 0;
        if self.spec.follows_default() {
            self.default_id = backend.default_device_id(self.is_input()).ok().flatten();
        }
        Ok(())
    }

    /// Para la captura y libera el dispositivo.
    fn close(&mut self) {
        if let Some(c) = self.capture.take() {
            c.stop();
        }
        if let Some(q) = self.consumer.take() {
            self.dropped_before += q.dropped();
        }
        // Tras cualquier cierre, el próximo bloque viene después de un hueco.
        self.pending_discontinuity = true;
    }

    fn dropped_total(&self) -> u64 {
        self.dropped_before + self.consumer.as_ref().map_or(0, |q| q.dropped())
    }

    /// Drena la cola y produce un bloque mono con marca de tiempo.
    fn process(&mut self) -> Option<AudioFrame> {
        let (q, fmt) = (self.consumer.as_mut()?, self.format.as_ref()?);
        let fill = q.fill_ratio();
        self.fill_max = self.fill_max.max(fill);
        self.fill_peak = self.fill_peak.max(fill);
        self.raw.clear();
        q.drain_into(&mut self.raw);

        let (dropped, disc) = (q.dropped(), q.device_discontinuities());
        if dropped > self.seen_dropped || disc > self.seen_discontinuities {
            self.pending_discontinuity = true;
            if dropped > self.seen_dropped {
                tracing::warn!(source = ?self.kind, dropped = dropped - self.seen_dropped, "cola saturada: muestras descartadas");
            }
            self.seen_dropped = dropped;
            self.seen_discontinuities = disc;
        }
        if self.raw.is_empty() {
            return None;
        }
        let mut mono = Vec::with_capacity(self.raw.len() / fmt.channels.max(1) as usize);
        downmix_into(&self.raw, fmt.channels as usize, &mut mono);
        self.meter.push(&mono);

        let start_ms =
            self.epoch_ms + self.frames_since_open * 1000 / fmt.sample_rate.max(1) as u64;
        self.frames_since_open += mono.len() as u64;
        let frame = AudioFrame {
            source: self.kind,
            sequence: self.sequence,
            start_ms,
            sample_rate: fmt.sample_rate,
            samples: mono,
            discontinuity: std::mem::take(&mut self.pending_discontinuity),
        };
        self.sequence += 1;
        Some(frame)
    }

    fn take_level(&mut self, window_ms: u64) -> Option<AudioLevel> {
        self.capture.as_ref()?;
        let (rms_dbfs, peak_dbfs) = match self.meter.take_window() {
            Some((rms, peak)) => (to_dbfs(rms), to_dbfs(peak)),
            None => (to_dbfs(0.0), to_dbfs(0.0)),
        };
        let silent = self.silence.update(rms_dbfs, window_ms);
        let level = AudioLevel {
            source: self.kind,
            rms_dbfs,
            peak_dbfs,
            silent,
            queue_fill: std::mem::take(&mut self.fill_max),
            dropped_samples: self.dropped_total(),
        };
        Some(level)
    }
}

struct Worker {
    backend: Arc<dyn AudioBackend>,
    publisher: Arc<Publisher>,
    frames: Box<dyn FrameSink>,
    sources: Vec<Source>,
    opts: SessionOptions,
    control: Arc<Control>,
    started: Instant,
    /// Fallo irrecuperable detectado: detener la sesión.
    aborted: bool,
}

enum Flow {
    Continue,
    /// Fallo irrecuperable: detener la sesión.
    Abort,
}

impl Worker {
    fn run(mut self) {
        self.publisher.publish(status(SessionStatus::Running));
        let mut paused = false;
        let mut last_level = Instant::now();
        let mut last_poll = Instant::now();
        let mut last_stats = Instant::now();

        while !self.control.stop.load(Ordering::Relaxed) {
            let want_paused = self.control.paused.load(Ordering::Relaxed);
            if want_paused != paused {
                paused = want_paused;
                if paused {
                    self.sources.iter_mut().for_each(Source::close);
                    tracing::info!("captura en pausa: dispositivos liberados");
                    self.publisher.publish(status(SessionStatus::Paused));
                } else {
                    self.resume();
                }
            }
            if paused {
                std::thread::sleep(self.opts.tick);
                continue;
            }

            if let Flow::Abort = self.step_sources() {
                break;
            }

            if last_stats.elapsed() >= self.opts.stats_interval {
                last_stats = Instant::now();
                for s in self.sources.iter_mut() {
                    tracing::info!(
                        source = ?s.kind,
                        queue_fill_peak = format!("{:.3}", std::mem::take(&mut s.fill_peak)),
                        dropped_total = s.dropped_total(),
                        frames = s.sequence,
                        "estado de captura"
                    );
                }
            }
            if last_poll.elapsed() >= self.opts.default_poll {
                last_poll = Instant::now();
                self.check_default_devices();
            }
            if self.aborted {
                break;
            }
            if last_level.elapsed() >= self.opts.level_interval {
                let window_ms = last_level.elapsed().as_millis() as u64;
                last_level = Instant::now();
                for s in self.sources.iter_mut() {
                    if let Some(level) = s.take_level(window_ms) {
                        self.publisher.publish(AppEvent::AudioLevel(level));
                    }
                }
            }
            std::thread::sleep(self.opts.tick);
        }

        self.sources.iter_mut().for_each(Source::close);
        tracing::info!(
            dropped = self.sources.iter().map(|s| s.dropped_before).sum::<u64>(),
            "sesión de captura detenida; dispositivos liberados"
        );
        // Cierra el último turno y espera (acotado) a los textos finales.
        self.frames.finish();
        self.publisher.publish(status(SessionStatus::Stopped));
    }

    fn resume(&mut self) {
        let now = Instant::now();
        for i in 0..self.sources.len() {
            let res = self.sources[i].open(self.backend.as_ref(), &self.opts, self.started);
            if let Err(e) = res {
                self.begin_reconnect(i, &e.to_string(), now);
            }
        }
        self.publish_running_or_reconnecting();
        tracing::info!("captura reanudada");
    }

    fn step_sources(&mut self) -> Flow {
        let now = Instant::now();
        for i in 0..self.sources.len() {
            if self.sources[i].reconnect.is_some() {
                if let Flow::Abort = self.try_reconnect(i, now) {
                    return Flow::Abort;
                }
                continue;
            }
            let failure = self.sources[i].capture.as_ref().and_then(|c| c.failure());
            if let Some(reason) = failure {
                // Drenar lo que quede antes de cerrar.
                if let Some(frame) = self.sources[i].process() {
                    self.frames.push(frame);
                }
                self.sources[i].close();
                self.begin_reconnect(i, &reason, now);
                continue;
            }
            if let Some(frame) = self.sources[i].process() {
                self.frames.push(frame);
            }
        }
        Flow::Continue
    }

    /// Empieza (o continúa) la reconexión de una fuente. Los fallos repetidos dentro de
    /// `flap_window` acumulan intentos: un dispositivo inestable acaba deteniendo la sesión.
    fn begin_reconnect(&mut self, i: usize, reason: &str, now: Instant) {
        let s = &mut self.sources[i];
        tracing::warn!(source = ?s.kind, "dispositivo perdido: {reason}");
        let recent = s
            .last_failure
            .is_some_and(|t| now.duration_since(t) < self.opts.flap_window);
        s.failure_streak = if recent { s.failure_streak + 1 } else { 1 };
        s.last_failure = Some(now);
        let attempt = s.failure_streak - 1;
        match self.opts.reconnect_backoff.get(attempt) {
            Some(delay) => {
                s.reconnect = Some(Reconnect {
                    attempt,
                    next_at: now + *delay,
                });
                self.publisher.publish(AppEvent::SessionError {
                    code: "device_lost".into(),
                    message: format!(
                        "Se perdió {}: {reason}. Reintentando…",
                        source_label(s.kind)
                    ),
                });
                self.publisher.publish(status(SessionStatus::Reconnecting));
            }
            None => {
                tracing::error!(source = ?s.kind, "dispositivo inestable: se detiene la captura");
                self.publisher.publish(AppEvent::SessionError {
                    code: "device_lost".into(),
                    message: format!(
                        "{} falla repetidamente ({reason}). La captura se ha detenido.",
                        capitalize(source_label(s.kind))
                    ),
                });
                self.aborted = true;
            }
        }
    }
    fn try_reconnect(&mut self, i: usize, now: Instant) -> Flow {
        let due = self.sources[i]
            .reconnect
            .as_ref()
            .is_some_and(|r| now >= r.next_at);
        if !due {
            return Flow::Continue;
        }
        match self.sources[i].open(self.backend.as_ref(), &self.opts, self.started) {
            Ok(()) => {
                self.sources[i].reconnect = None;
                tracing::info!(source = ?self.sources[i].kind, "dispositivo recuperado");
                self.publish_running_or_reconnecting();
                Flow::Continue
            }
            Err(e) => {
                let s = &mut self.sources[i];
                let r = s.reconnect.as_mut().expect("reconexión en curso");
                r.attempt += 1;
                match self.opts.reconnect_backoff.get(r.attempt) {
                    Some(delay) => {
                        r.next_at = now + *delay;
                        Flow::Continue
                    }
                    None => {
                        tracing::error!(source = ?s.kind, "no se pudo recuperar el dispositivo: {e}");
                        self.publisher.publish(AppEvent::SessionError {
                            code: "device_lost".into(),
                            message: format!(
                                "No se pudo recuperar {}. La captura se ha detenido.",
                                source_label(s.kind)
                            ),
                        });
                        Flow::Abort
                    }
                }
            }
        }
    }

    /// Reabre las fuentes que siguen al predeterminado si este cambió.
    fn check_default_devices(&mut self) {
        let now = Instant::now();
        for i in 0..self.sources.len() {
            let s = &self.sources[i];
            if !s.spec.follows_default() || s.reconnect.is_some() || s.capture.is_none() {
                continue;
            }
            let Ok(current) = self.backend.default_device_id(s.is_input()) else {
                continue;
            };
            if current.is_some() && current != s.default_id {
                tracing::info!(source = ?s.kind, "cambió el dispositivo predeterminado: reabriendo");
                self.publisher.publish(status(SessionStatus::Reconnecting));
                self.sources[i].close();
                match self.sources[i].open(self.backend.as_ref(), &self.opts, self.started) {
                    Ok(()) => self.publish_running_or_reconnecting(),
                    Err(e) => self.begin_reconnect(i, &e.to_string(), now),
                }
            }
        }
    }

    fn publish_running_or_reconnecting(&self) {
        let st = if self.sources.iter().any(|s| s.reconnect.is_some()) {
            SessionStatus::Reconnecting
        } else {
            SessionStatus::Running
        };
        self.publisher.publish(status(st));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::domain::events::EventEnvelope;
    use crate::infrastructure::audio::fake::FakeBackend;

    #[derive(Default)]
    struct MemorySink(Mutex<Vec<EventEnvelope>>);
    impl EventSink for MemorySink {
        fn emit(&self, envelope: &EventEnvelope) {
            self.0.lock().unwrap().push(envelope.clone());
        }
    }
    impl MemorySink {
        fn statuses(&self) -> Vec<SessionStatus> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .filter_map(|e| match e.event {
                    AppEvent::SessionStatus { status, .. } => Some(status),
                    _ => None,
                })
                .collect()
        }
        fn levels(&self) -> Vec<AudioLevel> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .filter_map(|e| match &e.event {
                    AppEvent::AudioLevel(l) => Some(l.clone()),
                    _ => None,
                })
                .collect()
        }
        fn errors(&self) -> usize {
            self.0
                .lock()
                .unwrap()
                .iter()
                .filter(|e| matches!(e.event, AppEvent::SessionError { .. }))
                .count()
        }
    }

    #[derive(Clone, Default)]
    struct Frames(Arc<Mutex<Vec<AudioFrame>>>);
    impl FrameSink for Frames {
        fn push(&mut self, frame: AudioFrame) {
            self.0.lock().unwrap().push(frame);
        }
    }
    impl Frames {
        fn factory(&self) -> FrameSinkFactory {
            let f = self.clone();
            Box::new(move |_, _| Box::new(f))
        }
    }

    fn fast() -> SessionOptions {
        SessionOptions {
            tick: Duration::from_millis(5),
            level_interval: Duration::from_millis(20),
            default_poll: Duration::from_millis(30),
            reconnect_backoff: vec![Duration::from_millis(20); 3],
            ..Default::default()
        }
    }

    fn wait_until(mut cond: impl FnMut() -> bool) -> bool {
        for _ in 0..400 {
            if cond() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn both() -> Vec<SourceSpec> {
        vec![
            SourceSpec::Mic { device_id: None },
            SourceSpec::Loopback { device_id: None },
        ]
    }

    fn start(
        backend: &Arc<FakeBackend>,
        sink: &Arc<MemorySink>,
        frames: &Frames,
        specs: Vec<SourceSpec>,
    ) -> AppResult<CaptureSession> {
        CaptureSession::start(
            backend.clone(),
            sink.clone(),
            frames.factory(),
            specs,
            fast(),
        )
    }

    #[test]
    fn captures_both_sources_with_sequences_timestamps_and_levels() {
        let (backend, sink, frames) = (
            Arc::new(FakeBackend::new()),
            Arc::new(MemorySink::default()),
            Frames::default(),
        );
        let session = start(&backend, &sink, &frames, both()).unwrap();
        assert!(wait_until(|| sink.levels().len() >= 6));
        session.stop();

        assert_eq!(
            backend.shared.active.load(Ordering::SeqCst),
            0,
            "dispositivos liberados"
        );
        assert_eq!(
            sink.statuses(),
            vec![
                SessionStatus::Starting,
                SessionStatus::Running,
                SessionStatus::Stopped
            ]
        );

        let frames = frames.0.lock().unwrap();
        for kind in [AudioSourceKind::LocalMic, AudioSourceKind::RemoteAudio] {
            let f: Vec<&AudioFrame> = frames.iter().filter(|f| f.source == kind).collect();
            assert!(!f.is_empty());
            assert!(
                f.windows(2).all(|w| w[1].sequence == w[0].sequence + 1),
                "secuencia sin huecos"
            );
            assert!(
                f.windows(2).all(|w| w[1].start_ms >= w[0].start_ms),
                "tiempo monótono"
            );
            assert!(
                f.iter()
                    .all(|x| x.sample_rate == 48_000 && !x.discontinuity)
            );
            // Estéreo 0.5 → mono 0.5.
            assert!(
                f.iter()
                    .flat_map(|x| x.samples.iter())
                    .all(|s| (s - 0.5).abs() < 1e-6)
            );
        }
        let levels = sink.levels();
        assert!(levels.iter().any(|l| l.source == AudioSourceKind::LocalMic
            && !l.silent
            && (l.rms_dbfs + 6.02).abs() < 0.1));
        assert!(
            levels
                .iter()
                .all(|l| l.dropped_samples == 0 && l.queue_fill < 0.5)
        );
    }

    #[test]
    fn open_failure_releases_already_opened_sources() {
        let (backend, sink, frames) = (
            Arc::new(FakeBackend::new()),
            Arc::new(MemorySink::default()),
            Frames::default(),
        );
        // El micrófono (1.ª apertura) abre; el proceso (2.ª) falla.
        backend.shared.fail_open_number.store(2, Ordering::SeqCst);
        let specs = vec![
            SourceSpec::Mic { device_id: None },
            SourceSpec::Process { pid: 9 },
        ];
        assert!(start(&backend, &sink, &frames, specs).is_err());
        assert_eq!(backend.shared.opens.load(Ordering::SeqCst), 2);
        assert_eq!(
            backend.shared.active.load(Ordering::SeqCst),
            0,
            "el micrófono ya abierto se libera"
        );
        assert_eq!(
            sink.statuses(),
            vec![SessionStatus::Starting, SessionStatus::Stopped]
        );
    }

    #[test]
    fn pause_releases_devices_and_resume_reopens() {
        let (backend, sink, frames) = (
            Arc::new(FakeBackend::new()),
            Arc::new(MemorySink::default()),
            Frames::default(),
        );
        let session = start(&backend, &sink, &frames, both()).unwrap();
        assert_eq!(backend.shared.active.load(Ordering::SeqCst), 2);
        session.set_paused(true);
        assert!(wait_until(
            || backend.shared.active.load(Ordering::SeqCst) == 0
        ));
        assert!(wait_until(|| sink
            .statuses()
            .contains(&SessionStatus::Paused)));
        session.set_paused(false);
        assert!(wait_until(
            || backend.shared.active.load(Ordering::SeqCst) == 2
        ));
        assert!(wait_until(|| frames
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|f| f.discontinuity)));
        session.stop();
        assert_eq!(backend.shared.active.load(Ordering::SeqCst), 0);
        let st = sink.statuses();
        assert_eq!(
            &st[..4],
            &[
                SessionStatus::Starting,
                SessionStatus::Running,
                SessionStatus::Paused,
                SessionStatus::Running
            ]
        );
    }

    #[test]
    fn device_loss_reconnects() {
        let (backend, sink, frames) = (
            Arc::new(FakeBackend::new()),
            Arc::new(MemorySink::default()),
            Frames::default(),
        );
        let session = start(
            &backend,
            &sink,
            &frames,
            vec![SourceSpec::Loopback { device_id: None }],
        )
        .unwrap();
        backend.shared.fail_next_opens.store(1, Ordering::SeqCst); // el primer reintento falla
        backend.shared.break_epoch.fetch_add(1, Ordering::SeqCst);
        assert!(wait_until(|| sink
            .statuses()
            .contains(&SessionStatus::Reconnecting)));
        assert!(wait_until(|| sink
            .statuses()
            .iter()
            .filter(|s| **s == SessionStatus::Running)
            .count()
            >= 2));
        assert!(!session.is_finished());
        assert!(wait_until(|| frames
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|f| f.discontinuity)));
        session.stop();
        assert_eq!(backend.shared.active.load(Ordering::SeqCst), 0);
        assert_eq!(sink.errors(), 1);
    }

    #[test]
    fn gives_up_after_bounded_retries_and_stops_safely() {
        let (backend, sink, frames) = (
            Arc::new(FakeBackend::new()),
            Arc::new(MemorySink::default()),
            Frames::default(),
        );
        let session = start(
            &backend,
            &sink,
            &frames,
            vec![SourceSpec::Mic { device_id: None }],
        )
        .unwrap();
        backend.shared.fail_next_opens.store(100, Ordering::SeqCst);
        backend.shared.break_epoch.fetch_add(1, Ordering::SeqCst);
        assert!(wait_until(|| session.is_finished()));
        assert_eq!(backend.shared.active.load(Ordering::SeqCst), 0);
        assert_eq!(sink.statuses().last(), Some(&SessionStatus::Stopped));
        assert_eq!(sink.errors(), 2, "aviso de pérdida + aviso de parada");
        // 1 apertura inicial + 3 reintentos.
        assert_eq!(backend.shared.opens.load(Ordering::SeqCst), 4);
        session.stop();
    }

    #[test]
    fn flapping_device_stops_instead_of_looping() {
        // Caso real (fase 2): el micrófono se "recupera" y vuelve a fallar enseguida.
        let (backend, sink, frames) = (
            Arc::new(FakeBackend::new()),
            Arc::new(MemorySink::default()),
            Frames::default(),
        );
        let session = start(
            &backend,
            &sink,
            &frames,
            vec![SourceSpec::Mic { device_id: None }],
        )
        .unwrap();
        backend.shared.flaky.store(true, Ordering::SeqCst);
        assert!(
            wait_until(|| session.is_finished()),
            "debe detenerse, no reconectar en bucle"
        );
        assert_eq!(backend.shared.active.load(Ordering::SeqCst), 0);
        // 1 apertura inicial + 3 recuperaciones (una por cada espera de `fast()`), y nada más.
        assert_eq!(backend.shared.opens.load(Ordering::SeqCst), 4);
        assert_eq!(sink.statuses().last(), Some(&SessionStatus::Stopped));
        session.stop();
    }

    #[test]
    fn reopens_when_default_device_changes() {
        let (backend, sink, frames) = (
            Arc::new(FakeBackend::new()),
            Arc::new(MemorySink::default()),
            Frames::default(),
        );
        let session = start(
            &backend,
            &sink,
            &frames,
            vec![
                SourceSpec::Mic { device_id: None },
                SourceSpec::Process { pid: 7 },
            ],
        )
        .unwrap();
        assert_eq!(backend.shared.opens.load(Ordering::SeqCst), 2);
        *backend.shared.default_input.lock().unwrap() = Some("mic-2".into());
        // Solo se reabre el micrófono (el proceso no sigue al predeterminado).
        assert!(wait_until(
            || backend.shared.opens.load(Ordering::SeqCst) == 3
        ));
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(
            backend.shared.opens.load(Ordering::SeqCst),
            3,
            "no reabre en bucle"
        );
        session.stop();
        assert_eq!(backend.shared.active.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn saturation_is_counted_and_reported_as_discontinuity() {
        let mut backend = FakeBackend::new();
        backend.block = 4_000; // 4 000 muestras cada 10 ms
        let backend = Arc::new(backend);
        let (sink, frames) = (Arc::new(MemorySink::default()), Frames::default());
        let opts = SessionOptions {
            queue_capacity: 1_000,
            ..fast()
        };
        let session = CaptureSession::start(
            backend.clone(),
            sink.clone(),
            frames.factory(),
            vec![SourceSpec::Mic { device_id: None }],
            opts,
        )
        .unwrap();
        assert!(wait_until(|| sink
            .levels()
            .iter()
            .any(|l| l.dropped_samples > 0)));
        session.stop();
        assert!(frames.0.lock().unwrap().iter().any(|f| f.discontinuity));
        assert!(
            frames
                .0
                .lock()
                .unwrap()
                .iter()
                .all(|f| f.samples.len() <= 500),
            "nunca más que la capacidad (mono)"
        );
    }

    /// Cuenta bloques sin guardarlos (sesión larga).
    #[derive(Clone, Default)]
    struct Counter(Arc<Mutex<CounterState>>);
    #[derive(Default)]
    struct CounterState {
        samples: u64,
        last_seq: [Option<u64>; 2],
        gaps: u64,
        discontinuities: u64,
    }
    impl FrameSink for Counter {
        fn push(&mut self, frame: AudioFrame) {
            let mut c = self.0.lock().unwrap();
            c.samples += frame.samples.len() as u64;
            let i = frame.source as usize;
            if c.last_seq[i].is_some_and(|l| frame.sequence != l + 1) {
                c.gaps += 1;
            }
            c.last_seq[i] = Some(frame.sequence);
            c.discontinuities += u64::from(frame.discontinuity);
        }
    }

    /// QA de sesión prolongada (SPEC §9): 60 min de audio de dos fuentes a 60× tiempo real con el
    /// backend simulado (1 min de reloj). Sin pérdidas, colas acotadas y dispositivos liberados.
    /// Opt-in porque tarda un minuto:
    /// `cargo test --manifest-path src-tauri/Cargo.toml --release --lib long_session -- --ignored --nocapture`
    #[test]
    #[ignore = "sesión larga simulada (1 min de reloj)"]
    fn long_session_without_losses() {
        const SPEEDUP: usize = 60;
        let mut backend = FakeBackend::new();
        backend.block *= SPEEDUP;
        let backend = Arc::new(backend);
        let sink = Arc::new(MemorySink::default());
        let counter = Counter::default();
        let c = counter.clone();
        let session = CaptureSession::start(
            backend.clone(),
            sink.clone(),
            Box::new(move |_, _| Box::new(c)),
            both(),
            SessionOptions::default(),
        )
        .unwrap();
        let started = Instant::now();
        std::thread::sleep(Duration::from_secs(60));
        session.stop();
        let wall = started.elapsed();

        assert_eq!(
            backend.shared.active.load(Ordering::SeqCst),
            0,
            "dispositivos liberados"
        );
        let levels = sink.levels();
        let max_fill = levels.iter().map(|l| l.queue_fill).fold(0.0_f32, f32::max);
        let dropped = levels.iter().map(|l| l.dropped_samples).max().unwrap_or(0);
        let c = counter.0.lock().unwrap();
        // Bloques mono a 48 kHz (formato del backend simulado), dos fuentes: minutos por fuente.
        let minutes = c.samples as f64 / 2.0 / 48_000.0 / 60.0;
        println!(
            "reloj {:.1} s · audio {minutes:.1} min por fuente · cola máx {:.1} % · descartes {dropped} · huecos {} · discontinuidades {}",
            wall.as_secs_f64(),
            max_fill * 100.0,
            c.gaps,
            c.discontinuities
        );
        assert!(minutes >= 55.0, "audio procesado: {minutes:.1} min");
        assert_eq!(dropped, 0, "sin descartes");
        assert_eq!(c.gaps, 0, "secuencias sin huecos");
        assert_eq!(c.discontinuities, 0);
        assert!(max_fill < 0.5, "cola acotada: {max_fill}");
    }
}
