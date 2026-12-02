//! Prueba de red opcional (no corre por defecto): `cargo test -- --ignored`.
//! Usa una clave falsa: comprueba URL, TLS, handshake y lectura de eventos `error`, sin coste ni datos reales.

use audio_spike::openai::{OpenAiConfig, OpenAiTranscriber};

#[test]
#[ignore = "requiere red"]
fn invalid_key_is_rejected_with_error_event() {
    let err = OpenAiTranscriber::connect(
        "sk-invalid-key-for-handshake-test-000000",
        &OpenAiConfig::default(),
    )
    .err()
    .expect("una clave falsa no debería conectar");
    let msg = format!("{err:#}");
    // Comportamiento observado (2026-12-02): el handshake WebSocket se completa y OpenAI
    // responde con un evento `error` ("Incorrect API key provided").
    assert!(msg.contains("Incorrect API key"), "error inesperado: {msg}");
}
