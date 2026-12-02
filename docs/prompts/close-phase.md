# Flujo: cerrar la fase activa

1. **Situarse.** Lee `docs/PROGRESS.md` y la sección de la fase activa en `docs/ROADMAP.md`.
2. **Verificación automática.** Ejecuta todos los comandos de verificación de `AGENTS.md` que ya existan en el proyecto. Anota la salida real (resumen de tests pasados/fallidos, warnings). Si algo falla, arréglalo o detén el cierre y explícalo.
3. **Criterios de cierre uno a uno.** Para cada criterio de la fase, indica la evidencia concreta (comando, test, medición, demo manual realizada por el usuario). Si no hay evidencia, el criterio queda sin marcar.
4. **QA.** Completa la subsección QA de la fase. Revisa además: ningún secreto, audio ni transcripción en logs o en el repo; permisos Tauri mínimos; recursos liberados.
5. **Validación real.** Lista explícitamente lo que solo se probó con mocks/fixtures y requiere hardware, credenciales o servicios reales. Si un criterio de cierre exige validación real (p. ej. captura de audio real), la fase **no** se completa hasta que el usuario la confirme.
6. **Documentación.**
   - `docs/ROADMAP.md`: marca casillas y pon la fase `completada` (o `bloqueada` con motivo) en la cabecera y la tabla resumen.
   - `docs/DECISIONS.md`: registra decisiones, limitaciones y mediciones de la fase.
   - `docs/PROGRESS.md`: fase activa → ninguna; siguiente paso → próxima fase; pendiente de validación real actualizado.
   - `AGENTS.md`: actualiza la sección de comandos si cambiaron.
7. **Git.** Commit de una línea (`[DOC] roadmap: cierre fase N` o similar) y push de la rama de la fase. No crees merge request: lo hace el usuario en GitLab.
8. **Informe final** con este formato:

```
## Cierre fase N — <nombre>
**Estado:** completada | bloqueada
**Archivos modificados:** …
**Comandos ejecutados y resultados:** …
**Criterios de cierre:** criterio → evidencia
**Pendiente de validación real:** …
**Limitaciones y riesgos:** …
**Próxima tarea:** …
```

No marques ninguna prueba como aprobada si no se ejecutó.
