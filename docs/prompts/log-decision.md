# Flujo: registrar una decisión

Argumento: descripción de la decisión (si falta, pregúntala al usuario).

1. Lee `docs/DECISIONS.md` y busca si ya existe una entrada sobre el mismo tema (por ejemplo, una decisión `Pendiente`).
   - Si existe y está pendiente: actualízala en su sitio (estado `Aceptada`, fecha de hoy, decisión y consecuencias).
   - Si existe y está aceptada pero cambia: crea una entrada nueva y marca la anterior como `Sustituida por D-XXX`. No borres la antigua.
   - Si no existe: añade una entrada nueva al final con el siguiente número correlativo.
2. Usa el formato del encabezado de DECISIONS.md: contexto, decisión, consecuencias. Sé breve y concreto; si la decisión se basa en documentación externa, cita el enlace oficial.
3. Si la decisión cambia el alcance o un requisito:
   - Edita la sección afectada de `docs/SPEC.md` añadiendo `(modificado por D-XXX)` junto al cambio. No elimines el requisito original en silencio: táchalo con `~~texto~~` o explica el reemplazo.
   - Ajusta las tareas afectadas de `docs/ROADMAP.md` del mismo modo.
4. Si la decisión afecta a las reglas de trabajo o a los comandos, actualiza `AGENTS.md`.
5. Resume al usuario qué entrada se creó o modificó y qué otros archivos cambiaron.
