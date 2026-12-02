# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** Fase 1 — Base del proyecto (implementación completa; falta prueba manual de la UI y CI).
- **Fase 0:** completada el 2026-12-02 (validación real con audio y clave de OpenAI; hallazgos en D-017).
- **Rama:** `fase-1-base` (contiene también todo el trabajo y el cierre de la fase 0, D-015).
- **Código:** app Tauri en la raíz (`src/` React, `src-tauri/` Rust). Spike de audio en `spikes/audio-spike/`.

## Última sesión

- **Fecha:** 2026-12-02
- **Hecho:**
  - Fase 1 implementada (ver ROADMAP): capas Rust, ajustes SQLite, credenciales en keyring, eventos versionados, sesión demo, UI con Tailwind/shadcn/Zustand, ESLint/Vitest, `.gitlab-ci.yml`.
  - Fase 0 validada con audio real y cerrada. Clave de OpenAI guardada por el usuario en el Administrador de credenciales (`openai-api-key.meeting-copilot`).
- **Comandos ejecutados / resultados:**
  - Spike: `cargo fmt --check` OK · `cargo clippy --all-targets -D warnings` OK · `cargo test` → 37 OK, 1 ignorado.
  - App: `cargo fmt --check` / `clippy` OK · `cargo test` → 23 OK · `npm run lint` / `typecheck` OK · `npm test` → 14 OK · `npm run tauri build` → MSI + NSIS OK.
  - Capturas reales con OpenAI: loopback 40 s, micrófono 20 s, proceso Chrome 30 s → 0 descartes; finales en 0,7–1,1 s.

## Siguiente paso

1. Usuario: `npm run tauri dev` y probar a mano Demo (iniciar/detener) y Ajustes (persisten tras reiniciar; guardar/borrar clave).
2. Crear el remoto en GitLab, push de las ramas y comprobar que la pipeline pasa.
3. `/close-phase` de la fase 1 y empezar la fase 2 (audio), incorporando los ajustes de D-017 (cierre de turno, unir turnos cortos, selector de app por PID raíz).

## Bloqueos

- Remoto GitLab sin crear (necesario para validar la CI y para hacer push).

## Pendiente de validación real

- Captura por proceso con Zoom y aislamiento con varias apps sonando a la vez (D-017).
- Fase 1: UI a mano en `tauri dev`; guardado de clave desde la UI; pipeline GitLab CI.
