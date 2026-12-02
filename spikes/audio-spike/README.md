# audio-spike (Fase 0)

Prueba desechable para validar la captura de audio en Windows: WASAPI loopback (audio del sistema o de un proceso) y micrófono con cpal, ambos por separado, con nivel RMS y un transcriptor simulado. **No guarda audio en disco.**

Requisitos: Rust estable (MSVC) y VS Build Tools con C++. Ver `docs/DECISIONS.md` (D-007, D-013).

```bash
cd spikes/audio-spike
cargo run -- devices                                   # lista dispositivos WASAPI y cpal
cargo run -- synthetic --secs 5                        # flujo completo sin hardware
cargo run -- capture --consent --source loopback --secs 15
cargo run -- capture --consent --source mic --secs 15
cargo run -- capture --consent --source both --secs 15 --mock-transcribe
cargo run -- capture --consent --source loopback --pid <PID> --secs 15   # solo un proceso (p. ej. Zoom)
```

Opciones: `--render-index N` / `--mic-index N` (índices de `devices`), `--secs`, `--mock-transcribe`.
`--consent` es obligatorio: confirma que tienes permiso para capturar ese audio.

PID de Zoom en PowerShell: `Get-Process Zoom | Select-Object Id, ProcessName`. Usa el proceso padre si hay varios.

## Qué comprobar en la validación real

| Prueba | Resultado esperado |
|---|---|
| `loopback` con música o un vídeo sonando | dBFS sube con el audio y baja a −120 en silencio; `descartadas 0` |
| `mic` hablando | el nivel del micrófono sigue a la voz |
| `both` con auriculares | cada fuente se mueve por separado (la voz no aparece en `remote_audio`) |
| `--pid` de Zoom durante una llamada de prueba | solo el audio de Zoom; las notificaciones de Windows no aparecen |
| Resumen | `audio ≈ reloj` (en loopback, el audio puede ser menor si hubo silencio: WASAPI no entrega paquetes cuando no suena nada) |

## Estructura

- `level.rs`: RMS, dBFS, medidor por ventanas.
- `pcm.rs`: bytes f32 → f32, mezcla a mono, f32 → PCM16.
- `queue.rs`: cola acotada SPSC (`rtrb`), descarta muestras nuevas si se llena y las cuenta.
- `capture_wasapi.rs`: hilo de captura loopback (dispositivo o proceso).
- `capture_cpal.rs`: micrófono; el callback solo convierte y copia a la cola.
- `transcriber.rs`: puerto `Transcriber` y `MockTranscriber` (detecta tramos de voz por energía).
- `pipeline.rs`: consumidor por fuente (nivel + transcriptor).
- `synthetic.rs`: generador de tono en tiempo real para pruebas.
