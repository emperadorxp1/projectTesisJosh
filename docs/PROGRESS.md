# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** **Fase 6 — Asistente de preguntas** (en curso: implementada y medida con la API real; falta la prueba del usuario en la app). Fases 0–5 completadas; la 2 y la 3 con validaciones reales diferidas (D-020, D-022).
- **Rama:** `fase-6-asistente-preguntas` (local, sin subir).
- **Repositorio:** GitHub `emperadorxp1/projectTesisJosh` (público, D-018).
- **Código:** app Tauri en la raíz.
  - Audio: `src-tauri/src/audio`, `application/capture_*`, `infrastructure/audio`.
  - Transcripción: `application/transcription` e `infrastructure/transcription`.
  - Teleprompter: `domain/{script,teleprompter}.rs`, `application/teleprompter*.rs`, `teleprompter_commands.rs`, `windows.rs`, `shortcuts.rs`.
  - Voz: `application/voice`.
  - Asistente: `domain/assistant.rs`, `application/assistant` (reglas, contexto, prompts, servicio, corpus), `infrastructure/llm` (OpenAI Responses y simulado), `assistant_commands.rs`; UI en `src/features/assistant` y `src/features/settings/AssistantCard.tsx`.

## Última sesión

- **Fecha:** 2026-12-03
- **Hecho:**
  - PR #4 (fase 5) fusionado.
  - Fase 6 implementada (D-027, D-028):
    - detección en dos etapas (reglas + `gpt-6-luna`);
    - respuestas en streaming con `gpt-6.1-terra`;
    - cancelar, reintentar y copiar; pregunta manual y «Responder» sobre la transcripción;
    - contexto con resumen;
    - ventana del asistente con Ctrl+Shift+A.
- **Comandos ejecutados / resultados:**
  - `cargo fmt --check` OK; `clippy -D warnings` 0 avisos; `cargo test` 161 OK + 2 ignorados (opt-in).
  - `npm run lint` / `typecheck` OK; `npm test` 62 OK.
  - Opt-in real: `cargo test --manifest-path src-tauri/Cargo.toml --lib corpus_real -- --ignored --nocapture`.
    - Precisión 1,00 y exhaustividad 1,00 en 45 intervenciones.
    - Clasificación: p50 1,0 s y p95 1,4 s.
    - Primer texto: 1,2–1,8 s.
    - Inyecciones rechazadas.

## Siguiente paso

1. Prueba del usuario en la app (`npm run tauri dev`):
   - con el modo demo desactivado, captura con transcripción del audio remoto y abre el asistente (Ctrl+Shift+A o Inicio → Abrir asistente);
   - pon un vídeo o una llamada con preguntas explícitas («¿Cómo…?») e implícitas («Explícame…»), y comprueba que aparece la respuesta y que las afirmaciones no la generan;
   - prueba también la pregunta manual, «Responder» sobre una intervención, Cancelar, Reintentar y Copiar.
2. `/close-phase 6`.

## Bloqueos

- Ninguno.

## Pendiente de validación real (todo para la prueba final antes de la sustentación)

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
