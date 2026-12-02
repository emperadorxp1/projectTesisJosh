# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** Fase 1 — Base del proyecto (en curso; implementación completa, falta validación manual y CI).
- **Rama:** `fase-1-base` (sale de `fase-0-spike-audio`, D-015).
- **Fase 0:** código completo, pendiente de validación real con audio y API key (ver abajo).
- **Código:** app Tauri en la raíz (`src/` React, `src-tauri/` Rust). Spike de audio en `spikes/audio-spike/`.

## Última sesión

- **Fecha:** 2026-12-02
- **Hecho (fase 1):**
  - Base Tauri 2.13 + React 19 + Vite 8 + TS 6 en la raíz, sin la demo `greet` ni el plugin `opener`. Ventana `main`, CSP restrictivo, capacidad única `core:default`.
  - Backend en capas: `domain` (eventos versionados, ajustes, puertos), `application` (sesión demo), `infrastructure` (keyring, SQLite/sqlx con migraciones, transcriptor demo, sink Tauri), `commands`.
  - `AppError` serializado como `{code, message}` con redacción de claves; `tracing` (nivel con `RUST_LOG`).
  - Comandos: `get_app_info`, `get_settings`, `update_settings`, `set/has/delete_provider_secret` (nunca devuelve la clave), `start_demo`, `stop_demo`.
  - Frontend: Tailwind 4, shadcn/ui (Nova), Zustand; pestañas Inicio / Demo / Ajustes; store de sesión con `applyEvent` puro (descarta duplicados, desordenados, otras versiones de esquema y sesiones antiguas; máx. 500 segmentos).
  - ESLint 10 + typescript-eslint, Vitest 5 + Testing Library; `.gitlab-ci.yml` (D-006); D-016 (puertos solo con uso).
- **Comandos ejecutados / resultados:**
  - `cargo fmt --check` → OK · `cargo clippy --all-targets -- -D warnings` → OK · `cargo test` → 23 OK.
  - `npm run lint` → OK · `npm run typecheck` → OK · `npm test` → 14 OK.
  - `npm run tauri build` → OK: `Meeting Copilot_0.1.0_x64_en-US.msi` (3,96 MiB) y `…_x64-setup.exe` (2,87 MiB).
  - Prueba de humo: el `.exe` de release sigue vivo a los 6 s y crea `%APPDATA%\dev.meetingcopilot.app\meeting-copilot.db` (WAL).
  - **No ejecutado:** `npm run tauri dev` con interacción manual; pipeline de CI (no hay remoto).

## Siguiente paso

1. Usuario: `npm run tauri dev` y comprobar a mano: pestaña Demo (Iniciar → transcripción en vivo → Detener), Ajustes (cambiar idioma/modo demo, reiniciar y ver que se conservan; guardar y borrar una clave de prueba).
2. Crear el remoto en GitLab, hacer push de `fase-1-base` y comprobar que la pipeline pasa (el runner Windows es beta y tarda ~5 min en arrancar).
3. Con eso, `/close-phase` de la fase 1.
4. En paralelo, cerrar la fase 0: pruebas reales de captura y `key set` + `--transcribe openai` en el spike.

## Bloqueos

- API key de OpenAI (solo para validar la fase 0; la fase 1 funciona en modo demo).
- Remoto GitLab sin crear (para validar la CI).

## Pendiente de validación real

- Fase 0: captura loopback/mic/proceso con audio real; transcripción OpenAI con clave real; ajuste de umbrales VAD.
- Fase 1: UI a mano en `tauri dev`; guardado de clave en el Administrador de credenciales desde la UI; pipeline GitLab CI.
