//! Remuestreo mono por bloques con `rubato` (sinc con filtro antialiasing, D-019).
//!
//! Acepta bloques de cualquier tamaño: acumula la entrada y procesa trozos fijos.
//! Los buffers se reservan al crearlo; `process` no reserva memoria salvo al crecer `out`.

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Async, FixedAsync, Indexing, Resampler, SincInterpolationParameters, WindowFunction};

use crate::error::{AppError, AppResult};

const CHUNK: usize = 1024;

pub struct StreamResampler {
    inner: Option<Async<f32>>,
    pending: Vec<f32>,
    scratch: Vec<f32>,
    in_rate: u32,
    out_rate: u32,
}

impl StreamResampler {
    pub fn new(in_rate: u32, out_rate: u32) -> AppResult<Self> {
        if in_rate == 0 || out_rate == 0 {
            return Err(AppError::Validation(
                "frecuencia de muestreo inválida".into(),
            ));
        }
        let inner = if in_rate == out_rate {
            None
        } else {
            let params = SincInterpolationParameters::new(128, WindowFunction::BlackmanHarris2);
            let r = Async::<f32>::new_sinc(
                out_rate as f64 / in_rate as f64,
                1.0,
                &params,
                CHUNK,
                1,
                FixedAsync::Input,
            )
            .map_err(|e| AppError::Internal(format!("no se pudo crear el remuestreador: {e}")))?;
            Some(r)
        };
        let scratch = vec![0.0; inner.as_ref().map_or(0, |r| r.output_frames_max())];
        Ok(Self {
            inner,
            pending: Vec::with_capacity(CHUNK * 4),
            scratch,
            in_rate,
            out_rate,
        })
    }

    pub fn in_rate(&self) -> u32 {
        self.in_rate
    }

    pub fn out_rate(&self) -> u32 {
        self.out_rate
    }

    /// Remuestrea `input` y añade el resultado a `out`. Puede retener hasta un bloque de entrada.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) -> AppResult<()> {
        let Some(r) = self.inner.as_mut() else {
            out.extend_from_slice(input);
            return Ok(());
        };
        self.pending.extend_from_slice(input);
        let indexing = Indexing::new();
        let mut start = 0;
        loop {
            let need = r.input_frames_next();
            if self.pending.len() - start < need {
                break;
            }
            let inp = InterleavedSlice::new(&self.pending[start..start + need], 1, need)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            let cap = self.scratch.len();
            let mut outp = InterleavedSlice::new_mut(&mut self.scratch, 1, cap)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            let (read, written) = r
                .process_into_buffer(&inp, &mut outp, Some(&indexing))
                .map_err(|e| AppError::Internal(format!("remuestreo fallido: {e}")))?;
            out.extend_from_slice(&self.scratch[..written]);
            start += read;
        }
        self.pending.drain(..start);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freq: f32, rate: u32, secs: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    fn run(r: &mut StreamResampler, input: &[f32], block: usize) -> Vec<f32> {
        let mut out = Vec::new();
        for c in input.chunks(block) {
            r.process(c, &mut out).unwrap();
        }
        out
    }

    #[test]
    fn same_rate_is_passthrough() {
        let mut r = StreamResampler::new(24_000, 24_000).unwrap();
        let mut out = Vec::new();
        r.process(&[0.1, 0.2], &mut out).unwrap();
        assert_eq!(out, vec![0.1, 0.2]);
    }

    #[test]
    fn output_length_matches_ratio() {
        for in_rate in [48_000, 44_100] {
            let mut r = StreamResampler::new(in_rate, 24_000).unwrap();
            let out = run(&mut r, &vec![0.0; in_rate as usize * 2], 441);
            // Puede retener hasta un bloque de entrada y tiene retardo de filtro.
            let expected = 48_000.0;
            assert!(
                (out.len() as f64 - expected).abs() < 1500.0,
                "{in_rate}: {}",
                out.len()
            );
        }
    }

    #[test]
    fn keeps_in_band_tone_level() {
        let mut r = StreamResampler::new(48_000, 24_000).unwrap();
        let out = run(&mut r, &tone(1_000.0, 48_000, 1.0), 480);
        let steady = &out[2_000..out.len() - 2_000];
        let rms = crate::audio::level::rms(steady);
        assert!(
            (rms - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 0.02,
            "rms {rms}"
        );
    }

    #[test]
    fn filters_tone_above_new_nyquist() {
        // 15 kHz no cabe en 24 kHz (Nyquist 12 kHz): un remuestreador lineal lo pliega a 9 kHz.
        let mut r = StreamResampler::new(48_000, 24_000).unwrap();
        let out = run(&mut r, &tone(15_000.0, 48_000, 1.0), 480);
        let rms = crate::audio::level::rms(&out[2_000..out.len() - 2_000]);
        assert!(rms < 0.01, "aliasing no filtrado: rms {rms}");
    }

    #[test]
    fn rejects_zero_rate() {
        assert!(StreamResampler::new(0, 24_000).is_err());
    }
}
