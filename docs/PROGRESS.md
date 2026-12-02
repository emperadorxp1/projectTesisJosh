# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** **Fase 2 — Audio**, rama `fase-2-audio` (sale de `main` con las fases 0 y 1). Implementación terminada; quedan validaciones reales (abajo).
- **Repositorio:** GitHub `emperadorxp1/projectTesisJosh` (público, D-018). El usuario integra por pull request.
- **Código:** app Tauri en la raíz (`src/` React, `src-tauri/` Rust). Motor de audio en `src-tauri/src/audio` (primitivas), `application/capture_*` (sesión y controlador) e `infrastructure/audio` (WASAPI/cpal). Pestaña "Captura" en `src/features/capture`. Decisiones en D-019.

## Última sesión

- **Fecha:** 2026-12-02
- **Hecho:**
  - Motor de audio, comandos (`list_audio_devices`, `list_audio_apps`, `start_session`, `stop_session`, `set_capture_paused`) y UI de captura con consentimiento, medidores e indicador global.
  - Fallos encontrados en las pruebas reales y corregidos:
    - un `Xrun` de cpal se tomaba por desconexión (bucle de reconexiones); ahora es una discontinuidad y los fallos repetidos tienen límite;
    - la selección se perdía al cambiar de pestaña;
    - un error de la interfaz dejaba la ventana en blanco (añadido ErrorBoundary con botón para detener la captura).
  - Validado con hardware real: QuadCast, micro del G733, loopback del G733, Zoom por proceso; pausa, parada y cierre liberan dispositivos; 0 descartes.
- **Comandos ejecutados / resultados:** `cargo fmt` y `clippy -D warnings` OK; `cargo test` 63 OK (estables en 4 repeticiones); `npm run lint/typecheck` OK; `npm test` 26 OK; `npm run build` OK. Test ignorado `system_audio` con el hardware real OK.

## Siguiente paso

1. `/close-phase 2`: ejecutar todos los comandos de verificación (incluido `npm run tauri build`), push de `fase-2-audio` y CI.
2. Fase 3 (transcripción): conectar `FrameSink` con el remuestreo a 24 kHz y el transcriptor; ajustar el VAD de turnos (D-017).

## Bloqueos

- Ninguno.

## Pendiente de validación real

- **Captura de 15 min con Zoom y micrófono** sin crecimiento de colas: el usuario la hará al final, al preparar la sustentación. Evidencia parcial: unos 3 min, cola máxima 0,4 %, 0 descartes, memoria plana.
- **Reconexión desconectando físicamente un dispositivo** (p. ej. el receptor del G733). Solo probada con mocks.
- Bluetooth: el usuario no tiene auriculares Bluetooth.
- Aislamiento con varias apps sonando a la vez (D-017).
- Guardar la clave desde la UI de la app (probada desde el spike).
- Nota de entorno: en `tauri dev`, justo tras reiniciar el PC, Vite puede servir la página a medias (ventana en blanco, "can't detect preamble"); se arregla con Ctrl+R. No afecta a la app empaquetada.
