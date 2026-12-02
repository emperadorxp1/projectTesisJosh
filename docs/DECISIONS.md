# Registro de decisiones

Formato de cada entrada (añadir al final, numeración correlativa; no borrar entradas, marcar como `Sustituida por D-XXX` si cambian):

```
## D-XXX — Título · AAAA-MM-DD · Estado: Aceptada | Pendiente | Sustituida por D-YYY
**Contexto:** por qué hace falta decidir.
**Decisión:** qué se decide (o, si está pendiente, qué hay que averiguar).
**Consecuencias:** qué implica; qué cambia en SPEC/ROADMAP.
```

---

## Decisiones tomadas en el plan inicial

## D-001 — Rust como núcleo y React como interfaz · 2026-12-02 · Estado: Aceptada
**Contexto:** la app necesita audio de baja latencia, gestión de credenciales y orquestación concurrente.
**Decisión:** Rust controla sesiones, audio, transcripción, alineación y proveedores. React solo presenta y nunca accede a credenciales ni proveedores. Node.js solo como herramienta de desarrollo del frontend.
**Consecuencias:** no introducir backend Node.js, Python ni AWS sin una nueva decisión registrada.

## D-002 — MVP solo Windows y sin infraestructura cloud propia · 2026-12-02 · Estado: Aceptada
**Contexto:** reducir riesgo y alcance del MVP.
**Decisión:** Windows primero (WASAPI + CPAL). Sin AWS, servidor de producción, cuentas multiusuario ni base vectorial en el MVP. Sin bot de Zoom.
**Consecuencias:** macOS/Linux y SaaS quedan para la fase 11.

## D-003 — Privacidad por defecto · 2026-12-02 · Estado: Aceptada
**Contexto:** se captura audio de terceros.
**Decisión:** consentimiento explícito e indicador visible de captura; no guardar audio; persistir solo guiones y configuración; transcripciones y respuestas en memoria salvo opt-in; credenciales en el almacén del SO, nunca en SQLite ni logs.
**Consecuencias:** cualquier historial requiere opt-in, retención configurable y borrado.

## D-004 — Alineador de guion determinista, sin LLM · 2026-12-02 · Estado: Aceptada
**Contexto:** el teleprompter por voz debe ser rápido, barato y testeable.
**Decisión:** alineación por distancia de edición a nivel de palabra con histéresis; no usar LLM por palabra. Paráfrasis semántica queda para después.
**Consecuencias:** umbrales y tamaños de ventana son hipótesis a validar en la fase 5.

## D-005 — Respuestas solo en texto · 2026-12-02 · Estado: Aceptada
**Contexto:** evitar acciones automáticas en la reunión.
**Decisión:** no publicar automáticamente en Zoom ni sintetizar voz. Transcripciones y documentos son datos no confiables: no ejecutar instrucciones contenidas en ellos.
**Consecuencias:** ninguna acción externa automática en el MVP.

## D-006 — Repositorio en GitLab y CI con GitLab CI · 2026-12-02 · Estado: Pendiente
**Contexto:** el plan original proponía GitHub Actions, pero el flujo de trabajo del usuario usa GitLab (MR desde GitLab).
**Decisión:** usar GitLab CI (`.gitlab-ci.yml`) con runner Windows para el empaquetado. Pendiente confirmar disponibilidad de runner Windows (compartido o propio).
**Consecuencias:** SPEC §3 y §4 actualizados a GitLab CI.

---

## Decisiones pendientes (del plan original, §17)

## D-007 — Versión/build de Windows y hardware de audio · 2026-12-02 · Estado: Aceptada (parcial)
**Contexto:** la fase 0 debe registrar el entorno real.
**Decisión:** entorno de referencia:
- Windows 11 25H2, build 26200.9974. Rust 1.100.1 (`stable-x86_64-pc-windows-msvc`), VS 2022 Build Tools (C++), Node 24.11.1, npm 11.6.2, Git 2.52, WebView2 presente.
- Salidas WASAPI: Logitech G733 (predeterminada, **44 100 Hz, 8 canales**, float 32), HyperX Quadcast, S/PDIF, monitores NVIDIA HDMI/DP (todas 48 kHz estéreo).
- Entradas: HyperX Quadcast (predeterminada, 48 kHz estéreo), Logitech G733 (48 kHz mono), cámara USB (48 kHz estéreo). cpal (host WASAPI) ve las mismas entradas, en f32.
**Consecuencias:** la cadena de audio no puede asumir 48 kHz ni estéreo: hay que remuestrear y mezclar a mono antes del proveedor. **Pendiente:** confirmar la captura real (loopback y micrófono) y si la captura por proceso funciona con Zoom en este build.

## D-008 — Proveedor de IA: modelo, eventos, tarifas y retención · Estado: Pendiente (proveedor elegido)
**Decisión:** OpenAI, como propone el plan (decidido por el usuario el 2026-12-02). Todavía no hay API key, así que la transcripción del spike usa un `MockTranscriber`. Antes de integrarlo: verificar en la documentación oficial el modelo de transcripción en tiempo real, el formato de audio de entrada (frecuencia y codificación), los eventos, las tarifas y la retención. No fijar nada de esto sin verificarlo.

## D-009 — Medición de latencia, precisión de preguntas y alineación · Estado: Pendiente
**Decisión:** medir con corpus propio autorizado (fases 3, 5 y 6) y registrar resultados.

## D-010 — Nombre comercial y presupuesto por sesión · Estado: Pendiente

## D-011 — Política de historial y requisitos organizacionales de consentimiento · Estado: Pendiente

## D-012 — Alcance de V1.1 · Estado: Pendiente
**Decisión:** aprobar tras completar el MVP (fase 8).

## D-013 — Crates del spike de audio · 2026-12-02 · Estado: Aceptada (para el spike)
**Contexto:** hay que validar las librerías propuestas en SPEC §3 antes de fijarlas.
**Decisión:** versiones vigentes en crates.io: `cpal` 0.18.2 (Apache-2.0), `wasapi` 0.28.0 (MIT), `rtrb` 0.4.1 (MIT/Apache-2.0; cola SPSC sin bloqueo para la cola acotada), `clap` 4.6, `anyhow` 1.0. La API se comprobó leyendo las fuentes y ejemplos del crate publicado. `wasapi` permite loopback del dispositivo (endpoint de salida inicializado en dirección Capture) y loopback por proceso (`AudioClient::new_application_loopback_client`).
**Consecuencias:** se revisarán al empezar la fase 1 (`tokio`, `keyring`, `rubato`, etc.). Ojo: el loopback no recibe eventos cuando no suena nada; el timeout de espera no debe tratarse como error.

