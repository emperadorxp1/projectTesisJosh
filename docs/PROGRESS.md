# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** **Fase 7 — Modo híbrido** (en curso, D-030). Fases 0–6 completadas; la 2 y la 3 con validaciones reales diferidas (D-020, D-022).
- **Rama:** `fase-7-modo-hibrido` (local, sin push). La fase 6 está fusionada en `main` (PR #5).
- **Repositorio:** GitHub `emperadorxp1/projectTesisJosh` (público, D-018).
- **Código:** app Tauri en la raíz.
  - Audio: `src-tauri/src/audio`, `application/capture_*`, `infrastructure/audio`.
  - Transcripción: `application/transcription` e `infrastructure/transcription`.
  - Teleprompter: `domain/{script,teleprompter}.rs`, `application/teleprompter*.rs`, `teleprompter_commands.rs`, `windows.rs`, `shortcuts.rs`.
  - Voz: `application/voice`.
  - Asistente: `domain/assistant.rs`, `application/assistant`, `infrastructure/llm`, `assistant_commands.rs`; UI en `src/features/assistant`.
  - Modo híbrido: `domain/hybrid.rs`, `application/hybrid` (máquina, servicio, E2E simulado), `hybrid_commands.rs`; UI en `src/features/hybrid` y el panel del teleprompter.

## Última sesión

- **Fecha:** 2026-12-03
- **Hecho:**
  - Fase 7 implementada (D-030):
    - máquina de estados pura;
    - `HybridService` y `HybridFeed`;
    - cola de 5 preguntas;
    - pausa automática (desactivada por defecto);
    - «Retomar» con Ctrl+Shift+R;
    - comandos `start_hybrid`/`stop_hybrid`/`hybrid_control`;
    - tarjeta «Exposición con preguntas»;
    - panel de preguntas en el teleprompter.
  - Decisiones del usuario: respuesta dentro del teleprompter; inicio desde una tarjeta propia.
- **Comandos ejecutados / resultados:**
  - `cargo clippy -D warnings` 0 avisos; `cargo test` 177 OK + 1 ignorado (opt-in). Incluye 12 tests de la máquina y 3 E2E simulados con micrófono y audio remoto a la vez.
  - `npm run lint` / `typecheck` OK; `npm test` 70 OK.

## Siguiente paso

1. Prueba real del usuario: «Exposición con preguntas» con Zoom (o un vídeo que pregunte) mientras lee el guion; con y sin pausa automática; Ctrl+Shift+R.
2. Si funciona: `/close-phase` (build, cierre en ROADMAP/DECISIONS, push y PR).

## Bloqueos

- Ninguno.

## Pendiente de validación real (todo para la prueba final antes de la sustentación)

- Fase 7 (D-030): prueba real con audio remoto y micrófono simultáneos (pendiente de la prueba del usuario).

- Fase 6 (D-028): latencia de punta a punta (final de la pregunta → primer texto) en una reunión real; corpus mayor y con transcripciones reales.

- Fase 5 (D-026, opcional): medir en una lectura real el porcentaje de puntos de control a ±5 palabras (la prueba real fue cualitativa).

- Fase 2 (D-020):
  - captura de 15 min con Zoom y micrófono sin crecimiento de colas (evidencia parcial: 4 min, cola máx. 0,4 %, 0 descartes);
  - reconexión desconectando físicamente un dispositivo.
- Fase 3 (D-022):
  - transcripción del audio remoto con voz sonando (en la prueba: 0 turnos remotos, sin confirmar que sonara voz);
  - desconectar la red durante la captura (aviso visible y recuperación).
- Bluetooth: el usuario no tiene auriculares Bluetooth.
- Aislamiento con varias apps sonando a la vez (D-017).
- Términos técnicos: comprobar en la documentación si `gpt-live-transcribe` admite `prompt` o vocabulario.
- Nota de entorno: en `tauri dev`, tras reiniciar el PC, la ventana puede salir en blanco (Vite); Ctrl+R. Si `tauri dev` falla con "Found another Vite dev process", queda una sesión anterior abierta: ciérrala.
