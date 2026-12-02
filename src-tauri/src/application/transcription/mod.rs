//! Transcripción en tiempo real de la captura: turnos, conexión por fuente y segmentos.

pub mod pipeline;
pub mod segments;

use std::sync::Arc;

use crate::application::capture_session::FrameSinkFactory;
use crate::domain::audio::TranscribeTargets;
use crate::domain::events::{AudioSourceKind, TranscriptionState};
use crate::domain::ports::RealtimeTranscriber;
use pipeline::{NoTranscription, TranscriptionOptions, TranscriptionSink, publish_status};

/// Qué fuentes se transcriben y, para las demás, por qué no.
#[derive(Debug, Clone, PartialEq)]
pub struct TranscriptionPlan {
    pub transcribe: Vec<AudioSourceKind>,
    pub skipped: Vec<(AudioSourceKind, TranscriptionState, String)>,
}

/// Decide la transcripción de una captura. Con el modo demo activo no se llama a ningún
/// servicio de pago (AGENTS.md, regla 9); sin clave, la IA no está disponible y la captura sigue.
pub fn plan(
    captured: &[AudioSourceKind],
    targets: TranscribeTargets,
    demo_mode: bool,
    has_key: bool,
) -> TranscriptionPlan {
    let mut out = TranscriptionPlan {
        transcribe: Vec::new(),
        skipped: Vec::new(),
    };
    for &kind in captured {
        let skip = |state, msg: &str| (kind, state, msg.to_string());
        if !targets.includes(kind) {
            out.skipped.push(skip(
                TranscriptionState::Disabled,
                "Transcripción desactivada para esta fuente.",
            ));
        } else if demo_mode {
            out.skipped.push(skip(
                TranscriptionState::Disabled,
                "Modo demo activo: desactívalo en Ajustes para transcribir con OpenAI.",
            ));
        } else if !has_key {
            out.skipped.push(skip(
                TranscriptionState::Unavailable,
                "Falta la clave de OpenAI: guárdala en Ajustes.",
            ));
        } else {
            out.transcribe.push(kind);
        }
    }
    out
}

/// Factoría para `CaptureSession`: anuncia las fuentes que no se transcriben y lanza el
/// pipeline para las demás. `connector` solo se usa si hay algo que transcribir.
pub fn sink_factory(
    targets: TranscribeTargets,
    demo_mode: bool,
    connector: Option<Arc<dyn RealtimeTranscriber>>,
    opts: TranscriptionOptions,
) -> FrameSinkFactory {
    Box::new(move |publisher, captured| {
        let p = plan(captured, targets, demo_mode, connector.is_some());
        for (kind, state, msg) in p.skipped {
            publish_status(&publisher, kind, state, Some(msg));
        }
        match connector {
            Some(c) if !p.transcribe.is_empty() => {
                Box::new(TranscriptionSink::start(publisher, c, &p.transcribe, opts))
            }
            _ => Box::new(NoTranscription),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use AudioSourceKind::{LocalMic, RemoteAudio};

    const BOTH: [AudioSourceKind; 2] = [LocalMic, RemoteAudio];

    #[test]
    fn transcribes_captured_sources_with_key_outside_demo() {
        let p = plan(&BOTH, TranscribeTargets::default(), false, true);
        assert_eq!(p.transcribe, BOTH.to_vec());
        assert!(p.skipped.is_empty());
    }

    #[test]
    fn demo_mode_never_calls_the_provider() {
        let p = plan(&BOTH, TranscribeTargets::default(), true, true);
        assert!(p.transcribe.is_empty());
        assert!(
            p.skipped
                .iter()
                .all(|s| s.1 == TranscriptionState::Disabled)
        );
    }

    #[test]
    fn missing_key_means_unavailable() {
        let p = plan(&[RemoteAudio], TranscribeTargets::default(), false, false);
        assert_eq!(p.skipped[0].1, TranscriptionState::Unavailable);
    }

    #[test]
    fn per_source_switch() {
        let targets = TranscribeTargets {
            mic: false,
            remote: true,
        };
        let p = plan(&BOTH, targets, false, true);
        assert_eq!(p.transcribe, vec![RemoteAudio]);
        assert_eq!(p.skipped[0].0, LocalMic);
    }
}
