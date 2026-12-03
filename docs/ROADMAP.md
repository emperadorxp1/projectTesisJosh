# Roadmap — Meeting Copilot AI

Cada fase se cierra con demo reproducible, tests, documentación de decisiones y revisión de QA. No iniciar toda la aplicación simultáneamente: **implementar solo la siguiente fase pendiente**. Priorizar fases 0–8 antes de funcionalidades avanzadas.

No se fija plazo calendario: la duración depende del spike, disponibilidad del desarrollador y validación de proveedores.

**Cómo usar este archivo (agentes):**
- Estados posibles: `pendiente` · `en curso` · `completada` · `bloqueada`. Solo una fase `en curso` a la vez.
- Marca `[x]` una tarea solo cuando esté implementada **y** probada. Si se probó con mocks y falta validación real, deja `[ ]` y añade `(mock OK, falta validación real)`.
- Un criterio de cierre solo se marca con evidencia (comando ejecutado, resultado real, demo). Nunca marcar algo que no se ejecutó.
- QA es siempre la última subtarea de la fase.
- Si cambia el alcance de una tarea, regístralo en [DECISIONS.md](DECISIONS.md) y marca la tarea como modificada; no la borres en silencio.

## Resumen

| Fase | Nombre | Estado |
|---|---|---|
| 0 | Spike técnico | completada |
| 1 | Base del proyecto | completada |
| 2 | Audio | completada (D-020) |
| 3 | Transcripción | completada (D-022) |
| 4 | Teleprompter básico | completada (D-024) |
| 5 | Teleprompter por voz | completada (D-026) |
| 6 | Asistente de preguntas | completada |
| 7 | Modo híbrido | completada (D-031) |
| 8 | MVP release | completada (validaciones reales diferidas, D-034) |
| 9 | V1.1 — Documentos y RAG | pendiente |
| 10 | V1.2 — Ensayo y analítica | pendiente |
| 11 | Futuro | pendiente |

---

## Fase 0 — Spike técnico · Estado: completada

**Objetivo:** validar WASAPI, CPAL, formato PCM, credenciales y conexión IA con una prueba mínima en Rust, antes de construir la app.
**Spec relacionada:** SPEC §5.1, §5.2, §3, §14.
**Código:** `spikes/audio-spike/` (ver su README).

### Tareas
- [x] Verificar versión/build de Windows, toolchain Rust (MSVC) y dispositivos de audio disponibles; registrar en DECISIONS.md. (D-007)
- [x] Verificar en documentación oficial las versiones vigentes de `cpal`, `wasapi` (o bindings `windows`), `tokio` y del proveedor de transcripción. (crates: D-013 y D-014; OpenAI: D-008. `tokio` se revisa en la fase 1)
- [x] Crear un binario/crate Rust mínimo de spike (p. ej. `spikes/audio-spike/`), fuera de la futura app.
- [x] Enumerar dispositivos de entrada y salida. (probado con hardware real)
- [x] Capturar audio del sistema por WASAPI loopback y medir nivel RMS. — Validado 2026-12-02: 40 s reales (G733, 44,1 kHz, 8 canales), 0 descartes, RMS máx -21 dBFS.
- [x] Capturar micrófono con CPAL de forma independiente y medir nivel RMS. — Validado 2026-12-02: HyperX QuadCast (48 kHz, 2 canales), 20 s, 0 descartes, RMS máx -26,8 dBFS.
- [x] Documentar formato PCM obtenido (sample rate, canales, formato) y la conversión necesaria para el proveedor. (dispositivos en D-007; OpenAI pide PCM16 mono a 24 kHz: mezcla a mono y remuestreo implementados, D-014)
- [x] Comprobar si la captura por proceso (Zoom) es viable en el build de Windows disponible. — Viable en build 26200: probado con Chrome (PID raíz, árbol incluido) 30 s, 0 descartes, transcripción OK. No probado aún con Zoom ni el aislamiento frente a otras apps sonando a la vez.
- [x] Guardar la credencial del proveedor en el almacén del SO (sin `.env` con claves reales). — Clave real guardada por el usuario; entrada `openai-api-key.meeting-copilot` en el Administrador de credenciales.
- [x] Transmitir un flujo autorizado al proveedor de transcripción y recibir texto parcial/final. — Validado con clave real sobre loopback: parciales palabra a palabra, finales ~1 s tras fin de turno. Hallazgo: con habla continua los turnos se cortan a mitad de frase (máx. 15 s / pausas cortas); ajustar en fase 2.
- [x] Datos sintéticos para cuando falte hardware. (generador de tono en código, `synthetic` + test de integración; sin archivos en `tests/fixtures/`)

### Criterios de cierre
- [x] Captura autorizada de audio real (loopback y micrófono) demostrada. — 2026-12-02.
- [x] Transcripción de ese audio demostrada. — Loopback y micrófono con OpenAI (2026-12-02); finales en 0,7–1,0 s tras fin de turno. Hallazgos: turnos cortos aislados pierden contexto ("Hot Wheels" → "Both wheels"); frases partidas en pausas breves.
- [x] Limitaciones y hallazgos registrados en DECISIONS.md (incluido si la captura por proceso es viable). — D-017.

### QA
- [x] Revisar que no se guarda audio ni se loguean claves. — Sin escrituras a disco en `src/` ni `tests/`; la clave solo va en la cabecera `Authorization` (los errores de handshake no la incluyen); `key status` solo muestra la longitud; sin audio ni `.env` en git. Dispositivos liberados al parar (visto en las 4 capturas reales).
- [x] Informe de cierre con comandos ejecutados y resultados reales. — 2026-12-02 (PROGRESS.md e informe de la sesión).

### Fuera de alcance
- UI completa, RAG, teleprompter. La captura real no se considera aprobada con datos sintéticos.

---

## Fase 1 — Base del proyecto · Estado: completada

**Objetivo:** esqueleto Tauri 2 + React compilando con CI, contratos, settings y manejo de errores.
**Spec relacionada:** SPEC §2, §3, §4, §6, §7, §10, §11.

### Tareas
- [x] `git init` (si falta) y generar app Tauri + React + TypeScript en la raíz (SPEC §11). — create-tauri-app 4.7.5, Tauri 2.13, React 19, Vite 8, TS 6.
- [x] Fijar lockfiles (`Cargo.lock`, `package-lock.json`); `.gitignore` y `.env.example` sin secretos. — No se crea `.env.example`: la app no usa variables de entorno (la clave va al almacén del SO).
- [x] Configurar Tailwind, shadcn/ui y Zustand (verificar versiones). — Tailwind 4.3, shadcn 4.23 (preset Nova, fuentes locales), Zustand 5.1.
- [x] Estructura de capas Rust: `domain`, `application`, `infrastructure`, `commands`, `events` (solo lo que se use). — `events` vive en `domain/events.rs`.
- [x] ~~Definir puertos (`AudioSource`, `Transcriber`, `QuestionClassifier`, `AnswerGenerator`, `ScriptAligner`, `SessionRepository`, `SecretStore`) y adaptadores falsos.~~ **Modificado por D-016:** solo `SecretStore`, `EventSink` y `Transcriber` (con `DemoTranscriber` e `InMemorySecretStore`); el resto, en su fase.
- [x] Sobre de eventos versionado (`schema_version`, `session_id`, `sequence`, `type`, `payload`).
- [x] Errores estructurados (`thiserror`/`anyhow`) y `tracing` con redacción. — `AppError` → `{code, message}` redactado.
- [x] SQLite + `sqlx` con migraciones versionadas; tabla `settings`. — sqlx 0.9, WAL, `src-tauri/migrations/`.
- [x] `SecretStore` sobre el almacén del SO (`keyring` o equivalente) y comando `set_provider_secret`. — También `has_`/`delete_provider_secret`; nunca se devuelve la clave.
- [x] Capacidades Tauri mínimas por ventana. — Solo `core:default`; CSP restrictivo.
- [x] Scripts npm: `lint`, `typecheck`, `test`. Actualizar la sección de comandos de AGENTS.md.
- [x] ~~`.gitlab-ci.yml`~~ CI con fmt, clippy, tests Rust y lint/typecheck/test frontend en runner Windows. — **Modificado por D-018:** GitHub Actions (`.github/workflows/ci.yml`); el empaquetado (`tauri build`) queda fuera de CI hasta la fase 9.
- [x] Modo demo con fixtures, sin servicios de pago. — Sesión demo con guion de reunión simulado.

### Criterios de cierre
- [x] La app inicia (`npm run tauri dev`) y compila (`npm run tauri build`) en Windows. — `tauri build` OK (MSI + NSIS); `tauri dev` y la UI probados a mano por el usuario (2026-12-02).
- [x] Todos los tests y linters pasan en local y en CI. — Local: Rust 23 + spike 37, frontend 14, lint/typecheck OK. CI GitHub Actions en `6c118c4` (2026-12-02): `frontend` OK (19 s), `rust-windows` OK (app + spike, 7,5 min sin caché).

### QA
- [x] Revisar permisos Tauri, ausencia de secretos en repo/logs y variables `VITE_*`. — Sin `VITE_*` ni claves en el repo; logs sin contenido sensible.

---

## Fase 2 — Audio · Estado: completada (validaciones de hardware diferidas, D-020)

**Objetivo:** motor de audio robusto con fuentes separadas.
**Spec relacionada:** SPEC §5.1, §9.

### Tareas
- [x] `list_audio_devices` y selección de dispositivos; medidor de nivel (`audio_level`) con frecuencia limitada. — Ids estables de endpoint; `audio_level` cada 100 ms por fuente. Enumeración validada con el hardware real (test `system_audio`, ignorado por defecto).
- [x] Adaptador WASAPI loopback (`remote_audio`) y adaptador CPAL (`local_mic`), con timestamps y secuencias. — Secuencia sin huecos y `start_ms` probados con el backend simulado. Validado desde la app: QuadCast, micro del G733, loopback del G733 (44,1 kHz, 8 canales), 0 descartes. Un `Xrun` de cpal (al silenciar el QuadCast) se trata como discontinuidad, no como desconexión.
- [x] Ring buffer / cola acotada no bloqueante entre callback y workers; nada de red, disco ni trabajo pesado en el callback. — `rtrb` SPSC con `read_chunk`; el callback solo convierte y empuja.
- [x] Política explícita de descarte ante saturación y registro de discontinuidades. — Descarta las muestras nuevas, las cuenta y marca `discontinuity`; probado con saturación forzada.
- [x] Detección de silencio; conversión de formato (`rubato`, mono). — Mezcla a mono en el pipeline; `rubato` sinc probado (nivel en banda y antialiasing), se conecta en la fase 3 (D-019).
- [ ] Cancelación cooperativa; liberar dispositivos al parar; reconexión controlada ante cambio de hardware. — Parada, pausa y cierre de la app validados con hardware real (los dispositivos se liberan). Reconexión probada con mocks (reintentos limitados, fallos repetidos → parada segura, cambio de predeterminado); **falta desconectar físicamente un dispositivo**.
- [x] Captura por proceso de Zoom si el spike la validó; si no, fallback a dispositivo completo con aviso y consentimiento. — Zoom aparece en el selector y se captura solo su audio (PID raíz 27240) junto al QuadCast.
- [x] `start_session`, `stop_session`, `set_capture_paused`; indicador visible de captura y consentimiento explícito. — Sin consentimiento no se abre nada; una sesión a la vez; indicador rojo global con botón Detener.
- [x] Aviso de que el loopback incluye notificaciones y otras apps; recomendación de auriculares. — Se muestra al elegir una salida completa.

### Criterios de cierre
- [ ] Capturar Zoom y micrófono durante 15 min sin crecimiento de colas. — Evidencia parcial (2026-12-02): 4 min con Zoom + QuadCast, cola máxima 0,4 %, 0 descartes, memoria plana (~50,6 MB). **Diferida (D-020): el usuario la hará al preparar la sustentación.**
- [x] Recursos liberados al parar (verificado). — El log confirma `dispositivos liberados` al detener, al pausar y al cerrar la app (también con una captura activa).

### QA
- [ ] Pruebas con auriculares USB, Bluetooth y cambio de dispositivo; tests unitarios de buffers y cancelación. — Tests unitarios OK (cola, sesión, controlador; 63 Rust + 26 frontend). USB real OK (G733, QuadCast). Cambio físico de dispositivo diferido (D-020); Bluetooth no disponible.
- [x] Revisión de seguridad: permisos Tauri solo `core:default`; logs sin audio, contenido ni claves (solo métricas de cola); en el repo solo hay claves ficticias de tests; no se guarda audio.

---

## Fase 3 — Transcripción · Estado: completada (validaciones reales diferidas, D-022)

**Objetivo:** transcripción en tiempo real por fuente.
**Spec relacionada:** SPEC §5.2, §6, §9.

### Tareas
- [x] Verificar API, modelos y formato de eventos vigentes del proveedor (no inventarlos). — D-008 (verificado en la documentación oficial el 2026-12-02 y probado con clave real en la fase 0).
- [ ] Adaptador `Transcriber` configurable con eventos parciales, finales y errores. — `RealtimeTranscriber` + `TranscriptionStream` (D-021); adaptador OpenAI con tests de mensajes y errores. Validado desde la app con clave real (2026-12-02): micrófono, 11 turnos, texto correcto según el usuario. Falta validar la fuente remota (0 turnos en la prueba; sin confirmar que sonara voz).
- [x] Una sesión de transcripción por fuente activa. — Un trabajador y una conexión por fuente; activables por separado.
- [x] Orden por IDs/secuencias; reemplazo de parciales sin duplicar texto. — Tests: un final por segmento, finales desordenados e ids únicos entre conexiones.
- [ ] Reconexión con backoff y jitter; reintentos acotados; sin buffer de audio pendiente ilimitado. — (mock OK, falta validación real con la red desconectada)
- [ ] Parámetros de idioma (es/en) y términos técnicos si el proveedor lo soporta. — Idiomas desde Ajustes (`languages`). Términos técnicos: no implementado; falta comprobar en la documentación oficial si `gpt-live-transcribe` admite `prompt` o vocabulario.
- [x] Eventos `transcript_partial`, `transcript_final`, `session_error`; vista de transcripción incremental. — Más `transcription_status`. Vista en la pestaña Captura, ordenada por inicio de turno.
- [x] Indicador de "IA no disponible" sin afectar al resto de la app. — Por fuente en el panel y en el indicador global; test de captura sin bloquear con la IA caída.
- [x] Instrumentar timestamps de captura → transcripción. — p50/p95 de fin de voz → primer texto y → final en el log (sin contenido).

### Criterios de cierre
- [x] Texto parcial y final sin duplicados. — Tests (un final por segmento, ids únicos entre conexiones) y prueba real con el micrófono: el usuario confirma texto correcto y sin duplicados.
- [ ] Fallos de red visibles para el usuario. — Estado por fuente e indicador global probados con mocks (corte, reintentos agotados, clave inválida). **Diferida (D-022): prueba con la red desconectada.**

### QA
- [ ] Medir latencia p50/p95; test de integración con transcriptor simulado; prueba con red desconectada. — Latencia real (micrófono, 11 turnos, fin de voz → texto): primer texto p50 1,35 s / p95 1,74 s; final p50 1,64 s / p95 1,80 s (objetivo p95 ≤ 2 s cumplido). Tests de integración con transcriptor simulado OK. Red desconectada: pendiente.
- [x] Revisión de seguridad: permisos solo `core:default`; logs con métricas y motivos de error filtrados (`redact`), sin texto transcrito ni clave (comprobado en el log de la prueba real); la clave solo se lee en el backend; no se guarda audio.

---

## Fase 4 — Teleprompter básico · Estado: completada

**Objetivo:** teleprompter manual y temporizado, offline.
**Spec relacionada:** SPEC §5.5, §7, §8. Decisiones: D-023, D-024.

### Tareas
- [x] Editor de guion por secciones (títulos, orden), guardado local de borradores (`scripts`, `script_sections`, `save_script`). Pestaña «Guion»; borrador en memoria al cambiar de pestaña; revisión por guardado.
- [x] Ventana flotante: tamaño de letra, ancho, interlineado, opacidad, tema, margen de lectura, espejo, siempre visible opcional. Segunda ventana `teleprompter`; preferencias guardadas.
- [x] Modo manual (teclado/mouse) y automático (80–220 ppm), avance con reloj monotónico sin deriva. Test con reloj simulado (10 000 consultas sin error acumulado).
- [x] Controles: iniciar, pausar, reanudar, reiniciar, sección siguiente/anterior, reposicionamiento (`seek_script` → `teleprompter_control`, D-023). Clic en una palabra = reposicionar.
- [x] Cronómetro, duración objetivo, progreso por palabras y sección, tiempo restante estimado.
- [x] Guardar posición al pausar o cambiar de modo (también al navegar y al llegar al final; solo se restaura en la misma revisión).
- [x] Atajos globales configurables (SPEC §8). Activados por defecto; los de control solo con el teleprompter abierto; aviso si una combinación está ocupada.

### Criterios de cierre
- [x] Guion editable y lectura offline. Evidencia: tests de `ScriptStore` y `ScriptEditor`; prueba manual del usuario con la red desconectada (crear, guardar y leer en el teleprompter).
- [x] Pausa y navegación conservan el cursor. Evidencia: tests `pause_keeps_cursor_and_resume_continues`, `changing_speed_or_mode_keeps_position`, `sections_navigation_and_seek`; prueba manual del usuario (pausa/reanudación en modo temporizado y posición conservada al cerrar y reabrir).

### QA
- [x] Tests React de controles/navegación/accesibilidad (`Teleprompter.test.tsx`, `ScriptEditor.test.tsx`, `ShortcutsCard.test.tsx`: roles, nombres accesibles, barra de progreso, teclado); prueba manual sin conexión y sin Zoom hecha por el usuario, con atajos globales incluidos.

---

## Fase 5 — Teleprompter por voz · Estado: completada

**Objetivo:** seguimiento determinista de la lectura.
**Spec relacionada:** SPEC §5.5 (algoritmo de seguimiento por voz). Decisiones: D-025, D-026.

### Tareas
- [x] Tokenización con mapa a offsets originales y normalización (mayúsculas, puntuación, acentos, números). `application/voice/normalize.rs`, con números en español e inglés.
- [x] Alineador por distancia de edición a nivel de palabra en ventana alrededor del cursor. `aligner.rs` (Smith-Waterman con similitud de Levenshtein).
- [x] Puntuación por similitud, longitud, continuidad y distancia; penalización de repeticiones ambiguas.
- [x] Histéresis y umbral de confianza; mantener cursor en silencio/improvisación.
- [x] Resincronización explícita y búsqueda ampliada tras fallos.
- [x] Evento `script_position_changed` (con `confidence`); resaltado y desplazamiento a la línea de lectura en React (transición suave en modo voz).
- [x] Solo el canal `local_mic` mueve el cursor (test `voice_mode_follows_only_the_local_mic`).

### Criterios de cierre
- [x] Pruebas de lectura literal, pausas, omisiones y repeticiones (≥ 95% checkpoints a ±5 palabras como objetivo inicial). Evidencia: batería simulada con 96,8–100 % en los 8 escenarios (D-025), y prueba real del usuario leyendo con el micrófono (sigue la lectura con pausas, frases saltadas y repetidas; resincronización). En la prueba real no se contaron los puntos de control: la evidencia es cualitativa.
- [x] La voz remota no mueve el cursor. Evidencia: test `voice_mode_follows_only_the_local_mic` y prueba real del usuario con un vídeo o Zoom sonando.

### QA
- [x] Batería de regresión del alineador con corpus propio; documentar umbrales elegidos en DECISIONS.md (`voice/corpus.rs`, D-025).

---

## Fase 6 — Asistente de preguntas · Estado: completada

**Objetivo:** detectar preguntas y sugerir respuestas en streaming.
**Spec relacionada:** SPEC §5.3, §5.4, §6.

### Tareas
- [x] Segmentación de intervenciones y reglas de candidatura (no depender solo de "¿?") (D-028).
- [x] Clasificación estructurada con IA cuando sea necesario (JSON de SPEC §5.3) y deduplicación.
- [x] Ignorar por defecto preguntas del micrófono propio.
- [x] Context manager: ventana reciente + resumen acumulativo, con límites (en caracteres).
- [x] `AnswerGenerator` con streaming (`answer_delta`, `answer_completed`), cancelar (`cancel_answer`), reintentar y copiar.
- [x] Modo manual (`ask_question`) y selección de intervención.
- [x] Indicar base de la respuesta; explicitar incertidumbre; tratar transcripciones como datos no confiables.
- [x] IDs por pregunta para descartar respuestas tardías; límites de concurrencia y timeout.
- [x] Ventana del asistente (SPEC §8), atajo Ctrl+Shift+A.

### Criterios de cierre
- [x] Preguntas explícitas e implícitas generan respuesta (corpus real D-028 y prueba del usuario en la app, D-029).
- [x] Las no-preguntas no generan respuesta automáticamente (precisión 1,00 en el corpus; prueba del usuario).

### QA
- [x] Corpus etiquetado: medir precision/recall (objetivo ≥ 90%); medir latencia de primer token; pruebas de inyección de instrucciones. Con OpenAI real: precisión 1,00, exhaustividad 1,00 (45 intervenciones), primer texto 1,2–1,8 s, inyecciones rechazadas (D-028).

---

## Fase 7 — Modo híbrido · Estado: completada

**Objetivo:** exposición con asistencia de preguntas y retorno al guion.
**Spec relacionada:** SPEC §5.6.

### Tareas
- [x] Máquina de estados de sesión (diagrama SPEC §5.6) separando captura, teleprompter y respuesta.
- [x] Aviso de pregunta remota sin detener captura.
- [x] Pausa automática configurable (desactivada por defecto); congelar cursor y suspender alineación al pausar.
- [x] Cola acotada de preguntas con opción de descartar.
- [x] Retomar desde el cursor guardado (botón/atajo Ctrl+Shift+R).

### Criterios de cierre
- [x] Una pregunta interrumpe opcionalmente, la respuesta aparece y el guion retoma la posición. (E2E simulado + prueba real del usuario, D-031)

### QA
- [x] Tests unitarios de la máquina de estados; prueba E2E con audio remoto y micrófono simultáneos. (12 unitarios, 3 E2E simulados y prueba real con micrófono y loopback, D-031)

---

## Fase 8 — MVP release · Estado: completada (validaciones reales diferidas, D-034)

**Objetivo:** versión instalable y verificada.
**Spec relacionada:** SPEC §7, §8, §9, §10.

### Tareas
- [x] Revisión de privacidad: opt-in de historial, retención y borrado, sin audio guardado, logs redaccionados. (Sin historial por decisión del usuario; «Borrar todos mis datos»; D-032)
- [x] Mostrar proveedor externo y datos transferidos.
- [x] Atajos configurables y validados contra colisiones. (Avisos de Zoom y Teams verificados en su documentación; D-032)
- [ ] QA prolongado: sesión de 60 min (CPU/RAM, colas, pérdidas). (Simulada OK: 57,6 min sin pérdidas; métricas de CPU/RAM en el log; falta la sesión real, D-033)
- [x] Instalador Windows. (NSIS español/inglés + MSI es-ES; falta la verificación manual de instalación y desinstalación)

### Criterios de cierre
- [ ] Instalación limpia, sesión completa y desinstalación verificadas. (diferido a la prueba final, D-034)
- [ ] Metas de SPEC §9 medidas y documentadas (alcanzadas o con plan de ajuste). (Tabla y plan en D-033; faltan la primera respuesta y los 60 min reales)

### QA
- [ ] Batería completa de SPEC §10. (unitarios, integración, regresión, seguridad y rendimiento simulado OK; E2E Windows diferido, D-034)

---

## Fase 9 — V1.1 Documentos y RAG · Estado: pendiente

**Spec relacionada:** SPEC §5.7.

### Tareas
- [ ] Importación TXT/MD, DOCX, PDF con texto y PPTX (páginas, diapositivas, notas).
- [ ] Validaciones de seguridad (tamaño, MIME, zip bombs, rutas).
- [ ] Chunks con metadatos y búsqueda SQLite FTS5; embeddings solo tras evaluar.
- [ ] Respuestas con citas documento/página/diapositiva.
- [ ] Generación de guion desde documentos (presupuesto = minutos × ppm × 0.90).
- [ ] Autorización antes de enviar documentos a IA; exclusión y borrado.

### Criterios de cierre
- [ ] Respuestas con citas verificables; importación y eliminación de documentos.

---

## Fase 10 — V1.2 Ensayo y analítica · Estado: pendiente

**Spec relacionada:** SPEC §5.8.

### Tareas
- [ ] Simulación de preguntas; métricas de ritmo, pausas, muletillas, cobertura y duración por sección.
- [ ] Separar métricas calculadas de valoraciones generadas por IA; exportar informe.

### Criterios de cierre
- [ ] Informe reproducible con métricas y sus límites.

---

## Fase 11 — Futuro · Estado: pendiente

**Spec relacionada:** SPEC §13.

- [ ] Integraciones oficiales (Zoom RTMS), macOS/Linux (adaptador de captura propio), SaaS AWS.
- Criterio: diseños y pruebas independientes por plataforma. No implementar sin validar demanda y registrar la decisión.
