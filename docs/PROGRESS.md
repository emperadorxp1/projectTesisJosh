# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** **Fase 5 — Teleprompter por voz** (en curso). Fases 0–4 completadas; la 2 y la 3 con validaciones reales diferidas (D-020, D-022).
- **Rama:** `fase-5-teleprompter-voz` (sale de `main` con la fase 4, PR #3).
- **Repositorio:** GitHub `emperadorxp1/projectTesisJosh` (público, D-018).
- **Código:** app Tauri en la raíz.
  - Audio: `src-tauri/src/audio`, `application/capture_*`, `infrastructure/audio`.
  - Transcripción: `application/transcription` e `infrastructure/transcription`.
  - Teleprompter: `domain/{script,teleprompter}.rs`, `application/teleprompter*.rs`, `teleprompter_commands.rs`, `windows.rs`, `shortcuts.rs`.
  - Voz: `application/voice` (normalización, alineador, seguidor, batería `corpus.rs`).
  - UI: pestañas Captura y Guion; ventana del teleprompter en `src/features/teleprompter`.

## Última sesión

- **Fecha:** 2026-12-03
- **Hecho:**
  - Fase 4 integrada en `main` (PR #3).
  - Fase 5 implementada (D-025):
    - normalización con números;
    - alineador por palabras;
    - seguidor con histéresis, saltos confirmados, búsqueda ampliada y resincronización;
    - solo `local_mic` mueve el cursor;
    - modo voz activado desde el teleprompter con consentimiento y turnos cortos.
  - Batería de regresión simulada: 96,8–100 % a ±5 palabras.
- **Comandos ejecutados / resultados:**
  - `cargo fmt` y `clippy -D warnings` OK; `cargo test` 134 OK + 1 ignorado.
  - `npm run lint/typecheck` OK; `npm test` 53 OK.

## Siguiente paso

1. Usuario: prueba real del modo voz (modo demo desactivado, clave de OpenAI): leer el guion en voz alta, con pausas, saltándose una frase, repitiendo e improvisando; y comprobar que el audio de la reunión no mueve el cursor.
2. `/close-phase 5`.

## Bloqueos

- Ninguno.

## Pendiente de validación real (todo para la prueba final antes de la sustentación)

- Fase 5 (D-025): seguimiento por voz leyendo de verdad (≥ 95 % a ±5 palabras) y voz remota que no mueve el cursor.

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
