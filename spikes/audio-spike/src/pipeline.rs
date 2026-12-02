//! Consumidor de una fuente: vacía la cola, mide nivel y alimenta el transcriptor.

use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::StreamFormat;
use crate::level::{LevelMeter, MIN_DBFS, to_dbfs};
use crate::pcm::{downmix_to_mono, f32_to_i16};
use crate::queue::SampleConsumer;
use crate::transcriber::{Transcriber, TranscriptEvent};

/// Lectura de un intervalo.
#[derive(Debug, Clone)]
pub struct Tick {
    pub rms_dbfs: f32,
    pub peak_dbfs: f32,
    pub events: Vec<TranscriptEvent>,
}

pub struct SourceMonitor {
    pub name: &'static str,
    pub format: StreamFormat,
    consumer: SampleConsumer,
    meter: LevelMeter,
    buf: Vec<f32>,
    max_rms_dbfs: f32,
    transcriber: Option<Box<dyn Transcriber>>,
}

/// Resumen de una fuente al final de la captura.
#[derive(Debug, Clone)]
pub struct Summary {
    pub name: &'static str,
    pub description: String,
    pub samples: u64,
    pub audio_secs: f64,
    pub wall_secs: f64,
    pub dropped: u64,
    pub discontinuities: u64,
    pub max_rms_dbfs: f32,
}

impl SourceMonitor {
    pub fn new(
        name: &'static str,
        format: StreamFormat,
        consumer: SampleConsumer,
        transcriber: Option<Box<dyn Transcriber>>,
    ) -> Self {
        Self {
            name,
            format,
            consumer,
            meter: LevelMeter::default(),
            buf: Vec::new(),
            max_rms_dbfs: MIN_DBFS,
            transcriber,
        }
    }

    /// Procesa lo acumulado desde la última llamada.
    pub fn tick(&mut self) -> Tick {
        self.buf.clear();
        self.consumer.drain_into(&mut self.buf);
        self.meter.push(&self.buf);

        let mut events = Vec::new();
        if let Some(t) = self.transcriber.as_mut() {
            let mono = downmix_to_mono(&self.buf, self.format.channels as usize);
            t.send_audio(&f32_to_i16(&mono), self.format.sample_rate);
            events = t.poll_events();
        }

        let (rms, peak) = self.meter.take_window().unwrap_or((0.0, 0.0));
        let rms_dbfs = to_dbfs(rms);
        self.max_rms_dbfs = self.max_rms_dbfs.max(rms_dbfs);
        Tick {
            rms_dbfs,
            peak_dbfs: to_dbfs(peak),
            events,
        }
    }

    /// Cierra el turno abierto del transcriptor, si lo hay.
    pub fn finish(&mut self) {
        if let Some(t) = self.transcriber.as_mut() {
            t.finish();
        }
    }

    /// Eventos de transcripción pendientes, sin procesar audio.
    pub fn poll_events(&mut self) -> Vec<TranscriptEvent> {
        self.transcriber
            .as_mut()
            .map(|t| t.poll_events())
            .unwrap_or_default()
    }

    pub fn summary(&self, wall: Duration) -> Summary {
        let samples = self.meter.total_samples();
        let per_sec = self.format.sample_rate as f64 * self.format.channels.max(1) as f64;
        Summary {
            name: self.name,
            description: self.format.description.clone(),
            samples,
            audio_secs: samples as f64 / per_sec,
            wall_secs: wall.as_secs_f64(),
            dropped: self.consumer.stats.dropped.load(Ordering::Relaxed),
            discontinuities: self.consumer.stats.discontinuities.load(Ordering::Relaxed),
            max_rms_dbfs: self.max_rms_dbfs,
        }
    }
}

/// Representación de un medidor en texto: `[#####.....]`.
pub fn bar(dbfs: f32, width: usize) -> String {
    let filled =
        (((dbfs - MIN_DBFS.max(-60.0)) / 60.0).clamp(0.0, 1.0) * width as f32).round() as usize;
    format!("[{}{}]", "#".repeat(filled), ".".repeat(width - filled))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_bounds() {
        assert_eq!(bar(0.0, 10), "[##########]");
        assert_eq!(bar(-60.0, 10), "[..........]");
        assert_eq!(bar(-120.0, 4), "[....]");
        assert_eq!(bar(-30.0, 10), "[#####.....]");
    }
}
