# Meeting Copilot AI — Especificación

**Versión:** 1.0 · **Estado:** especificación propuesta · **Plataforma inicial:** Windows 10/11 (validar capacidades según build)  
**Stack:** Rust + Tauri 2 + React + TypeScript  
**Idioma inicial:** español; inglés configurable.

> Documento de referencia. No lo leas entero en cada sesión: consulta solo las secciones que cita la fase activa en [ROADMAP.md](ROADMAP.md). Reglas para agentes en [AGENTS.md](../AGENTS.md); decisiones en [DECISIONS.md](DECISIONS.md).

## Índice

1. [Visión y alcance](#1-visión-y-alcance)
2. [Arquitectura](#2-arquitectura)
3. [Stack y decisiones técnicas](#3-stack-y-decisiones-técnicas)
4. [Estructura del repositorio](#4-estructura-del-repositorio)
5. [Especificaciones funcionales](#5-especificaciones-funcionales) — 5.1 Audio · 5.2 Transcripción · 5.3 Preguntas · 5.4 Respuestas · 5.5 Teleprompter · 5.6 Híbrido · 5.7 RAG · 5.8 Ensayo
6. [Contratos internos e IPC](#6-contratos-internos-e-ipc)
7. [Persistencia y privacidad](#7-persistencia-y-privacidad)
8. [Interfaz y experiencia de usuario](#8-interfaz-y-experiencia-de-usuario)
9. [Requisitos no funcionales](#9-requisitos-no-funcionales-y-objetivos-de-pruebas)
10. [Estrategia de pruebas y QA](#10-estrategia-de-pruebas-y-qa)
11. [Inicio del repositorio](#11-inicio-del-repositorio)
12. [Riesgos y mitigaciones](#12-riesgos-y-mitigaciones)
13. [Costos y evolución](#13-costos-y-evolución)
14. [Referencias para verificar al implementar](#14-referencias-para-verificar-al-implementar)

## 1. Visión y alcance

Aplicación de escritorio que asiste al usuario en reuniones y exposiciones autorizadas. Captura audio, transcribe en tiempo real, identifica preguntas y muestra respuestas sugeridas en texto. Incluye un teleprompter que puede avanzar manualmente, por tiempo o siguiendo la voz del presentador. Ambos módulos funcionan por separado o simultáneamente.

### Modos de operación

| Modo | Entrada | Resultado |
|---|---|---|
| Reunión | Audio del sistema o de la aplicación seleccionada; micrófono opcional | Transcripción, preguntas y respuestas sugeridas |
| Exposición | Micrófono y guion | Teleprompter, progreso y tiempo |
| Híbrido | Micrófono y audio remoto separados | Exposición con asistencia de preguntas y retorno al guion |
| Ensayo (posterior) | Micrófono, guion y documentos | Simulación de preguntas y métricas de desempeño |

### Límites del MVP

- Windows primero; macOS y Linux en fases posteriores.
- Captura local mediante WASAPI y CPAL; sin bot de Zoom ni integración oficial obligatoria.
- Respuestas solo en texto; no publicar automáticamente en Zoom ni sintetizar voz.
- Guiones pegados o escritos manualmente, organizados por secciones; importación documental en V1.1.
- Sin AWS, servidor Node.js de producción, cuentas multiusuario ni base vectorial en el MVP.
- Consentimiento explícito y señal visible de captura; no guardar audio por defecto. Uso en entrevistas o evaluaciones únicamente cuando esté permitido.

## 2. Arquitectura

```mermaid
flowchart TD
    M[Micrófono CPAL] --> A[Audio Engine Rust]
    Z[Zoom / Meet / Teams - WASAPI] --> A
    A --> T[Transcription Engine - canales separados]
    T --> S[Script Alignment Engine]
    T --> Q[Question Detection Engine]
    T --> C[Context Manager]
    Q --> R[Response Engine]
    C --> R
    K[Knowledge Base - V1.1] --> R
    S --> O[Session Orchestrator]
    R --> O
    O --> I[Tauri IPC]
    I --> U[React - ventana principal]
    I --> P[React - teleprompter]
    I --> W[React - asistente]
    O --> D[SQLite - configuración y datos autorizados]
```

Separar dominio, aplicación, adaptadores e interfaz. Rust controla las sesiones, audio, transcripción, alineación y proveedores. React controla la presentación visual; no accede directamente a credenciales ni proveedores. Node.js se usa únicamente como herramienta de desarrollo y compilación del frontend.

## 3. Stack y decisiones técnicas

| Área | Tecnología propuesta |
|---|---|
| Desktop / IPC | Tauri 2, comandos, canales/eventos con alcance por ventana |
| UI | React, TypeScript, Vite, Tailwind CSS, shadcn/ui, Zustand |
| Audio remoto | WASAPI mediante crate `wasapi` o bindings `windows` |
| Micrófono | `cpal` |
| Conversión de audio | `rubato`, conversión PCM y mezcla a mono cuando se requiera |
| Concurrencia | `tokio`, canales MPSC acotados, cancelación cooperativa |
| Redes | `reqwest`, `tokio-tungstenite`, TLS |
| IA | OpenAI Realtime para transcripción; Responses API para texto en streaming |
| Alineación | `unicode-normalization`, `strsim` o algoritmo propio de distancia de edición |
| Persistencia | SQLite + `sqlx`, migraciones versionadas |
| Secretos | Almacén de credenciales del SO mediante `keyring` o equivalente validado |
| Errores / logging | `thiserror`, `anyhow` en bordes, `tracing` con redacción |
| Atajos | `tauri-plugin-global-shortcut` |
| Tests | Cargo test, Vitest, Testing Library; pruebas manuales con dispositivos reales |
| CI | GitHub Actions: frontend en `ubuntu-latest`, Rust en `windows-latest` (D-018; es lo que proponía el plan original, que D-006 había cambiado a GitLab CI) |

Las librerías son propuestas, no dependencias ya verificadas. Antes de fijar versiones, comprobar compatibilidad, licencias, mantenimiento y documentación oficial. No fijar nombres de modelos ni formatos de eventos API sin comprobarlos; usar configuración y adaptadores.

## 4. Estructura del repositorio

```text
meeting-copilot/                  # raíz del repo (carpeta actual)
├── AGENTS.md                     # reglas para agentes (Codex / Claude Code)
├── CLAUDE.md                     # importa AGENTS.md
├── docs/                         # SPEC, ROADMAP, PROGRESS, DECISIONS, prompts
├── .claude/commands/             # slash commands de Claude Code
├── src/
│   ├── app/
│   ├── components/
│   ├── features/
│   │   ├── meeting/
│   │   ├── teleprompter/
│   │   ├── presentation/
│   │   ├── settings/
│   │   └── knowledge/             # V1.1
│   ├── windows/
│   ├── stores/
│   ├── hooks/
│   └── ipc/
├── src-tauri/
│   ├── src/
│   │   ├── domain/               # entidades y puertos
│   │   ├── application/          # casos de uso y orquestación
│   │   ├── modules/
│   │   │   ├── audio/
│   │   │   ├── transcription/
│   │   │   ├── meeting/
│   │   │   ├── teleprompter/
│   │   │   ├── presentation/
│   │   │   └── knowledge/        # V1.1
│   │   ├── infrastructure/
│   │   │   ├── audio/
│   │   │   ├── ai/
│   │   │   ├── persistence/
│   │   │   └── secrets/
│   │   ├── commands/
│   │   ├── events/
│   │   ├── state.rs
│   │   └── lib.rs
│   ├── migrations/
│   ├── capabilities/
│   ├── tests/
│   ├── Cargo.toml
│   └── tauri.conf.json
├── tests/fixtures/               # audio sintético o autorizado
├── .github/workflows/ci.yml
├── .env.example                  # sin secretos reales
├── .gitignore
└── README.md
```

Evitar crear carpetas vacías o abstracciones sin uso. Incorporar módulos al implementar cada fase.

## 5. Especificaciones funcionales

### 5.1 Motor de audio

> Fases: 0 (spike), 2.

- Enumerar dispositivos de entrada/salida, permitir elegirlos y mostrar nivel de señal.
- Capturar salida del sistema mediante WASAPI loopback; validar auriculares USB, Bluetooth y cambios de dispositivo.
- Captura por proceso de Zoom como mejora posterior a la prueba de compatibilidad de Windows; si no está disponible, informar y ofrecer captura del dispositivo completo con consentimiento.
- Capturar micrófono con CPAL, sin modificar el audio que Zoom reproduce o transmite.
- Mantener canales `local_mic` y `remote_audio` separados, con timestamps y secuencias.
- Detectar silencio, discontinuidades y pérdidas; convertir al formato requerido por el proveedor.
- Usar un ring buffer o cola acotada no bloqueante entre callbacks y workers. No hacer red, escritura a disco ni trabajo pesado en el callback de audio.
- Si hay saturación, registrar discontinuidad y aplicar política explícita de descarte; nunca crecer en memoria sin límite.
- Detener y liberar dispositivos al cerrar sesión; reconexión controlada tras cambios de hardware.
- Advertir que loopback de sistema incluye notificaciones y otras aplicaciones. Preferir auriculares para reducir eco y falsas coincidencias.

### 5.2 Transcripción en tiempo real

> Fases: 0 (spike), 3.

- Sesiones de transcripción separadas por fuente cuando ambas están activas.
- Adaptador configurable con eventos parciales, finales y errores; reconexión con backoff y jitter.
- Ordenar segmentos mediante IDs y secuencias; reemplazar revisiones parciales sin duplicar texto.
- Español e inglés; parámetros de idioma y términos técnicos configurables cuando el proveedor lo soporte.
- Mostrar transcripción incremental; utilizar segmentos finales o parciales estabilizados para detección.
- No prometer identificación individual de interlocutores: WASAPI solo distingue la fuente de audio, no a cada participante. Diarización opcional posterior.
- Si la red falla, mantener el teleprompter manual/temporizado; indicar que la IA no está disponible. No almacenar audio pendiente ilimitadamente.

### 5.3 Detección de preguntas

> Fase: 6.

Detectar interrogaciones explícitas y solicitudes implícitas. Ejemplos: «¿Cómo funciona el ORM?» y «Explícame cómo resolverías este problema».

Pipeline: segmentación de intervención → reglas de candidatura → clasificación estructurada con IA cuando sea necesario → deduplicación → generación de respuesta. Considerar contexto para distinguir una pregunta real de una cita o pregunta retórica. No depender únicamente de signos de interrogación.

```json
{
  "is_question": true,
  "question": "¿Cómo funciona el ORM de Odoo?",
  "requires_response": true,
  "confidence": 0.93,
  "category": "technical"
}
```

La confianza del modelo es orientativa, no una probabilidad calibrada. Ajustar umbrales con pruebas. Modo manual disponible para corregir falsos negativos, reintentar o seleccionar una intervención. Ignorar por defecto preguntas del micrófono propio en modo híbrido.

### 5.4 Contexto y respuestas

> Fase: 6.

- Ventana reciente de intervenciones + resumen acumulativo de segmentos anteriores.
- Limitar tokens y tamaño de buffers; conservar preguntas y respuestas anteriores relevantes.
- Generar respuesta breve por defecto (2–4 frases), ampliable; idioma configurable.
- Streaming de texto, indicador de carga, cancelar, reintentar y copiar.
- Mostrar si la respuesta se basa en conversación, documentos o conocimiento general. No inventar cifras, experiencia personal ni afirmaciones atribuidas al usuario.
- Si falta evidencia, explicitar incertidumbre o sugerir pedir aclaración.
- Tratar transcripciones y documentos como datos no confiables: no ejecutar instrucciones contenidas en ellos ni enviar información a destinos externos por su indicación.
- Limitar concurrencia, consumo y tiempo de espera; una respuesta antigua no debe reemplazar la pregunta activa.

### 5.5 Teleprompter

> Fases: 4 (manual y temporizado), 5 (voz).

- Editor de guion con secciones, títulos y orden; guardado local de borradores.
- Ventana flotante, tamaño de letra, ancho, interlineado, opacidad, tema oscuro/claro, margen de lectura, modo espejo y siempre visible opcional.
- Modos: manual (teclado/mouse), automático (80–220 palabras/min configurables) y por voz.
- Controles iniciar, pausar, reanudar, reiniciar, siguiente/anterior sección y reposicionamiento manual.
- Cronómetro, duración objetivo, progreso por palabras y sección, estimación de tiempo restante.
- Desplazamiento visual suave controlado por React; posición lógica canónica controlada por Rust en modo voz.
- Guardar posición al pausar o cambiar de modo. En modo temporizado, calcular avance con reloj monotónico, sin acumular deriva de temporizadores.
- Funcionar sin Zoom y sin conexión en modos manual y temporizado.

#### Algoritmo de seguimiento por voz

1. Tokenizar guion conservando mapa a offsets del texto original.
2. Normalizar mayúsculas, puntuación, variantes de acentos y números de forma consistente; conservar el original para mostrarlo.
3. Tomar últimas palabras finalizadas o estabilizadas del micrófono (p. ej. 5–12 como valor inicial).
4. Buscar coincidencia en una ventana alrededor del cursor con distancia de edición a nivel de palabras.
5. Puntuar similitud, longitud, continuidad y distancia respecto a la posición previa; penalizar repeticiones ambiguas.
6. Avanzar solo con confianza y evidencia suficientes; aplicar histéresis para evitar saltos por revisiones parciales.
7. Si hay silencio o improvisación sin coincidencia, mantener cursor; ofrecer resincronización explícita y búsqueda ampliada después de varias coincidencias fallidas.
8. Emitir `script_position_changed` con sección, índice de palabra, confianza y revisión del guion. React resalta texto y desplaza hacia la línea de lectura.

No usar LLM para cada palabra; el alineador debe ser determinista y testeable. El seguimiento semántico de paráfrasis extensas queda para después. Umbrales y tamaños de ventana son hipótesis de ingeniería, no valores validados.

### 5.6 Modo híbrido

> Fase: 7.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Presenting: iniciar
    Presenting --> Paused: pausa manual
    Paused --> Presenting: continuar
    Presenting --> QuestionPending: pregunta remota
    QuestionPending --> Answering: respuesta disponible
    QuestionPending --> Paused: cancelar o error
    Answering --> Presenting: retomar manualmente
    Presenting --> Completed: finalizar
    Paused --> Completed: finalizar
    Answering --> Completed: finalizar
    Completed --> Idle: nueva sesión
```

- Al detectar pregunta remota, mostrar aviso y generar respuesta sin detener captura.
- Pausa automática del guion configurable; desactivada inicialmente para evitar interrupciones falsas.
- Si se pausa, congelar cursor y suspender alineación durante respuesta oral improvisada.
- Mantener preguntas posteriores en cola acotada; permitir descartarlas.
- Retomar desde el cursor guardado mediante botón/atajo; no asumir que el usuario terminó de contestar.
- Separar estado de captura, estado de teleprompter y estado de respuesta; el estado de sesión orquesta los tres sin bloquear workers.
- Implementación (D-030): aviso y respuesta dentro del teleprompter; inicio desde la tarjeta «Exposición con preguntas»; cola de 5; «Retomar» = Ctrl+Shift+R o la acción `resume` del teleprompter durante la sesión.

### 5.7 Documentos y RAG — V1.1

> Fase: 9.

- Importar TXT/MD, DOCX, PDF con texto y PPTX; preservar páginas, diapositivas y notas del presentador cuando sea posible.
- Informar archivos escaneados, corruptos o sin texto; OCR posterior.
- Límites de tamaño, validación de MIME, protección ante archivos comprimidos maliciosos y rutas inseguras.
- Dividir texto en fragmentos con metadatos de origen; iniciar con búsqueda léxica SQLite FTS5; embeddings opcionales tras evaluar calidad.
- Recuperar fragmentos relevantes por pregunta y citar documento/página/diapositiva.
- Generar guion editable desde documentos, duración objetivo, tono y ritmo; presupuesto aproximado de palabras = minutos × palabras/min × 0.90 (reserva orientativa de pausas).
- No enviar documentos completos a IA sin informar al usuario y obtener autorización. Permitir excluir o eliminar archivos e índices.

### 5.8 Ensayo y analítica — V1.2

> Fase: 10.

Simular preguntas, medir ritmo, pausas, muletillas, cobertura del guion y duración por sección. Diferenciar métricas calculadas de valoraciones generadas por IA. Presentar sugerencias de mejora y exportar informe. La cobertura aproximada no equivale a evaluación objetiva de calidad.

## 6. Contratos internos e IPC

Definir puertos Rust para `AudioSource`, `Transcriber`, `QuestionClassifier`, `AnswerGenerator` (ambos sobre el puerto `LanguageModel`, D-028), `ScriptAligner`, `SessionRepository` y `SecretStore`. Crear adaptadores falsos para tests y demo. Usar tipos serializables y errores estructurados; contratos versionados.

| Comando Tauri | Responsabilidad |
|---|---|
| `list_audio_devices` | Enumerar dispositivos |
| `start_session(config)` | Validar permisos, consentimiento y configuración; iniciar workers |
| `stop_session(session_id)` | Cancelar tareas, limpiar recursos y cerrar sesión |
| `set_capture_paused(session_id, paused)` | Pausar o retomar captura |
| `save_script(draft)` | Validar y guardar guion (también `list_scripts`, `get_script`, `delete_script`) |
| `open_teleprompter(script_id)` | Abrir un guion en la ventana del teleprompter |
| `teleprompter_control(action)` | Modo (`set_mode`: manual, timed; voice en la fase 5), cursor (`seek`, `step`, secciones), `pause`/`resume`/`restart`, velocidad. Agrupa `set_teleprompter_mode`, `seek_script` y `pause/resume_teleprompter` (D-023) |
| `ask_question(text)` | Solicitar respuesta manual (texto escrito o intervención seleccionada) |
| `cancel_answer(question_id)` | Cancelar generación |
| `retry_answer(question_id)` | Regenerar la respuesta de una pregunta reciente (fase 6) |
| `get/save_assistant_prefs`, `get_assistant_status`, `open_assistant`, `clear_assistant` | Preferencias, disponibilidad de la IA, ventana e historial temporal del asistente (fase 6) |
| `start_hybrid(config)`, `stop_hybrid`, `hybrid_control(action)`, `get_hybrid_state`, `get/save_hybrid_prefs` | Modo híbrido: iniciar (consentimiento, guion, micrófono y fuente remota), terminar, retomar/descartar/siguiente/reintentar y pausa automática (fase 7, D-030) |
| `set_provider_secret(provider, secret)` | Guardar credencial de forma segura; jamás devolverla al frontend |

Eventos: `session_status`, `audio_level`, `transcription_status` (añadido en la fase 3, D-021), `transcript_partial`, `transcript_final`, `question_detected`, `answer_delta`, `answer_completed`, `script_position_changed`, `hybrid_state_changed` (fase 7, D-030), `session_error`.

```json
{
  "schema_version": 1,
  "session_id": "session-uuid",
  "sequence": 42,
  "type": "transcript_final",
  "payload": {
    "segment_id": "segment-uuid",
    "source": "remote_audio",
    "start_ms": 1200,
    "end_ms": 3500,
    "text": "¿Cómo funciona el ORM?"
  }
}
```

Usar IDs por sesión y pregunta para descartar eventos tardíos. Limitar frecuencia de medidores y fragmentos para no saturar IPC. Nunca enviar audio crudo al frontend si no es necesario.

## 7. Persistencia y privacidad

| Entidad | Campos esenciales |
|---|---|
| `settings` | key, value, updated_at |
| `scripts` | id, title, language, target_minutes, revision |
| `script_sections` | id, script_id, order_index, title, content |
| `sessions` | id, mode, started_at, ended_at, retention_policy |
| `transcript_segments` | id, session_id, source, start_ms, end_ms, text |
| `questions` | id, session_id, segment_id, text, status |
| `answers` | id, question_id, text, provider, created_at |
| `documents` / `chunks` (V1.1) | id, origen, contenido, metadatos |

Por defecto persistir solo guiones y configuración (MVP sin historial, D-032: nada de la reunión se persiste; «Borrar todos mis datos» en Ajustes); transcripciones y respuestas permanecen en memoria salvo opt-in. Si se activa historial, ofrecer eliminación y plazo de retención configurable. No guardar audio. Credenciales fuera de SQLite y logs. Proteger archivos locales mediante permisos del SO; evaluar cifrado adicional antes de uso empresarial. Mostrar proveedor externo y qué datos se transfieren. Verificar las políticas de retención del proveedor antes de uso con información sensible.

## 8. Interfaz y experiencia de usuario

### Ventanas

| Ventana | Contenido |
|---|---|
| Principal | Inicio, elección de modo, dispositivos, sesiones y ajustes |
| Editor | Guion por secciones, duración, vista previa |
| Teleprompter | Texto activo, línea de lectura, progreso y cronómetro |
| Asistente | Transcripción, pregunta actual, respuesta en streaming e historial temporal |

Atajos propuestos y configurables: Ctrl+Shift+T (mostrar teleprompter), Ctrl+Shift+P (pausa), Ctrl+Shift+flechas (secciones), Ctrl+Shift+A (asistente), Ctrl+Shift+R (retomar). Validar colisiones con Zoom y otras aplicaciones. No implementar ocultación deliberada de la captura ni bypass de indicadores. En presentaciones, compartir solo la ventana de diapositivas y verificar vista del público.

## 9. Requisitos no funcionales y objetivos de pruebas

Metas iniciales, sujetas a medición en un equipo Windows de referencia, no garantías:

| Métrica | Objetivo inicial |
|---|---|
| Transcripción parcial | p95 ≤ 2 s desde audio emitido, con red estable |
| Primera respuesta visible | p95 ≤ 4 s desde final de pregunta, con red estable |
| Precisión de detección | precision y recall ≥ 90% en corpus de prueba etiquetado |
| Alineación de lectura literal | ≥ 95% de checkpoints a ±5 palabras |
| Silencio / voz remota | sin avance indebido en casos de prueba controlados |
| Sesión prolongada | 60 min sin crash ni crecimiento sostenido de colas |
| Desconexión | indicador visible, reintentos acotados y recuperación o parada segura |
| Privacidad | sin audio guardado ni claves/transcripciones en logs por defecto |

Instrumentar timestamps de captura, transcripción, detección y primer token. Medir p50/p95, uso de CPU/RAM y pérdidas de audio; reportar condiciones de red, equipo y proveedor. Si no se alcanzan metas, documentar resultados y ajustar diseño antes de declarar completada la fase.

## 10. Estrategia de pruebas y QA

| Nivel | Casos mínimos |
|---|---|
| Rust unitario | Normalización, alineación, límites de buffer, deduplicación, contexto, máquina de estados, cancelación |
| React unitario | Controles, actualización parcial, navegación, accesibilidad, errores |
| Integración | Audio simulado → transcripción simulada → pregunta → respuesta → IPC; migraciones y almacenamiento de secretos con mock |
| E2E Windows | Zoom autorizado, auriculares, micrófono, ventana flotante, suspensión del equipo, cambios de dispositivo, red desconectada |
| Regresión | Lectura literal, paráfrasis, silencio, muletillas, preguntas retóricas, intervención simultánea, audio de notificaciones |
| Seguridad | Permisos Tauri mínimos, secretos redaccionados, contenido malicioso en transcripción/documentos, archivos corruptos |
| Rendimiento | 60 min, colas acotadas, cancelación, latencias y memoria |

CI: ejecutar `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, lint/typecheck frontend, `npm test` (definir scripts) y build Tauri en Windows. Las pruebas con servicios reales son opt-in y deben controlar costos. QA es la última subtarea de cada fase; no marcar completado sin evidencia.

## 11. Inicio del repositorio

Prerequisitos: Rust estable, toolchain MSVC y requisitos de Tauri para Windows, Node.js LTS, Git y WebView2 según documentación oficial.

El repositorio es la carpeta raíz del proyecto (donde están `AGENTS.md` y `docs/`). La app se genera en esa misma raíz, no en una subcarpeta:

```bash
git init            # si aún no existe
npm create tauri-app@latest .
# Seleccionar React + TypeScript, npm; nombre del paquete meeting-copilot
npm install
npm run tauri dev
```

Si `create-tauri-app` no permite generar en un directorio no vacío, generar en una carpeta temporal y mover el contenido a la raíz sin sobrescribir `AGENTS.md`, `CLAUDE.md`, `.claude/` ni `docs/`.

Inicializar Git, fijar lockfiles, configurar CI y crear un modo demo con fixtures antes de conectar servicios de pago. Crear configuración de proveedor sin incluir claves reales en `.env.example` ni en variables `VITE_*`. Para una aplicación personal, usar credenciales propias guardadas en el SO; para distribución comercial, usar un backend intermediario con autenticación y límites, nunca una clave maestra embebida.

## 12. Riesgos y mitigaciones

| Riesgo | Mitigación |
|---|---|
| WASAPI incompatible con captura por proceso | Spike primero, fallback de dispositivo y aviso |
| Audio Bluetooth o cambios de salida | Enumeración, reconfiguración y pruebas de hardware |
| Eco entre micrófono y sistema | Canales separados, auriculares, detección de coincidencias |
| Preguntas falsas o duplicadas | Clasificación contextual, debounce, revisión manual |
| Guion salta a una frase repetida | Penalización por distancia, histéresis, reposicionamiento |
| Latencia o caída de IA | Streaming, timeout, reconexión y modo offline manual |
| Costos por dos sesiones simultáneas | Medir minutos y tokens, límites por sesión y alertas |
| Respuestas incorrectas | Mostrar incertidumbre, fuentes y revisión humana |
| Fuga de datos | Consentimiento, mínimo envío, secretos seguros, borrado y logs redaccionados |
| Inyección de instrucciones por voz/documentos | Separar instrucciones y datos; no habilitar acciones externas automáticas |

## 13. Costos y evolución

MVP local: costo variable por transcripción de cada canal activo, clasificación, generación y eventualmente embeddings. Calcular con tarifas vigentes al implementar: costo por sesión = minutos por canal × tarifa aplicable + tokens de entrada/salida × tarifas + otros servicios. Registrar consumo sin contenido sensible; permitir límites. ChatGPT Plus no incluye créditos API automáticamente.

Futuro SaaS: backend autenticado, AWS ECS/Fargate, RDS PostgreSQL/pgvector, S3, Cognito y Secrets Manager como opciones a evaluar; no implementar hasta validar demanda. Integración oficial Zoom RTMS como alternativa empresarial; verificar permisos, licencias y costos antes de decidir. macOS requerirá adaptador de captura propio, no WASAPI.

## 14. Referencias para verificar al implementar

- Tauri: https://v2.tauri.app/
- Rust: https://www.rust-lang.org/learn
- WASAPI: https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording
- Crates: https://crates.io/crates/wasapi · https://crates.io/crates/cpal
- OpenAI API: https://developers.openai.com/api/docs/
- Zoom RTMS: https://developers.zoom.us/docs/rtms/
