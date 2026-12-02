//! Integración sin hardware: fuente sintética → cola acotada → medidor → transcriptor simulado.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use audio_spike::pipeline::SourceMonitor;
use audio_spike::queue::sample_queue;
use audio_spike::synthetic::start_tone;
use audio_spike::transcriber::{MockTranscriber, TranscriptEvent};

#[test]
fn synthetic_tone_flows_through_pipeline() {
    let stop = Arc::new(AtomicBool::new(false));
    let (p, c) = sample_queue(48_000 * 2 * 2);
    let (handle, format) = start_tone(48_000, 2, 0.5, p, stop.clone());
    let mut mon = SourceMonitor::new(
        "synthetic",
        format,
        c,
        Some(Box::new(MockTranscriber::new(0.02, 400))),
    );

    let mut ticks = Vec::new();
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(250));
        ticks.push(mon.tick());
    }
    stop.store(true, Ordering::Relaxed);
    handle.join().unwrap();

    let summary = mon.summary(Duration::from_millis(2500));
    // Sinusoide de amplitud 0.5 ≈ -9 dBFS RMS.
    assert!(
        (summary.max_rms_dbfs - (-9.03)).abs() < 0.5,
        "RMS máx = {}",
        summary.max_rms_dbfs
    );
    assert_eq!(summary.dropped, 0);
    // El audio recibido sigue al reloj (fuente en tiempo real), con margen de 20 %.
    assert!(
        summary.audio_secs > 2.0 && summary.audio_secs < 3.0,
        "audio = {} s",
        summary.audio_secs
    );

    let events: Vec<TranscriptEvent> = ticks.into_iter().flat_map(|t| t.events).collect();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, TranscriptEvent::Partial { .. }))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, TranscriptEvent::Final { .. }))
    );
}
