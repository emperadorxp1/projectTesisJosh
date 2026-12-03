# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** **Fase 4 — Teleprompter básico** (en curso). Fases 0–3 completadas; la 2 y la 3 con validaciones reales diferidas (D-020, D-022).
- **Rama:** `fase-4-teleprompter` (sale de `main` con la fase 3, PR #2).
- **Repositorio:** GitHub `emperadorxp1/projectTesisJosh` (público, D-018).
- **Código:** app Tauri en la raíz.
  - Audio: `src-tauri/src/audio`, `application/capture_*`, `infrastructure/audio`.
  - Transcripción: `application/transcription` e `infrastructure/transcription`.
  - Teleprompter: `domain/{script,teleprompter}.rs`, `application/teleprompter*.rs`, `teleprompter_commands.rs`, `windows.rs`, `shortcuts.rs`.
  - UI: pestañas Captura (`src/features/capture`) y Guion (`src/features/script`); ventana del teleprompter en `src/features/teleprompter`.

## Última sesión

- **Fecha:** 2026-12-02
- **Hecho:**
  - Fase 3 integrada en `main` (PR #2).
  - Fase 4 implementada (D-023):
    - guiones en SQLite con revisión;
    - motor sin deriva en Rust;
    - ventana flotante con preferencias;
    - controles, cronómetro y progreso;
    - posición guardada;
    - atajos globales configurables, activados por defecto.
  - Prueba manual del usuario (OK): sin conexión, temporizado con pausa y reanudación, atajos globales y posición conservada al reabrir.
  - Corrección: tras cerrar el teleprompter y reabrirlo con Ctrl+Shift+T, los atajos de control no se registraban y Ctrl+Shift+P abría «Imprimir». Ahora se registran al recrear la ventana y se liberan al cerrarla, y el teleprompter bloquea Ctrl+P / Ctrl+Shift+P. Commit `44c39ca`.
- **Comandos ejecutados / resultados (`/close-phase 4` interrumpido):**
  - `cargo fmt --check` OK; `clippy -D warnings` 0 avisos; `cargo test` 114 OK + 1 ignorado.
  - `npm run lint` / `typecheck` OK; `npm test` 50 OK.
  - `npm run tauri build` **sin ejecutar** (el usuario interrumpió para apagar el PC).

## Siguiente paso

1. Usuario: confirmar que Ctrl+Shift+P pausa y reanuda tras cerrar el teleprompter y reabrirlo con Ctrl+Shift+T.
2. Retomar `/close-phase 4`: `npm run tauri build`, marcar criterios en ROADMAP, registrar el cierre en DECISIONS, commit y push de `fase-4-teleprompter` (todavía sin push).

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
