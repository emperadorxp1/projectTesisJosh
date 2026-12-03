# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** ninguna. Fases 0–5 completadas; la 2 y la 3 con validaciones reales diferidas (D-020, D-022). Siguiente: **Fase 6 — Asistente de preguntas**.
- **Rama:** `fase-5-teleprompter-voz` subida a GitHub; falta el pull request a `main`.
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
  - Fase 5 cerrada (D-025, D-026). El usuario la probó con el micrófono real: seguimiento, resincronización, la voz remota no mueve el texto y el micrófono se apaga al salir.
  - Corrección: estados «Micrófono detenido» y «Buscando tu posición…» en el teleprompter.
- **Comandos ejecutados / resultados (cierre):**
  - `cargo fmt --check` OK; `clippy -D warnings` 0 avisos; `cargo test` 134 OK + 1 ignorado.
  - `npm run lint` / `typecheck` OK; `npm test` 53 OK.
  - `npm run tauri build`: MSI 4,89 MiB + NSIS 3,63 MiB.

## Siguiente paso

1. Pull request `fase-5-teleprompter-voz` → `main` y merge (comprobar la CI).
2. `/next-phase` → Fase 6.

## Bloqueos

- Ninguno.

## Pendiente de validación real (todo para la prueba final antes de la sustentación)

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
