# Flujo: empezar o continuar la siguiente fase

Argumento opcional: número de fase o tarea concreta. Si no se indica, usa la fase activa de PROGRESS.md o, si no hay, la primera fase `pendiente` de ROADMAP.md.

1. **Situarse.** Lee `docs/PROGRESS.md`. Identifica la fase objetivo y lee **solo** su sección en `docs/ROADMAP.md`.
2. **Comprobar dependencias.** Si la fase anterior no está `completada`, detente y avísalo al usuario en lugar de seguir.
3. **Leer la spec necesaria.** Lee las secciones de `docs/SPEC.md` que cita la fase ("Spec relacionada") y las decisiones relevantes de `docs/DECISIONS.md`.
4. **Inspeccionar el entorno.** Revisa el estado del repo (`git status`, rama actual), herramientas instaladas (Rust, Node, toolchain MSVC) y lo ya implementado. No asumas nada.
5. **Rama.** Si la fase no tiene rama, créala: `fase-N-nombre-corto`. Si existe, cámbiate a ella.
6. **Desglose.** Propón al usuario la lista de tareas para esta sesión (a partir de las casillas sin marcar), con los criterios de aceptación de cada una y lo que requerirá hardware o credenciales reales. Si hay decisiones abiertas que bloquean (p. ej. proveedor de IA), pregunta antes de implementar.
7. **Verificar dependencias externas.** Antes de añadir un crate/paquete o usar una API, comprueba en la documentación oficial versión, licencia y formato. Si eliges algo relevante, registra la decisión (flujo `log-decision.md`).
8. **Implementar tarea a tarea.** Para cada tarea: código + tests, ejecuta los tests, marca `[x]` en ROADMAP.md solo si pasó. Si solo se validó con mocks, deja `[ ]` con la nota `(mock OK, falta validación real)`. Commit de una línea por unidad lógica (`[TAG] modulo: descripción`).
9. **Actualizar estado.** Pon la fase `en curso` en ROADMAP.md (tabla resumen y cabecera) y actualiza `docs/PROGRESS.md`: fase activa, rama, hecho, siguiente paso, bloqueos, pendiente de validación real.
10. **Informe al usuario.** Archivos tocados, comandos ejecutados con sus resultados reales, lo que falta y la próxima tarea. Si todos los criterios de cierre parecen cumplidos, sugiere el flujo `close-phase.md`.

No implementes tareas de otras fases. No hagas push salvo que el usuario lo pida o se esté cerrando la fase.
