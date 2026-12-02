# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** ninguna. Fases 0 y 1 completadas (2026-12-02). Siguiente: **Fase 2 — Audio**.
- **Repositorio:** GitHub `emperadorxp1/projectTesisJosh` (público, D-018). `main` = commit inicial de documentación; ramas `fase-0-spike-audio` y `fase-1-base` subidas. El usuario integra por pull request (`fase-1-base` contiene también la fase 0).
- **Código:** app Tauri en la raíz (`src/` React, `src-tauri/` Rust). Spike de audio en `spikes/audio-spike/`.

## Última sesión

- **Fecha:** 2026-12-02
- **Hecho:**
  - Fase 0 validada con audio real y clave de OpenAI, y cerrada (D-017).
  - Fase 1 cerrada: app probada a mano por el usuario en `tauri dev`; CI migrada a GitHub Actions (D-018) y en verde.
- **Comandos ejecutados / resultados:**
  - Local: app `cargo fmt/clippy` OK, `cargo test` 23 OK; spike 37 OK + 1 ignorado; `npm run lint/typecheck` OK, `npm test` 14 OK; `npm run tauri build` → MSI + NSIS.
  - CI (`6c118c4`): `frontend` OK en 19 s; `rust-windows` (app + spike) OK en 7,5 min sin caché.

## Siguiente paso

1. Usuario: abrir el pull request `fase-1-base` → `main` en GitHub y hacer merge.
2. `/next-phase` para la fase 2 (audio), partiendo de `main` actualizado. Integrar el spike en la app e incorporar D-017: cierre de turno, unir turnos cortos o dar contexto, selector de app por PID raíz.

## Bloqueos

- Ninguno.

## Pendiente de validación real

- Captura por proceso con Zoom y aislamiento con varias apps sonando a la vez (D-017).
- Guardar la clave desde la UI de la app (probada desde el spike; la UI se probó a mano sin confirmar este paso concreto).
