//! Detección de silencio por fuente con histéresis temporal.

/// Silencio cuando el RMS de cada ventana queda por debajo de `threshold_dbfs` durante `hold_ms`.
#[derive(Debug)]
pub struct SilenceDetector {
    threshold_dbfs: f32,
    hold_ms: u64,
    quiet_ms: u64,
}

impl SilenceDetector {
    pub fn new(threshold_dbfs: f32, hold_ms: u64) -> Self {
        // Empieza en silencio: hasta oír algo no hay voz.
        Self {
            threshold_dbfs,
            hold_ms,
            quiet_ms: hold_ms,
        }
    }

    /// Actualiza con el nivel de una ventana de `window_ms` y devuelve si la fuente está en silencio.
    pub fn update(&mut self, rms_dbfs: f32, window_ms: u64) -> bool {
        if rms_dbfs >= self.threshold_dbfs {
            self.quiet_ms = 0;
        } else {
            self.quiet_ms = self.quiet_ms.saturating_add(window_ms);
        }
        self.is_silent()
    }

    pub fn is_silent(&self) -> bool {
        self.quiet_ms >= self.hold_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_silent_and_reacts_to_signal_immediately() {
        let mut d = SilenceDetector::new(-50.0, 500);
        assert!(d.is_silent());
        assert!(!d.update(-30.0, 100));
    }

    #[test]
    fn needs_hold_time_to_become_silent() {
        let mut d = SilenceDetector::new(-50.0, 500);
        d.update(-30.0, 100);
        for _ in 0..4 {
            assert!(!d.update(-70.0, 100));
        }
        assert!(d.update(-70.0, 100));
    }
}
