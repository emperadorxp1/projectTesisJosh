//! Cola acotada y sin bloqueo (SPSC, `rtrb`) entre el hilo/callback de captura y el trabajador.
//!
//! Política de descarte (SPEC §5.1): si la cola está llena, las muestras **nuevas** se descartan
//! y se contabilizan. La cola nunca crece en memoria. El productor no reserva memoria ni bloquea.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rtrb::{Consumer, Producer, RingBuffer};

/// Contadores compartidos entre productor y consumidor.
#[derive(Debug, Default)]
pub struct QueueStats {
    pub pushed: AtomicU64,
    pub dropped: AtomicU64,
    /// Discontinuidades informadas por el dispositivo (p. ej. `data_discontinuity` de WASAPI).
    pub device_discontinuities: AtomicU64,
}

pub struct SampleProducer {
    inner: Producer<f32>,
    stats: Arc<QueueStats>,
}

pub struct SampleConsumer {
    inner: Consumer<f32>,
    stats: Arc<QueueStats>,
    capacity: usize,
}

/// Crea una cola con capacidad fija de `capacity` muestras.
pub fn sample_queue(capacity: usize) -> (SampleProducer, SampleConsumer) {
    let (p, c) = RingBuffer::new(capacity);
    let stats = Arc::new(QueueStats::default());
    (
        SampleProducer {
            inner: p,
            stats: stats.clone(),
        },
        SampleConsumer {
            inner: c,
            stats,
            capacity,
        },
    )
}

/// Permite marcar discontinuidades desde otro callback (p. ej. el de errores de cpal).
#[derive(Clone)]
pub struct DiscontinuityMarker(Arc<QueueStats>);

impl DiscontinuityMarker {
    pub fn mark(&self) {
        self.0
            .device_discontinuities
            .fetch_add(1, Ordering::Relaxed);
    }
}

impl SampleProducer {
    pub fn discontinuity_marker(&self) -> DiscontinuityMarker {
        DiscontinuityMarker(self.stats.clone())
    }

    /// Inserta todas las muestras que quepan; el resto se descarta.
    /// Apto para llamarse desde un callback de audio.
    pub fn push_slice(&mut self, samples: &[f32]) {
        let n = self.inner.slots().min(samples.len());
        for &s in &samples[..n] {
            // No puede fallar: hay al menos `n` huecos y solo este productor escribe.
            let _ = self.inner.push(s);
        }
        self.stats.pushed.fetch_add(n as u64, Ordering::Relaxed);
        let dropped = samples.len() - n;
        if dropped > 0 {
            self.stats
                .dropped
                .fetch_add(dropped as u64, Ordering::Relaxed);
        }
    }

    pub fn mark_discontinuity(&self) {
        self.stats
            .device_discontinuities
            .fetch_add(1, Ordering::Relaxed);
    }
}

impl SampleConsumer {
    /// Proporción de la cola ocupada ahora mismo (0–1).
    pub fn fill_ratio(&self) -> f32 {
        self.inner.slots() as f32 / self.capacity as f32
    }

    /// Extrae todas las muestras disponibles y las añade a `out`.
    pub fn drain_into(&mut self, out: &mut Vec<f32>) {
        let n = self.inner.slots();
        if let Ok(chunk) = self.inner.read_chunk(n) {
            let (a, b) = chunk.as_slices();
            out.extend_from_slice(a);
            out.extend_from_slice(b);
            chunk.commit_all();
        }
    }

    pub fn dropped(&self) -> u64 {
        self.stats.dropped.load(Ordering::Relaxed)
    }

    pub fn device_discontinuities(&self) -> u64 {
        self.stats.device_discontinuities.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_and_drain() {
        let (mut p, mut c) = sample_queue(8);
        p.push_slice(&[0.1, 0.2, 0.3]);
        assert!((c.fill_ratio() - 3.0 / 8.0).abs() < 1e-6);
        let mut out = Vec::new();
        c.drain_into(&mut out);
        assert_eq!(out, vec![0.1, 0.2, 0.3]);
        assert_eq!(c.fill_ratio(), 0.0);
        assert_eq!(c.dropped(), 0);
    }

    #[test]
    fn overflow_drops_new_samples_and_counts_them() {
        let (mut p, mut c) = sample_queue(4);
        p.push_slice(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let mut out = Vec::new();
        c.drain_into(&mut out);
        assert_eq!(out, vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(c.dropped(), 2);
    }

    #[test]
    fn wraparound_keeps_order() {
        let (mut p, mut c) = sample_queue(4);
        let mut out = Vec::new();
        p.push_slice(&[1.0, 2.0, 3.0]);
        c.drain_into(&mut out);
        p.push_slice(&[4.0, 5.0, 6.0]); // da la vuelta al buffer circular
        c.drain_into(&mut out);
        assert_eq!(out, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    }

    #[test]
    fn capacity_never_grows() {
        let (mut p, mut c) = sample_queue(16);
        for _ in 0..1000 {
            p.push_slice(&[0.0; 10]);
        }
        let mut out = Vec::new();
        c.drain_into(&mut out);
        assert_eq!(out.len(), 16);
        assert_eq!(c.dropped(), 10_000 - 16);
    }

    #[test]
    fn marker_counts_discontinuities() {
        let (p, c) = sample_queue(4);
        let m = p.discontinuity_marker();
        m.clone().mark();
        m.mark();
        assert_eq!(c.device_discontinuities(), 2);
    }

    #[test]
    fn discontinuity_counter() {
        let (p, c) = sample_queue(4);
        p.mark_discontinuity();
        assert_eq!(c.device_discontinuities(), 1);
    }
}
