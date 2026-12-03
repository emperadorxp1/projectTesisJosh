# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** ninguna. Fases 0–3 completadas; la 2 y la 3 con validaciones reales diferidas (D-020, D-022). Siguiente: **Fase 4**.
- **Rama:** `fase-3-transcripcion` subida a GitHub (sale de `main` con la fase 2); falta el pull request a `main`.
- **Repositorio:** GitHub `emperadorxp1/projectTesisJosh` (público, D-018).
- **Código:** app Tauri en la raíz.
  - Audio: `src-tauri/src/audio` (incluye `turns.rs`), `application/capture_*`, `infrastructure/audio`.
  - Transcripción: `application/transcription` (pipeline, segmentos, plan) e `infrastructure/transcription` (OpenAI y simulado).
  - UI: pestaña Captura en `src/features/capture`.

## Última sesión

- **Fecha:** 2026-12-02
- **Hecho:**
  - Fase 2 integrada en `main` (PR #1).
  - Fase 3: transcripción en tiempo real por fuente con OpenAI Realtime (D-021):
    - turnos ajustados según D-017;
    - reconexión acotada con jitter;
    - sin buffer ilimitado;
    - evento `transcription_status` e indicador "IA no disponible".
  - Vista de transcripción en la pestaña Captura, con selección de fuentes a transcribir.
  - El modo demo (activado por defecto) impide llamar a OpenAI.
  - Prueba real con clave: micrófono con p95 de 1,74 s hasta el primer texto, texto correcto y sin duplicados.
- **Comandos ejecutados / resultados (cierre):**
  - App: `cargo fmt --check` y `clippy -D warnings` OK; `cargo test` 94 OK + 1 ignorado.
  - Spike: OK.
  - Frontend: `npm run lint/typecheck` OK, `npm test` 30 OK.
  - `npm run tauri build`: MSI (4,51 MiB) + NSIS (3,32 MiB).

## Siguiente paso

1. Usuario: pull request `fase-3-transcripcion` → `main` y merge (comprobar la CI).
2. `/next-phase` → Fase 4.

## Bloqueos

- Ninguno.

## Pendiente de validación real (todo para la prueba final antes de la sustentación)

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
