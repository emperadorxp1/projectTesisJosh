//! Medición de nivel de señal (RMS, pico y dBFS) por ventanas.

/// Nivel mínimo reportado, para evitar `-inf` con silencio digital.
pub const MIN_DBFS: f32 = -120.0;

/// Raíz cuadrática media de un bloque de muestras normalizadas en [-1, 1].
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum / samples.len() as f64).sqrt() as f32
}

/// Convierte un valor RMS lineal a dBFS (0 dBFS = escala completa).
pub fn to_dbfs(rms: f32) -> f32 {
    if rms <= 0.0 {
        return MIN_DBFS;
    }
    (20.0 * rms.log10()).max(MIN_DBFS)
}

/// Acumula muestras de una fuente y calcula el nivel de la ventana actual.
#[derive(Debug, Default)]
pub struct LevelMeter {
    sum_sq: f64,
    count: u64,
    peak: f32,
    total_samples: u64,
}

impl LevelMeter {
    pub fn push(&mut self, samples: &[f32]) {
        for &s in samples {
            self.sum_sq += (s as f64) * (s as f64);
            self.peak = self.peak.max(s.abs());
        }
        self.count += samples.len() as u64;
        self.total_samples += samples.len() as u64;
    }

    /// Devuelve (rms, pico) de la ventana y la reinicia. `None` si no hubo muestras.
    pub fn take_window(&mut self) -> Option<(f32, f32)> {
        if self.count == 0 {
            return None;
        }
        let rms = (self.sum_sq / self.count as f64).sqrt() as f32;
        let peak = self.peak;
        self.sum_sq = 0.0;
        self.count = 0;
        self.peak = 0.0;
        Some((rms, peak))
    }

    pub fn total_samples(&self) -> u64 {
        self.total_samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rms_of_empty_is_zero() {
        assert_eq!(rms(&[]), 0.0);
    }

    #[test]
    fn rms_of_constant_signal() {
        assert!((rms(&[0.5; 100]) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn rms_of_full_scale_sine_is_inverse_sqrt2() {
        let sine: Vec<f32> = (0..48_000)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin())
            .collect();
        assert!((rms(&sine) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3);
    }

    #[test]
    fn dbfs_values() {
        assert!((to_dbfs(1.0) - 0.0).abs() < 1e-6);
        assert!((to_dbfs(0.5) - (-6.0206)).abs() < 1e-3);
        assert_eq!(to_dbfs(0.0), MIN_DBFS);
        assert_eq!(to_dbfs(1e-12), MIN_DBFS);
    }

    #[test]
    fn meter_windows_reset() {
        let mut m = LevelMeter::default();
        assert!(m.take_window().is_none());
        m.push(&[0.5, -0.5]);
        let (r, p) = m.take_window().unwrap();
        assert!((r - 0.5).abs() < 1e-6);
        assert!((p - 0.5).abs() < 1e-6);
        assert!(m.take_window().is_none());
        assert_eq!(m.total_samples(), 2);
    }
}
