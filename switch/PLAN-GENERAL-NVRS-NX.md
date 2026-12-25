# NVRS-NX — Plan general hacia un motor nativo y 30 FPS

**Versión del plan:** 21/12/2026; estado al 23/12/2026<br>
**Base experimental:** b241 (b242 y b243 en compilación)<br>
**Referencia estable:** b176<br>
**Objetivo principal:** Fallout: New Vegas jugable a 30 FPS estables en Nintendo Switch, a frecuencias de fábrica, conservando la calidad gráfica y la compatibilidad del juego original.

## 1. Estado actual

Qué está hecho, qué falta y qué se descartó: [resumen del 23/12](PLAN-HILO-PRINCIPAL.md).

Consolidar los planes anteriores de CPU, renderizado deko3d, hilo principal y transición posterior a Phase en una única hoja de ruta.

| Componente | Estado |
|---|---|
| Ejecución ARM64 | Implementada |
| Renderizado deko3d | Funcional, optimización pendiente |
| Dibujo nativo | Plantillas en uso (b210 a b243); faltan transparencias que cambian y medir los esqueletos |
| Audio y recuperación de hilos | Mejorados en b176 |
| Havok y físicas | Integrados, validación pendiente |
| Sincronización con Phase | `main` revisado hasta `a1d13428d` (23/12) |
| Menú rápido e INI | Funcionan en la consola; falta comprobar que un cambio se guarde |
| SaltyNX y overlays | Funcionamiento confirmado por el usuario |
| Caché de shaders | En un solo archivo (b225); quedan tirones por pipelines nuevas |
| Latencia del mando | el usuario lo encontró bien en b229 con tres imágenes; `NVSW_STICK_FRESCO=1` sin medir |
| Traba al arrancar | La b241 se trabó el 24/12. Causa probable: SaltyNX (`NVSW_SALTYNX=0` la evita); arreglo en b248, sin probar |
| Independencia del EXE | Pendiente |
| Migración completa a estructuras de 64 bits | Pendiente |

### Presupuesto de rendimiento

| Hito | Tiempo disponible por cuadro |
|---|---:|
| 12 FPS | 83,33 ms |
| 15 FPS | 66,67 ms |
| 20 FPS | 50,00 ms |
| 25 FPS | 40,00 ms |
| 30 FPS | 33,33 ms |

Los hitos representan objetivos de ingeniería. Cada avance deberá confirmarse en hardware.

## 2. Fase inmediata — Estabilidad y problemas perceptibles

**Prioridad crítica. Builds orientativas b199–b205.**

### 2.1. Validar las versiones existentes

- Mantener b176 como referencia estable.
- Completar las pruebas manuales de las builds disponibles en la SD externa.
- Comparar b196 y b197 en condiciones equivalentes.
- Validar b198 mediante `NVSW_CONST_SPAN=check`.
- Medir el mismo binario con `off/on/on/off` únicamente después de confirmar cobertura y cero diferencias.
- Retomar la comparación b193/b194 cuando esté resuelto el cierre automático.

Las pruebas manuales del usuario podrán continuar independientemente del problema del mando virtual.

### 2.2. Eliminar los tirones por creación de pipelines

La prueba manual de b197 confirmó un bloqueo de 4.477,5 ms, con 4.276 ms empleados en crear dos pipelines.

| Shader de vértices | Shader de píxeles | Tiempo |
|---|---|---:|
| `9fd5157875b6e335` | `a9bb29ee654ba19c` | 2.059,1 ms |
| `61766ceb8cd11428` | `e8b662324d5d94db` | 2.218,5 ms |

**Implementación prevista**

1. Instrumentar las creaciones lentas de pipelines.
2. Separar tiempos de conversión, compilación UAM, acceso a SD, candados y creación gráfica.
3. Verificar el funcionamiento de las cachés existentes.
4. Registrar los estados gráficos que faltan en la preparación inicial.
5. Preparar anticipadamente los pipelines identificados durante cargas seguras.
6. Evaluar compilación anticipada en un trabajador cuando las dependencias del backend lo permitan.

**Validación:** repetir Solar Collection Tower, combate y desplazamiento por exteriores después de reiniciar el juego, conservando la caché.

**Objetivo:** eliminar las pausas repetibles de varios segundos causadas por creación de pipelines y reducir progresivamente las superiores a 100 ms.

### 2.3. Corregir el input delay

La sesión de b197 registró 416 cambios del stick y 388 correlaciones con presentación. En 28 de 37 intervalos con giros predominó el tiempo previo a la lectura del juego.

- Medir por separado HID, XInput, lógica, envío y presentación.
- Identificar dónde se aplaza la lectura del stick durante cuadros largos.
- Revisar `Controls::Poll`, `XControls`, `horizon_window` y la entrega de eventos.
- Evaluar una lectura actualizada del estado analógico inmediatamente antes de consumirlo.
- Preservar pulsaciones breves, gatillos, combinaciones, menús y comportamiento de los controles.
- Evitar introducir cuadros adicionales de retraso.

**Validación:** repetir el interior del video de Fallout, disparar, girar en ambas direcciones y soltar el stick. Comparar también exteriores, combate y Pip-Boy.

El éxito se medirá mediante la reducción de los tiempos internos y la desaparición del giro escalonado observado por el usuario.

## 3. Fase de rendimiento — Reducir el trabajo del hilo principal

**Prioridad alta. Builds orientativas b206–b220.**

**Primer objetivo de rendimiento:** alcanzar 15 FPS sostenidos en la escena exterior de referencia y avanzar hacia 20 FPS.

### 3.1. Preparación de dibujos

Continuar el trabajo iniciado en b178–b190 y b198.

| Orden | Función o sistema | Optimización propuesta |
|---|---|---|
| 1 | `Lighting30Shader::SetupGeometryConstants` | Reducir cálculos repetidos de matrices y luces |
| 2 | `BSBatchRenderer::RenderPassImmediately_Standard` | Reducir preparación redundante por pasada |
| 3 | `NiD3DShaderConstantMap::SetDefinedConstant` | Reutilizar transformaciones verificadas |
| 4 | `setup_geometry_textures` | Evitar cambios redundantes de texturas y samplers |
| 5 | `set_shader_constants` | Reducir recorridos y accesos indirectos |
| 6 | Estados de renderizado | Reutilizar estados equivalentes |
| 7 | Visibilidad y geometría | Reducir recorridos innecesarios |

Cada optimización deberá preservar el orden de dibujo, los efectos visuales y las modificaciones introducidas por scripts o llamadas virtuales.

### 3.2. Aprovechar fnv_decomp

Usar `fnv_decomp` como referencia complementaria para las funciones de mayor coste.

Para cada candidata se seguirá este procedimiento:

1. Identificar su dirección original y equivalente en nv-rs.
2. Revisar la reconstrucción C++ y sus dependencias.
3. Determinar qué operaciones pueden realizarse directamente en Rust.
4. Estimar el ahorro máximo posible sobre el cuadro completo.
5. Implementar una ruta alternativa aislada.
6. Comparar resultados con la implementación existente.
7. Medir en Switch.
8. Mantener el cambio únicamente si conserva la corrección y aporta una mejora reproducible.

Priorizar las funciones ejecutadas miles de veces por cuadro.

### 3.3. Texturas, memoria y streaming

- Revisar asignaciones y liberaciones durante cambios de celda.
- Reducir copias de geometría y texturas.
- Optimizar la reutilización de buffers.
- Medir las esperas por lectura de archivos BSA.
- Revisar las conversiones de texturas y selección de mipmaps.
- Identificar bloqueos entre carga de recursos y renderizado.
- Controlar consumo máximo de memoria y fragmentación.

Mantener la calidad de las texturas elegida por el usuario.

## 4. Fase de arquitectura — Renderizado y distribución de hilos

**Prioridad alta después de reducir el trabajo redundante. Builds orientativas b221–b240.**

**Objetivo:** progresar de 20 a 25 FPS mediante un mejor aprovechamiento de los recursos disponibles.

### 4.1. Distribución de trabajo

Tomar como referencia conceptual Skyrim, Xbox 360 y los demás ports estudiados. La máscara de CPU observada en nuestra ejecución fue `0x7`, equivalente a tres núcleos disponibles.

| Grupo | Responsabilidad propuesta |
|---|---|
| Hilo principal | Lógica, entrada, scripts y coordinación |
| Trabajador de preparación | Matrices, iluminación y cálculos independientes de geometría |
| Hilo de renderizado | Estados gráficos, comandos y dibujo |
| Hilo de envío | Presentación y comunicación con GPU |
| Trabajadores auxiliares | Audio, carga, descompresión y preparación anticipada |

Estos grupos comparten los núcleos disponibles. La afinidad definitiva se decidirá con perfiles de ocupación y esperas.

### 4.2. Prototipo de preparación paralela

- Copiar únicamente las entradas necesarias del cuadro actual.
- Agrupar cálculos independientes de matrices e iluminación.
- Ejecutarlos en un trabajador persistente.
- Comparar resultados con la ruta serial.
- Mantener las escrituras compartidas y el envío gráfico en el hilo propietario.
- Medir preparación, copia, espera y sincronización.

La primera implementación deberá completar el trabajo dentro del mismo cuadro.

### 4.3. Revisar las propuestas del plan anterior

| Experimento | Decisión |
|---|---|
| `bMTRendering=1` | Mantener pendiente. El segundo hilo esperó aproximadamente el 97 % del tiempo |
| Recorte de visibilidad paralelo | Reconsiderar cuando aparezca un coste significativo |
| Un cuadro de desfase | Postergar hasta resolver el input delay |
| `NV_DRAW_THREAD` | Revisar después de reducir el coste de preparación |
| `NV_CULL_COMPACT` | Validar primero en modo `check` |
| Prioridades de hilos | Cambiar únicamente con evidencia de esperas evitables |
| Overclock | Fuera del plan |

### 4.4. Evolución del backend deko3d

Continuar el plan 6b aprovechando la implementación existente.

- Reducir las capas intermedias que aparezcan en los perfiles.
- Evitar conversiones y validaciones repetidas.
- Optimizar comandos, buffers y cambios de estado.
- Medir la reutilización de pipelines.
- Evaluar rutas directas para operaciones frecuentes.
- Mantener la ruta actual como referencia durante la transición.

La sustitución completa de componentes gráficos se decidirá según el coste medido y la compatibilidad visual.

## 5. Fase de transición nativa — Phase + fnv_decomp + NVRS-NX

**Trabajo permanente, en paralelo con las demás fases.**

### 5.1. Sincronización con Phase

Mantener el procedimiento definido en `switch/reglas.md`.

- Revisar regularmente los commits y PR.
- Integrar la totalidad de los avances nuevos de `main`.
- Conservar las adaptaciones específicas de Horizon y Switch.
- Documentar conflictos y decisiones.
- Separar las sincronizaciones amplias de los experimentos de rendimiento.

| PR | Seguimiento |
|---|---|
| #21 | Preparación de cuadros y renderizado nativo |
| #43 | NiStream y carga de recursos, ya integrado experimentalmente |
| #69 | Conversiones adicionales de Havok |
| #95–100 | Acumuladores, shaders, terreno, iluminación y efectos |
| #103 | Conversiones generales, colisiones, efectos y actores |
| #105 | Integrado desde b197 |

Los borradores se estudiarán por separado. Evitar duplicar funciones que Phase esté terminando.

### 5.2. Migración progresiva a datos nativos de 64 bits

Cuando una familia de funciones disponga de implementación nativa suficientemente completa:

1. Identificar sus accesos al modelo de memoria de 32 bits.
2. Crear representaciones Rust nativas para datos internos independientes.
3. Mantener adaptadores en los límites con el código traducido.
4. Reducir despachos indirectos y consultas repetidas de memoria.
5. Validar tamaños, alineación, referencias y tiempos de vida.
6. Retirar las rutas antiguas únicamente cuando no tengan consumidores.

Orden de migración recomendado:

- Matemáticas y transformaciones.
- Constantes y estados de renderizado.
- Geometría y estructuras temporales.
- Recursos y texturas.
- Audio.
- Física y Havok.
- Actores, inventario, inteligencia artificial y scripts.
- Estructuras persistentes y compatibilidad de partidas.

Conservar los formatos originales de archivos, partidas y datos que dependan de estructuras de 32 bits.

### 5.3. Independencia progresiva de FalloutNV.exe

Objetivo arquitectónico de largo plazo, sujeto al avance de Phase.

- Inventariar qué dependencias del ejecutable siguen presentes.
- Distinguir código traducido, datos originales, tablas virtuales y estado global.
- Medir periódicamente qué subsistemas mantienen dependencias del modelo original.
- Evaluar las capacidades que upstream incorpore para reducirlas.
- Conservar el requisito de una instalación legítima del juego y la compatibilidad con sus archivos.

La eliminación de la dependencia del EXE no será condición para optimizar el rendimiento ni para publicar versiones funcionales.

## 6. Fase de madurez — Juego completo y opciones de Switch

**Objetivo:** alcanzar una experiencia estable durante partidas prolongadas.

### Compatibilidad del juego base

- Goodsprings, Primm, Nipton, Strip, Hoover Dam e interiores.
- Combate, disparos, explosiones y V.A.T.S.
- Colisiones, escaleras, pendientes y objetos físicos.
- Puertas, viajes rápidos y cambios de celda.
- NPC, compañeros, misiones y diálogos.
- Pip-Boy, inventario y comercio.
- Guardado, carga y autoguardado.
- Audio, música y voces.
- DLC y compatibilidad con modificaciones admitidas.

### Menú rápido y configuración

Mantener la combinación `L + R + −` y conservar los valores personalizados.

Evaluar progresivamente las funciones estudiadas de renut Ultimate Base:

| Funcionalidad | Prioridad |
|---|---|
| Lectura y persistencia correcta de INI | Alta |
| Protección de partidas y respaldos atómicos | Alta |
| Límites de FPS en incrementos de cinco | Alta |
| Configuración de texturas, LOD y filtros | Alta |
| Preparación anticipada de shaders | Alta |
| Overlays y métricas | Alta |
| Vibración y remapeo | Media |
| Resolución dinámica y escalado | Media, condicionada al cuello de botella de GPU |
| Compresión de audio, video y recursos | Baja |
| Sombras solares | Posterior al juego base |
| Logros | Posterior |
| Generación de cuadros | Investigación futura |
| Multijugador local | Fuera del objetivo actual |

Ninguna opción gráfica experimental deberá modificar automáticamente la configuración del usuario.

## 7. Protocolo permanente de trabajo

### Compilaciones y versiones

- Compilar mediante CI Workspace.
- Usar tres trabajos normalmente y reducir a dos ante problemas de recursos.
- Una compilación experimental activa por vez.
- Verificar NRO, ELF, SHA-256 y versión interna.
- Mantener copias en la PC y en la SD externa mientras esté disponible.
- Conservar b176 hasta validar una nueva candidata estable.
- Aplicar la regla de consulta sobre PGO antes de publicar una versión.

### Mediciones

Cada comparación de rendimiento deberá incluir:

| Métrica | Finalidad |
|---|---|
| FPS y milisegundos por cuadro | Rendimiento general |
| Percentiles 95 y 99 y peor cuadro | Regularidad y tirones |
| Tiempo de lógica | Coste del hilo principal |
| Dibujos por cuadro | Equivalencia de carga |
| Esperas de presentación | Sincronización gráfica |
| `pad173` | Respuesta del mando |
| `giros.tsv` | Desglose de la latencia interna |
| `pipelines.tsv` | Creaciones gráficas lentas |
| Memoria, relojes y temperatura | Condiciones de prueba |
| Capturas y videos | Validación visual |

Utilizar ABBA, calentamiento independiente, partidas de prueba y configuraciones equivalentes. Separar las sesiones de diagnóstico de las destinadas a comparar FPS.

Aceptar una optimización cuando mejore el objetivo medido por encima de la variabilidad observada entre pasadas, sin regresiones visuales, funcionales o de latencia.

### Responsabilidades

| Participante | Trabajo |
|---|---|
| Codex / GPT Astra | Arquitectura, optimizaciones, revisión de Phase, Git, CI y análisis de resultados |
| Claude | Continuidad del port, revisión independiente y desarrollo coordinado mediante los documentos |
| Freebuff | Mediciones automatizadas cuando estén habilitadas |
| Gemini | Análisis auxiliares y revisiones delimitadas |
| el usuario | Pruebas manuales, experiencia de juego y decisiones de publicación |

Mantener una sola persona o agente trabajando sobre la consola y evitar modificaciones simultáneas de los mismos componentes.

Actualmente la consola permanece reservada al usuario.

### Documentación

Crear `switch/PLAN-GENERAL-NVRS-NX.md` como documento principal de continuidad.

Actualizar en cada avance:

- `AGENTS.md` con el estado vigente y siguiente tarea.
- `PLAN-HILO-PRINCIPAL.md` con resultados técnicos.
- `CAMBIOS-CODEX.md` con intervención, autor, commit y resultado.
- `upstream-sync.md` con sincronizaciones, compilaciones y conflictos.
- `inventario.md` con las adaptaciones específicas del port.

Conservar los planes anteriores como antecedentes históricos. Identificar expresamente las hipótesis que hayan quedado descartadas por mediciones posteriores.

## 8. Hitos y orden de ejecución

| Hito | Resultado esperado |
|---|---|
| **M0 — Actual** | b198 compilada, b176 estable, herramientas actualizadas |
| **M1 — Regularidad** | Reducir tirones de pipelines y retraso del mando |
| **M2 — 15 FPS** | Reducir el coste de constantes, estados y preparación de dibujos |
| **M3 — 20 FPS** | Optimizar memoria, despacho y preparación paralela |
| **M4 — 25 FPS** | Consolidar el backend gráfico y distribución de trabajo |
| **M5 — 30 FPS** | Mantener el presupuesto de 33,33 ms en escenas representativas |
| **M6 — Estable** | Partidas prolongadas, compatibilidad y candidato de publicación |
| **M7 — Arquitectura nativa** | Reducir progresivamente las dependencias del modelo original junto con Phase |

La transición nativa avanzará durante todos los hitos. No se presupone que completar Phase garantice automáticamente los 30 FPS.

## 9. Próximas builds

| Build | Trabajo | Qué falta |
|---|---|---|
| **b241** | Sonido que se reintenta y `_reent` por hilo | Aire libre, interiores y sesión larga; después, a testers |
| **b242** | Los hilos de visibilidad duermen al esperar | Compilar y medir con `NV_PAR_RENDER=1` |
| **b243** | Una luz que se mueve no rehace el dibujo | Compilar y medir contra `NVSW_LUZ_MUEVE=0` |
| siguiente | Alfa y desvanecido en plantillas | Escribirlo |
| después | Un cuadro se prepara mientras se dibuja el anterior | Diseño; depende de la b242 |

PGO y LTO quedan para cuando el código esté más quieto.

### Propuesta original del 21/12 (histórico)

| Build | Trabajo previsto | Objetivo |
|---|---|---|
| **b199** | Instrumentación detallada de creación de pipelines | Explicar los 4,28 segundos de bloqueo |
| **b200** | Corrección de la ruta de caché o preparación anticipada según b199 | Eliminar recompilaciones evitables |
| **b201** | Diagnóstico de lectura HID/XInput y consumo por cuadro | Aislar el retraso habitual |
| **b202** | Optimización de la entrega del estado analógico | Mejorar la respuesta del mando |
| **b203** | Primera optimización de `Lighting30Shader::SetupGeometryConstants` apoyada en fnv_decomp | Reducir el trabajo por dibujo |

La numeración podrá desplazarse cuando aparezcan sincronizaciones importantes de Phase o correcciones necesarias. Cada build experimental aislará un cambio medible.

**Decisión estratégica:** continuar sobre NVRS-NX, conservar todo el trabajo funcional y aprovechar las conversiones de Phase y el conocimiento de fnv_decomp. La prioridad inmediata será resolver los problemas que ya afectan a la experiencia de juego mientras se construye progresivamente una arquitectura más nativa.
