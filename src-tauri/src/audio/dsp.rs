//! Conversión de formatos PCM: bytes f32 LE → f32 y mezcla a mono.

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

/// Mezcla audio entrelazado de `channels` canales a mono (media) y lo añade a `out`.
/// Ignora una trama incompleta al final.
pub fn downmix_into(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    if channels <= 1 {
        out.extend_from_slice(interleaved);
        return;
    }
    let inv = 1.0 / channels as f32;
    out.extend(
        interleaved
            .chunks_exact(channels)
            .map(|frame| frame.iter().sum::<f32>() * inv),
    );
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
    fn downmix_stereo_and_8ch() {
        let mut out = Vec::new();
        downmix_into(&[1.0, 0.0, 0.5, 0.5], 2, &mut out);
        assert_eq!(out, vec![0.5, 0.5]);
        out.clear();
        downmix_into(&[0.8; 16], 8, &mut out);
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|s| (s - 0.8).abs() < 1e-6));
    }

    #[test]
    fn downmix_mono_is_identity_and_ignores_partial_frame() {
        let mut out = Vec::new();
        downmix_into(&[0.1, 0.2], 1, &mut out);
        assert_eq!(out, vec![0.1, 0.2]);
        out.clear();
        downmix_into(&[0.2, 0.4, 0.9], 2, &mut out);
        assert_eq!(out.len(), 1);
    }
}
