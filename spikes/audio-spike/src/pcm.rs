//! Conversión de formatos PCM.
//!
//! El formato final que pida el proveedor de transcripción aún no está decidido (D-008).
//! Aquí solo se cubre lo común: bytes f32 LE → f32, mezcla a mono y f32 → i16.
//! El remuestreo (p. ej. con `rubato`) se añadirá cuando se conozca la frecuencia requerida.

/// Interpreta bytes little-endian como muestras f32. Ignora bytes sobrantes al final.
pub fn f32le_bytes_to_f32(bytes: &[u8], out: &mut Vec<f32>) {
    out.extend(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b)),
    );
}

/// Mezcla audio intercalado de `channels` canales a mono promediando cada frame.
pub fn downmix_to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// Convierte f32 en [-1, 1] a PCM de 16 bits con saturación.
pub fn f32_to_i16(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|&s| (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_roundtrip() {
        let src = [0.25f32, -1.0, 0.0];
        let bytes: Vec<u8> = src.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut out = Vec::new();
        f32le_bytes_to_f32(&bytes, &mut out);
        assert_eq!(out, src);
    }

    #[test]
    fn bytes_ignores_partial_sample() {
        let mut out = Vec::new();
        f32le_bytes_to_f32(&[0, 0, 128, 63, 1, 2], &mut out);
        assert_eq!(out, vec![1.0]);
    }

    #[test]
    fn downmix_stereo() {
        assert_eq!(downmix_to_mono(&[1.0, 0.0, 0.5, 0.5], 2), vec![0.5, 0.5]);
    }

    #[test]
    fn downmix_mono_is_identity() {
        assert_eq!(downmix_to_mono(&[0.1, 0.2], 1), vec![0.1, 0.2]);
    }

    #[test]
    fn i16_conversion_saturates() {
        assert_eq!(
            f32_to_i16(&[0.0, 1.0, -1.0, 2.0, -2.0]),
            vec![0, 32767, -32767, 32767, -32767]
        );
    }
}
