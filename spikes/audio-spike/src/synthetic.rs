//! Fuente sintética para probar el flujo sin hardware.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::StreamFormat;
use crate::queue::SampleProducer;

/// Genera un patrón de tono (440 Hz, amplitud `amp`) alternando 1 s de tono y 1 s de silencio,
/// en tiempo real (bloques de 10 ms), hasta que se active `stop`.
pub fn start_tone(
    sample_rate: u32,
    channels: u16,
    amp: f32,
    mut producer: SampleProducer,
    stop: Arc<AtomicBool>,
) -> (JoinHandle<()>, StreamFormat) {
    let format = StreamFormat {
        sample_rate,
        channels,
        description: format!("sintético 440 Hz amp {amp} ({sample_rate} Hz, {channels} canales)"),
    };
    let handle = std::thread::spawn(move || {
        let block_frames = (sample_rate / 100) as usize;
        let mut block = vec![0f32; block_frames * channels as usize];
        let start = Instant::now();
        let mut frame: u64 = 0;
        while !stop.load(Ordering::Relaxed) {
            fill_block(&mut block, frame, sample_rate, channels, amp);
            producer.push_slice(&block);
            frame += block_frames as u64;
            // Ritmo de tiempo real con reloj monotónico (sin acumular deriva).
            let due = Duration::from_secs_f64(frame as f64 / sample_rate as f64);
            if let Some(wait) = due.checked_sub(start.elapsed()) {
                std::thread::sleep(wait);
            }
        }
    });
    (handle, format)
}

/// Rellena un bloque intercalado empezando en el frame absoluto `first_frame`.
pub fn fill_block(block: &mut [f32], first_frame: u64, sample_rate: u32, channels: u16, amp: f32) {
    let ch = channels as usize;
    for (i, frame) in block.chunks_exact_mut(ch).enumerate() {
        let n = first_frame + i as u64;
        let on = (n / sample_rate as u64).is_multiple_of(2);
        let v = if on {
            amp * (2.0 * std::f32::consts::PI * 440.0 * n as f32 / sample_rate as f32).sin()
        } else {
            0.0
        };
        frame.fill(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_second_is_tone_second_is_silence() {
        let sr = 1000;
        let mut tone = vec![0f32; 1000 * 2];
        fill_block(&mut tone, 0, sr, 2, 0.5);
        assert!(crate::level::rms(&tone) > 0.3);
        let mut silence = vec![0f32; 1000 * 2];
        fill_block(&mut silence, 1000, sr, 2, 0.5);
        assert_eq!(crate::level::rms(&silence), 0.0);
    }
}
