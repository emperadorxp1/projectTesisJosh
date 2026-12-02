//! Spike de la fase 0: validar captura de audio (WASAPI loopback + micrófono cpal),
//! medición de nivel y flujo hacia un transcriptor (simulado hasta tener proveedor).
//!
//! Código desechable: valida decisiones técnicas, no es la arquitectura de la app.

pub mod level;
pub mod openai;
pub mod pcm;
pub mod pipeline;
pub mod queue;
pub mod resample;
pub mod secrets;
pub mod synthetic;
pub mod transcriber;
pub mod turns;

#[cfg(windows)]
pub mod capture_cpal;
#[cfg(windows)]
pub mod capture_wasapi;

/// Formato del flujo de una fuente tal y como llega a la cola (siempre f32 intercalado).
#[derive(Debug, Clone)]
pub struct StreamFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub description: String,
}
