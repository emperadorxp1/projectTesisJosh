# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** **Fase 8 — MVP release** (en curso, D-032, D-033). Fases 0–7 completadas; la 2 y la 3 con validaciones reales diferidas (D-020, D-022).
- **Rama:** `fase-8-mvp-release` (local, sin push). La fase 7 está fusionada en `main` (PR #6). Instaladores estables de la fase 7 copiados en el Escritorio (`MeetingCopilot-fase7-estable`).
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
- **Hecho (fase 8):**
  - aviso «no llega sonido de la reunión» y medidores;
  - registro a archivo con rotación;
  - redacción de errores del proveedor (corregido: podían citar parte de la clave);
  - tarjeta «Privacidad y datos» y «Borrar todos mis datos»;
  - avisos de atajos que usan Zoom y Teams;
  - métricas de CPU y RAM;
  - prueba de sesión larga simulada;
  - latencia del modo híbrido medida desde el final de la pregunta;
  - instalador en español con metadatos.
  - Decisiones del usuario: sin historial; la QA real de 60 min, más tarde.
- **Comandos ejecutados / resultados:**
  - `cargo clippy -D warnings` 0 avisos; `cargo test` 181 OK + 2 ignorados (opt-in).
  - `long_session_without_losses` (opt-in, release): 57,6 min por fuente, 0 descartes, cola máx. 22,5 %.
  - `npm run lint` / `typecheck` OK; `npm test` 74 OK.
  - `npm run tauri build`: MSI es-ES 5,63 MiB + NSIS 4,22 MiB.

## Siguiente paso

1. Pruebas manuales del usuario (después de su exposición):
   - instalar el NSIS nuevo en limpio;
   - comprobar Ajustes → Privacidad y datos, el aviso de audio y los avisos de atajos;
   - desinstalar marcando «borrar datos».
2. Sesión real de 60 min (exposición con preguntas, Zoom o vídeo largo) y revisar en el log las líneas «recursos del proceso», «estado de captura» y «primer texto de la respuesta».
3. Con eso, `/close-phase`.

## Bloqueos

- Ninguno.

## Pendiente de validación real (todo para la prueba final antes de la sustentación)

- Fase 8 (D-033): sesión real de 60 min con CPU y RAM; latencia real de la primera respuesta (p95 ≤ 4 s, varias preguntas); instalación limpia y desinstalación.

- Fase 7 (D-031): cola con varias preguntas reales seguidas (en la prueba real hubo una sola).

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
