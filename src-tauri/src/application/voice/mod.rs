//! Seguimiento del guion por voz (fase 5): normalización, alineación y decisión del cursor.

pub mod aligner;
#[cfg(test)]
mod corpus;
pub mod normalize;
pub mod tracker;
