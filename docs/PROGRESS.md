# Progreso

> Lee este archivo al empezar cada sesión. Actualízalo al terminar (sobrescribe "Última sesión"; no acumules historial aquí: el historial vive en git y en DECISIONS.md).

## Estado actual

- **Fase activa:** Fase 0 — Spike técnico (en curso)
- **Rama:** `fase-0-spike-audio`
- **Código:** `spikes/audio-spike/` (crate Rust independiente, desechable).

## Última sesión

- **Fecha:** 2026-12-02
- **Hecho:**
  - Instalados Rust 1.100.1 (rustup, MSVC) y VS 2022 Build Tools (C++) con winget. Repositorio git inicializado.
  - Entorno y dispositivos registrados (D-007). Crates de audio verificados (D-013). Proveedor: OpenAI, sin API key todavía (D-008).
  - Spike `audio-spike`: enumeración de dispositivos, captura WASAPI loopback (dispositivo o proceso), micrófono cpal, colas acotadas con descarte contabilizado, medidor RMS/dBFS, conversión a mono/PCM16, puerto `Transcriber` con mock, fuente sintética y `--consent` obligatorio.
- **Comandos ejecutados / resultados:**
  - `cargo fmt --check` → OK · `cargo clippy --all-targets -- -D warnings` → OK · `cargo test` → 20 tests OK (19 unitarios + 1 de integración).
  - `cargo run -- devices` → 6 salidas y 3 entradas WASAPI, 3 entradas cpal (hardware real).
  - `cargo run -- synthetic --secs 3` → −9,0 dBFS esperados, 0 descartadas, audio 3,01 s / reloj 3,00 s.
  - `capture` con audio real: **no ejecutado** (requiere consentimiento y que el usuario reproduzca audio y hable).

## Siguiente paso

1. El usuario ejecuta las pruebas de captura real del README del spike (loopback, mic, both, `--pid` con Zoom) y comparte la salida.
2. Cuando haya API key de OpenAI: verificar la documentación oficial de transcripción en tiempo real (modelo, formato de audio, eventos), guardar la clave en el almacén de credenciales de Windows y sustituir el mock por el adaptador real.
3. Con eso, `close-phase`.

## Bloqueos

- Sin API key de OpenAI: bloquea las tareas de credencial y de transmisión al proveedor.

## Pendiente de validación real

- Captura WASAPI loopback del dispositivo predeterminado (G733, 44,1 kHz, 8 canales) y de otros dispositivos.
- Captura de micrófono con cpal (HyperX Quadcast).
- Las dos fuentes simultáneas, sin cruce con auriculares.
- Loopback por proceso con Zoom (`--pid`).
- Liberación de dispositivos al parar (el código la hace; no se ha observado con hardware real).
