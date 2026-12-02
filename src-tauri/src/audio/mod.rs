//! Primitivas de audio puras (sin E/S), compartidas por dominio, aplicación e infraestructura:
//! cola acotada, nivel, silencio, conversión de formato y remuestreo.

pub mod dsp;
pub mod level;
pub mod queue;
pub mod resample;
pub mod silence;
