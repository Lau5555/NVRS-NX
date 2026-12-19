# NVRS-NX · cambios de Codex desde b174 hasta b182

Cierre del 19/12/2026. Punto de partida b174 (`76e05177f`). La última versión
verificada en ambas rutas de la SD es **b176**. La rama experimental
[b182-native](https://github.com/Lau5555/NVRS-NX/tree/b182-native) compiló
en CI y quedó en la PC. **b182 sigue sin instalar ni probar en consola.**
La Switch quedó fuera de disponibilidad. No hay tareas de instalación activas.

## Qué cambió y quién lo hizo

Codex hizo las integraciones, las adaptaciones locales, los diagnósticos,
las pruebas indicadas y la documentación. Las conversiones de phaseone y los
arreglos de Havok del PR #70 son trabajo de sus autores originales.

| Bloque y commit de código | Intervención de Codex | Resultado y decisión |
|---|---|---|
| b175 · `e47f09731`, `45b006d91` | Integré phaseone hasta `01e425922`. Instrumenté Vorbis y el retorno al bloqueo del motor para localizar los tirones. | En combate se contaron 16.654 lecturas sin trabajador disponible. |
| b176 · `61178d6d1` | Implementé la recuperación de hilos terminados en Horizon en `nvswitch/src/compat.rs` y `detached.rs`. | Dos combates sin lecturas por falta de hilo. De 41 tirones en b175 a 17 y 12 en b176. Se conserva instalada. El autoguardado aún ronda un segundo. |
| b177 · `1a8dc795c` | Integré los 104 commits hasta `c3c8b150c` y resolví conflictos en `render/passes.rs` y `shader/mod.rs`. | Frente a b176 perdió 4,2 % en fijo y 3,5 % caminando. Se restauró b176. |
| b178 · `972050d1e` | Separé tiempos por destino virtual en `shader/batch.rs` y agregué [el comparador](scripts/fases_dibujo.py). | Lighting 3.0 concentró 53,48 % del tiempo del slot 0x7c en fijo. |
| b179 · `dc6e784ba` | Añadí despacho por `typed_call!` para Lighting 3.0 detrás de `NVSW_LIGHTING30_DIRECT`. | ABBA de 0/1/1/0 en el mismo binario. +0,86 % fijo y −0,18 % caminando. Queda apagado. |
| b180 · `5e68fef45` | Desglosé diez fases de `constants_with` en `draw/lighting30.rs`. | Luces, mapas y modelo sumaron cerca del 82 % del tiempo de esa función. |
| b181 · `074fc1ace` | Separé cinco intervalos de `light_set_up` y conté las transformaciones por tipo. | Una direccional y cero puntuales en las 231.187 llamadas de las ventanas analizadas de Goodsprings. |
| b182 · `fc51b2fd3` | Integré el [PR #70](https://github.com/phase-1ne/nv-rs/pull/70) completo, todavía abierto. Verifiqué los 31 archivos contra el PR y el NRO y ELF contra sus hashes. | Correcciones de física y animación. [CI Horizon aprobada](https://github.com/Lau5555/NVRS-NX/actions/runs/50548806099). Rendimiento y estabilidad pendientes. |

Los diagnósticos b178, b180 y b181 se activan con `NV_SETUP_TIME=1`.
Los porcentajes de esas funciones tienen denominadores distintos.
Para ver el cambio propio de b182 frente a b181 usar
`git diff fc51b2fd3^1 fc51b2fd3 --stat`. El [registro de sincronización](upstream-sync.md)
detalla los demás PR, los controles de CI y las versiones de las bases.

## Qué quedó fuera

- **Ensayo XY archivado.** Probé 4096 entradas con memoria y llamadas simuladas.
  Retiré el cambio del árbol antes de compilar b182. El parche y la prueba
  quedaron en `~/fnv/medidas/b176-etapas/`. Sin NRO ni resultado de FPS.
- **Render existente.** El port ya usaba `d3d9-stream` → `d3d9-wgpu` →
  `wgpu-dk` → deko3d y `NV_NATIVE_DRAW=1` en las mediciones. Verifiqué que
  `157beb713`, `24c0e5232` y `7cb6280c3` ya estaban en el historial.
- **Render propuesto.** El [PR #21](https://github.com/phase-1ne/nv-rs/pull/21)
  seguía en borrador con conflictos en `97d222ec5`. Su extracción de escenas
  con `NV_NATIVE_RENDERER=1` no está integrada. Sigue vigente la decisión
  del 16/12 de esperar su incorporación a main. Auditarlo no autoriza portarlo.

## Retomar el trabajo

1. Sin consola, revisar el costo de preparar geometrías, estados y materiales
   entre pasadas. Ver [prioridades y propuesta b183–b188](PLAN-HILO-PRINCIPAL.md).
2. Cuando la Switch esté disponible, comparar b181 y b182 con calentamiento y
   ABBA, y revisar apoyo de pies, animaciones y colisiones. Volver a b176 al
   cerrar el ensayo. Seguir [las reglas](reglas.md) y [la guía de consola](AGENTS.md).
3. Los binarios están en `~/fnv/nro/bNNN/`. Las mediciones de b175 a b181,
   el perfil por etapas de b176 y los guiones pendientes de b182 están en
   `~/fnv/medidas/`. Mantener capturas, registros y datos personales fuera de Git.
