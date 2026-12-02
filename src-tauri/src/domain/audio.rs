//! Entidades de captura de audio (SPEC §5.1) y configuración validada de una sesión.

use serde::{Deserialize, Serialize};

use crate::domain::events::AudioSourceKind;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceInfo {
    /// Identificador estable del sistema (no un índice: los índices cambian al conectar dispositivos).
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct AudioDevices {
    /// Micrófonos.
    pub inputs: Vec<DeviceInfo>,
    /// Salidas (se capturan por loopback).
    pub outputs: Vec<DeviceInfo>,
}

/// Aplicación con una sesión de audio, para capturar solo su sonido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AudioApp {
    /// PID del proceso raíz de la app (la captura incluye su árbol de procesos).
    pub pid: u32,
    pub name: String,
    /// Reproduciendo audio ahora mismo.
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MicTarget {
    /// `None` = micrófono predeterminado del sistema.
    pub device_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemoteTarget {
    /// Todo lo que suena en una salida (`None` = salida predeterminada). Incluye notificaciones.
    System { device_id: Option<String> },
    /// Solo el audio de una app y sus procesos hijos.
    Process { pid: u32 },
}

/// Configuración de `start_session`. El consentimiento es obligatorio (AGENTS.md, SPEC §5.1).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct CaptureConfig {
    pub mic: Option<MicTarget>,
    pub remote: Option<RemoteTarget>,
    pub consent: bool,
    /// Qué fuentes se transcriben (por defecto, todas las capturadas).
    #[serde(default)]
    pub transcribe: TranscribeTargets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct TranscribeTargets {
    pub mic: bool,
    pub remote: bool,
}

impl Default for TranscribeTargets {
    fn default() -> Self {
        Self {
            mic: true,
            remote: true,
        }
    }
}

impl TranscribeTargets {
    pub fn includes(&self, kind: AudioSourceKind) -> bool {
        match kind {
            AudioSourceKind::LocalMic => self.mic,
            AudioSourceKind::RemoteAudio => self.remote,
        }
    }
}

/// Qué abrir en el backend de audio, ya resuelto por fuente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSpec {
    Mic { device_id: Option<String> },
    Loopback { device_id: Option<String> },
    Process { pid: u32 },
}

impl SourceSpec {
    pub fn kind(&self) -> AudioSourceKind {
        match self {
            SourceSpec::Mic { .. } => AudioSourceKind::LocalMic,
            SourceSpec::Loopback { .. } | SourceSpec::Process { .. } => {
                AudioSourceKind::RemoteAudio
            }
        }
    }

    /// Sigue al dispositivo predeterminado: si cambia, hay que reabrir la captura.
    pub fn follows_default(&self) -> bool {
        matches!(
            self,
            SourceSpec::Mic { device_id: None } | SourceSpec::Loopback { device_id: None }
        )
    }
}

impl CaptureConfig {
    /// Valida la configuración y la traduce a las fuentes a abrir.
    pub fn sources(&self) -> AppResult<Vec<SourceSpec>> {
        if !self.consent {
            return Err(AppError::Validation(
                "confirma que tienes permiso para capturar este audio".into(),
            ));
        }
        let mut out = Vec::new();
        if let Some(m) = &self.mic {
            out.push(SourceSpec::Mic {
                device_id: m.device_id.clone(),
            });
        }
        match &self.remote {
            Some(RemoteTarget::System { device_id }) => out.push(SourceSpec::Loopback {
                device_id: device_id.clone(),
            }),
            Some(RemoteTarget::Process { pid }) if *pid == 0 => {
                return Err(AppError::Validation("proceso inválido".into()));
            }
            Some(RemoteTarget::Process { pid }) => out.push(SourceSpec::Process { pid: *pid }),
            None => {}
        }
        if out.is_empty() {
            return Err(AppError::Validation(
                "elige al menos una fuente de audio".into(),
            ));
        }
        Ok(out)
    }
}

/// Formato nativo de una fuente abierta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamFormat {
    pub sample_rate: u32,
    pub channels: u16,
    /// Descripción legible (dispositivo y formato); sin datos sensibles.
    pub description: String,
}

/// Bloque de audio mono de una fuente, ya convertido, con marca de tiempo y secuencia.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioFrame {
    pub source: AudioSourceKind,
    /// Secuencia por fuente, sin huecos.
    pub sequence: u64,
    /// Inicio del bloque en ms desde el inicio de la sesión.
    pub start_ms: u64,
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    /// Hubo pérdida de audio justo antes de este bloque (descarte, fallo del dispositivo o reconexión).
    pub discontinuity: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(mic: bool, remote: Option<RemoteTarget>, consent: bool) -> CaptureConfig {
        CaptureConfig {
            mic: mic.then_some(MicTarget { device_id: None }),
            remote,
            consent,
            transcribe: Default::default(),
        }
    }

    #[test]
    fn requires_consent() {
        assert!(matches!(
            cfg(true, None, false).sources(),
            Err(AppError::Validation(_))
        ));
    }

    #[test]
    fn requires_a_source() {
        assert!(cfg(false, None, true).sources().is_err());
    }

    #[test]
    fn maps_targets_to_sources() {
        let s = cfg(true, Some(RemoteTarget::Process { pid: 42 }), true)
            .sources()
            .unwrap();
        assert_eq!(
            s,
            vec![
                SourceSpec::Mic { device_id: None },
                SourceSpec::Process { pid: 42 }
            ]
        );
        assert_eq!(s[0].kind(), AudioSourceKind::LocalMic);
        assert_eq!(s[1].kind(), AudioSourceKind::RemoteAudio);
        assert!(s[0].follows_default() && !s[1].follows_default());
        assert!(
            cfg(false, Some(RemoteTarget::Process { pid: 0 }), true)
                .sources()
                .is_err()
        );
    }

    #[test]
    fn deserializes_frontend_shape() {
        let c: CaptureConfig = serde_json::from_value(serde_json::json!({
            "mic": { "device_id": "{0.0.1}.{abc}" },
            "remote": { "kind": "system", "device_id": null },
            "consent": true
        }))
        .unwrap();
        assert_eq!(
            c.sources().unwrap(),
            vec![
                SourceSpec::Mic {
                    device_id: Some("{0.0.1}.{abc}".into())
                },
                SourceSpec::Loopback { device_id: None }
            ]
        );
    }
}
