//! Cola acotada y sin bloqueo entre el hilo/callback de captura y el consumidor.
//!
//! Política de descarte: si la cola está llena, las muestras nuevas se descartan
//! y se contabilizan. La cola nunca crece en memoria.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rtrb::{Consumer, Producer, RingBuffer};

/// Contadores compartidos entre productor y consumidor.
#[derive(Debug, Default)]
pub struct QueueStats {
    pub pushed: AtomicU64,
    pub dropped: AtomicU64,
    pub discontinuities: AtomicU64,
}

pub struct SampleProducer {
    inner: Producer<f32>,
    stats: Arc<QueueStats>,
}

pub struct SampleConsumer {
    inner: Consumer<f32>,
    pub stats: Arc<QueueStats>,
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
        SampleConsumer { inner: c, stats },
    )
}

impl SampleProducer {
    /// Inserta todas las muestras que quepan; el resto se descarta. Sin reservas de memoria:
    /// apto para llamarse desde un callback de audio.
    pub fn push_slice(&mut self, samples: &[f32]) {
        let free = self.inner.slots();
        let n = free.min(samples.len());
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

    /// Registra una discontinuidad informada por el dispositivo.
    pub fn mark_discontinuity(&self) {
        self.stats.discontinuities.fetch_add(1, Ordering::Relaxed);
    }
}

impl SampleConsumer {
    /// Extrae todas las muestras disponibles y las añade a `out`.
    pub fn drain_into(&mut self, out: &mut Vec<f32>) {
        while let Ok(s) = self.inner.pop() {
            out.push(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_and_drain() {
        let (mut p, mut c) = sample_queue(8);
        p.push_slice(&[0.1, 0.2, 0.3]);
        let mut out = Vec::new();
        c.drain_into(&mut out);
        assert_eq!(out, vec![0.1, 0.2, 0.3]);
        assert_eq!(c.stats.pushed.load(Ordering::Relaxed), 3);
        assert_eq!(c.stats.dropped.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn overflow_drops_new_samples_and_counts_them() {
        let (mut p, mut c) = sample_queue(4);
        p.push_slice(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let mut out = Vec::new();
        c.drain_into(&mut out);
        assert_eq!(out, vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(c.stats.dropped.load(Ordering::Relaxed), 2);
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
        assert_eq!(c.stats.dropped.load(Ordering::Relaxed), 10_000 - 16);
    }

    #[test]
    fn discontinuity_counter() {
        let (p, c) = sample_queue(4);
        p.mark_discontinuity();
        assert_eq!(c.stats.discontinuities.load(Ordering::Relaxed), 1);
    }
}
