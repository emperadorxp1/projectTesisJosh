//! Remuestreo lineal con estado entre bloques.
//!
//! Suficiente para voz en el spike (sin filtro anti-aliasing). La app usará un remuestreador
//! de calidad (p. ej. `rubato`) en la fase 2.

pub struct LinearResampler {
    in_rate: u32,
    out_rate: u32,
    /// Posición de la siguiente muestra de salida en el búfer virtual [prev, input...].
    t: f64,
    prev: f32,
}

impl LinearResampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        Self {
            in_rate,
            out_rate,
            t: 1.0,
            prev: 0.0,
        }
    }

    pub fn in_rate(&self) -> u32 {
        self.in_rate
    }

    /// Remuestrea `input` (mono) y añade el resultado a `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.in_rate == self.out_rate {
            out.extend_from_slice(input);
            return;
        }
        let n = input.len();
        if n == 0 {
            return;
        }
        let step = self.in_rate as f64 / self.out_rate as f64;
        let prev = self.prev;
        let get = |i: usize| if i == 0 { prev } else { input[i - 1] };
        while self.t + 1.0 <= n as f64 {
            let i = self.t.floor() as usize;
            let f = (self.t - i as f64) as f32;
            out.push(get(i) * (1.0 - f) + get(i + 1) * f);
            self.t += step;
        }
        self.t -= n as f64;
        self.prev = input[n - 1];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_rate_is_passthrough() {
        let mut r = LinearResampler::new(24_000, 24_000);
        let mut out = Vec::new();
        r.process(&[0.1, 0.2], &mut out);
        assert_eq!(out, vec![0.1, 0.2]);
    }

    #[test]
    fn halves_length_48k_to_24k() {
        let mut r = LinearResampler::new(48_000, 24_000);
        let mut out = Vec::new();
        r.process(&vec![0.5; 4800], &mut out);
        assert!((out.len() as i64 - 2400).abs() <= 1, "len {}", out.len());
        assert!(out.iter().all(|&s| (s - 0.5).abs() < 1e-6));
    }

    #[test]
    fn ratio_44100_to_24000() {
        let mut r = LinearResampler::new(44_100, 24_000);
        let mut out = Vec::new();
        for _ in 0..10 {
            r.process(&vec![0.0; 4410], &mut out);
        }
        assert!((out.len() as i64 - 24_000).abs() <= 2, "len {}", out.len());
    }

    #[test]
    fn chunking_does_not_change_result() {
        let input: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.05).sin()).collect();
        let mut whole = Vec::new();
        LinearResampler::new(48_000, 24_000).process(&input, &mut whole);
        let mut chunked = Vec::new();
        let mut r = LinearResampler::new(48_000, 24_000);
        for c in input.chunks(37) {
            r.process(c, &mut chunked);
        }
        assert_eq!(whole.len(), chunked.len());
        for (a, b) in whole.iter().zip(&chunked) {
            assert!((a - b).abs() < 1e-5);
        }
    }
}
