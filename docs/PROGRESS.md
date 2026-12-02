# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** Fase 0 — Spike técnico (en curso)
- **Rama:** `fase-0-spike-audio`
- **Código:** `spikes/audio-spike/` (crate Rust independiente, desechable).

## Última sesión

- **Fecha:** 2026-12-02
- **Hecho:**
  - Proveedor de transcripción confirmado: OpenAI. API de transcripción en tiempo real verificada en la documentación oficial (D-008).
  - Adaptador OpenAI en el spike: WebSocket, `session.update`, envío en base64, parser de eventos, parciales acumulados por `item_id`, latencia desde el commit hasta el texto final.
  - Detección de turnos en el cliente, remuestreo a 24 kHz mono y API key en el Administrador de credenciales de Windows (`key set/status/delete`) (D-014).
  - CLI: `capture --transcribe none|mock|openai --languages es,en`.
- **Comandos ejecutados / resultados:**
  - `cargo fmt --check` → OK · `cargo clippy --all-targets -- -D warnings` → OK · `cargo test` → 37 OK (36 unitarios + 1 de integración), 1 ignorado (red).
  - `cargo test -- --ignored` → OK: conexión real con OpenAI usando una clave falsa; el servidor responde con un evento `error` y el parser lo lee bien.
  - `cargo run -- key status` → acceso al Administrador de credenciales OK (sin clave guardada).
  - Captura con audio real: **todavía no ejecutada**.

## Siguiente paso

1. El usuario ejecuta las pruebas de captura real del README del spike (loopback, mic, both, `--pid` con Zoom).
2. Cuando tenga la API key: `cargo run -- key set` y `capture --transcribe openai`, para medir calidad en español y latencia (D-009).
3. Ajustar los umbrales de detección de turnos con audio real y luego `close-phase`.

## Bloqueos

- API key de OpenAI pendiente: bloquea solo la validación real de la transcripción.

## Pendiente de validación real

- Captura WASAPI loopback (G733, 44,1 kHz, 8 canales) y micrófono cpal (HyperX Quadcast).
- Las dos fuentes a la vez, sin cruce con auriculares; liberación de dispositivos al parar.
- Loopback por proceso con Zoom (`--pid`).
- Transcripción real con OpenAI: calidad, latencia y umbrales de detección de turnos.
