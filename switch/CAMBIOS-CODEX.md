# NVRS-NX · cambios de Codex desde b174 hasta b198

> **Documento histórico.** El estado vigente está en [relevo/README.md](relevo/README.md).

Actualización del 21/12/2026. Punto de partida b174 (`76e05177f`).
**b176 sigue como referencia estable**. La serie experimental incorpora
Havok, main de phaseone y los PR hasta #100. La base de desarrollo pasó a b191 con Havok #101. El PR #21 sigue aparte.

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
| b182 · `fc51b2fd3` | Integré el [PR #70](https://github.com/phase-1ne/nv-rs/pull/70) completo, todavía abierto. Verifiqué los 31 archivos contra el PR y el NRO y ELF contra sus hashes. | Correcciones de física y animación. [CI Horizon aprobada](https://github.com/Lau5555/NewVegas-nx/actions/runs/50548806099). ABBA frente a b181 sin mejora clara. Las pruebas específicas de física siguen pendientes. |
| b183 · `c2a6f7982` | Sincronicé main hasta `f1284d87b`, incluido el arreglo de FaceGen por hilo. | [CI](https://github.com/Lau5555/NewVegas-nx/actions/runs/50582385804) aprobada. |
| b184 · `30f2fc987` | Integré la cadena experimental hasta `26ce70f62`. Resolví siete conflictos conservando la sincronización de Horizon y las pruebas de ambas ramas. | [CI](https://github.com/Lau5555/NewVegas-nx/actions/runs/50584288404) aprobada. Los PR abiertos se evalúan juntos. |
| b185 · `10af2aa64` | Retiré la caché opcional de b17 y recuperé el orden de lectura de matrices de phaseone. Conservé los contadores. | [CI](https://github.com/Lau5555/NewVegas-nx/actions/runs/50586877128) aprobada. |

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

## Pruebas y apoyo local

El 20/12 configuré dos comandos en `~/fnv/tools/nv-apoyo/`. Gemini Flash Lite
calcula medianas que la PC verifica localmente y Freebuff corrige frases
públicas. Ambos pasaron pruebas. Las instrucciones están en [AGENTS.md](AGENTS.md).

Las mediciones del 20/12 se guardan aparte de los ensayos anteriores en
`~/fnv/medidas/`. Los NRO y ELF quedan en `~/fnv/nro/bNNN/`. Los detalles
de las pruebas y los próximos pasos están en [el plan](PLAN-HILO-PRINCIPAL.md).
Mantener registros, capturas y datos del juego fuera de Git.

Probé b181–b185 en consola. Las integraciones no mostraron una ganancia
clara. En el diagnóstico b186 usé el NRO b185 en fijo. Con sombras solares
dio 7,50–7,55 FPS y sin ellas 11,80–11,85 FPS. Restauré la configuración.
El control se interrumpió al cerrar el perfil. Ver el estado de las dos
rutas en [AGENTS.md](AGENTS.md) antes de volver a usar la consola.


## Actualización del 20/12 tras recuperar el control

- b187 · `edced2b79`. Integré 139 commits adicionales de Phase y resolví
  dos conflictos de pruebas con la versión de main. Comparé contra b185.
- b188 · `d1433665b`. Probé reducir las consultas de direcciones en Horizon.
  CI y prueba aislada aprobadas. Sin mejora clara en consola, quedó fuera
  de la rama de desarrollo.
- Restauré y verifiqué b176 en ambas rutas, entorno original y HOME libre.
  La revisión de funciones, resultados y limitaciones está al final del
  [plan](PLAN-HILO-PRINCIPAL.md).

## GPT Astra (Codex) · b189–b191 · 20/12/2026

- **b189 · diagnóstico** (`0bd1e1a18`). GPT Astra añadió contadores
  de geometría y estados repetidos por cuadro. Freebuff ejecutó la prueba
  en Switch y restauró b176 en ambas rutas. GPT Astra recalculó los
  resultados. Las repeticiones consecutivas sumaron sólo 0,125 ms por
  cuadro en fijo y 0,153 ms en recorrido. Se descarta por ahora guardar
  únicamente el último dibujo.
- **b190 · código nativo** (`8aae8ed89`). GPT Astra modificó
  `crates/d3d9-stream/src/native.rs` para comparar grupos pequeños de
  registros float antes de escribir constantes redundantes en el paquete.
  Pasaron las 82 pruebas locales en release. Falta medir el efecto en Switch.
- **b191 · integración** (`2cbaa11c1`). GPT Astra incorporó 28 commits de
  Phase hasta `6436b89ff` y verificó que los 198 archivos afectados coinciden.
  Los arreglos de Havok del PR #101 pertenecen a sus autores en Phase.
- **CI del workspace**. GPT Astra separó la compilación de los crates grandes
  en la rama auxiliar `ci190-staged` (`ab6cf1972`, `-j 3`). Hubo cuatro
  desconexiones del runner, una de ellas con el flujo por etapas. Se desconoce
  la causa. El reintento de b190 terminó bien y habilitó la compilación
  automática de b191. GPT Astra verificó los SHA-256 de ambos NRO y ELF y
  el símbolo `__syscall_thread_detach` en ambos ELF.
  Ver [registros de CI](upstream-sync.md) y [pruebas pendientes](PLAN-HILO-PRINCIPAL.md).
- Las carpetas `~/fnv/medidas/b189-20dic` y `b190-20dic` contienen los
  guiones preparados. La segunda guarda la prueba aislada de PC. Los
  resultados de esa prueba no son mediciones de Switch.

## GPT Astra · cambio a nx-autodev y entrega de tests a Freebuff · 20/12

- Instaló nx-autodev 0.9.0, verificó el binario y adaptó el protocolo de
  medición a swkit en `scripts/perf/abba_swkit.py`. Usa sólo la ruta B
  para probar, con verificación de NRO y salida de guardados separada.
- Registró Skyrim y b176 con Status Monitor, investigó el retraso del mando
  y midió b189/b190 sin panel. b190/b191 quedó parcial por traspaso.
  Ver el final de [PLAN-HILO-PRINCIPAL.md](PLAN-HILO-PRINCIPAL.md).
- Preparó `scripts/perf/medir-swkit.sh` y actualizó [FREEBUFF.md](FREEBUFF.md).
  El nuevo lanzador queda para su primera ejecución por Freebuff.
  Sin cambios al código del juego ni ganancia de FPS confirmada.

## GPT Astra · b192 · diagnóstico de visibilidad

Expuso en Horizon los contadores ya implementados por Phase en
`engine-typed`. El port registra el modo efectivo después de leer el
entorno. Con `check` escribe los totales en el latido de cinco segundos.
No cambia la escena ni activa el recorrido compacto de forma predeterminada.
Sin resultados de rendimiento todavía.

## GPT Astra · b193 · integración de NiStream

Incorporó los siete commits de Phase posteriores a b191, incluida la
implementación de NiStream de los autores de #43 y las correcciones de
pruebas posteriores. Los 258 archivos modificados por Phase coinciden
con su main en `746934025`. Se conserva el diagnóstico de b192. Sin
mediciones nuevas en consola ni cambios al binario publicado.

## GPT Astra · video de Fallout en interior · 21/12

- Corregí la selección del video: el clip de boxeo no corresponde a Fallout.
  Revisé el clip de emuMMC de las 00:50:22, que muestra el interior y el
  movimiento de cámara descrito por el usuario.
- Anoté en `PLAN-HILO-PRINCIPAL.md` el síntoma de retardo tras disparar y la
  aparente estabilidad del contador de FPS. El video no permite medir por sí
  solo la latencia botón-píxel ni descartar variación entre cuadros.

## GPT Astra · b194 · sincronización de Phase · 21/12

- Revisé `phase-1ne/nv-rs`: `main` avanzó 69 commits desde b193 hasta
  `7ce9e2e63`. El #104 ya está fusionado y añade 96 funciones nativas en
  pathing, terreno distante, main e interfaz; XControls también tiene una
  ruta tipada nueva que merece medirse por el retraso del mando.
- Integré la punta completa de Phase en `local/switch-phase-b194`, como
  exigen las reglas. Resolví el único conflicto en `render/passes.rs` a favor
  de Phase; la versión upstream reemplaza el fast path local previo y el test
  específico que ya no se aplica. No integré #105 ni #103: siguen abiertos.
- Actualicé el identificador a 0.194 y preparé la comparación ABBA b193/b194
  para Freebuff. CI compiló ambos builds correctamente. Verifiqué los hashes
  del NRO y ELF b194 y preparé sus artefactos en `~/fnv/nro/b194/`.
  No se instaló ni publicó el NRO; queda pendiente la medición de Freebuff.

## GPT Astra · revisión de candidatos de rendimiento en Phase · 21/12

- Revisé `main` y los PR nativos relevantes. El #21 sigue en borrador; propone
  extracción/preparación de escena, culling y despacho nativo. Sus mejoras
  publicadas son de PC y reporta también más tirones en algunas escenas, así
  que no cuentan como resultado de Switch.
- Priorizo esa ruta frente a conversiones aisladas: en b176 el dibujo del hilo
  principal ocupó 52,88 de 82,79 ms en fijo y el mundo 37,21 ms. Anoté en el
  plan los candidatos, PRs no integrados y la dependencia de ABBA b193/b194 y
  perfiles por fase antes de escoger una reescritura.

## GPT Astra · b195 · revisión del panel y de los INI · 21/12

- Cancelé la compilación de `187346e95`. El usuario pidió conservar los
  valores elegidos. El panel ahora lee al arrancar sin crear un perfil.
  Abrirlo no vuelve a aplicar iluminación, contador ni intervalo de pantalla.
  Al guardar se actualizan las filas editadas. Los perfiles se eligen a mano
  y conservan texturas e hilos. Los archivos se guardan por separado, así
  que un error de escritura puede dejar un guardado parcial.
- El selector ofrece Alta (0) y Baja (2) según AGENTS.md. Si ya hay otro
  valor, se muestra como INI y se conserva. En renderer.rs el motor lee
  iTexMipMapSkip e iTexMipMapMinimum. En fn_00e68a80 la carga DDS con DXT
  respeta el mínimo. Esto limita cuánto cambia una textura concreta.
- nvhost copia FalloutPrefs-switch.ini aunque falte Fallout-switch.ini.
  El diagnóstico lee iNumHWThreads de la copia del juego. El panel señala
  con ! las variables de entorno.txt y con * las filas que requieren
  reiniciar para aplicar todos sus cambios. Validación en consola pendiente.
- Posibles controles para revisar después, sin agregar opciones en b195:
  mínimo de mipmaps, tamaño de reflejos de agua y distancias individuales
  de actores, objetos, ítems y pasto. No hay estimación de mejora de FPS.
- Freebuff encontró b191 en B antes de A1. Verifiqué en la PC el SHA-256
  del archivo recuperado contra b191. El cambio separado `0242a52d6`
  admite ese origen verificado al iniciar b193/b194. Faltan la tanda y
  la confirmación de restauración de ambas rutas.

## GPT Astra · b196 · overlays opcionales y revisión de renut

- Incorporé publicación para Status Monitor tras cada presentación correcta
  de deko3d. La captura de tiempos no depende del contador interno de FPS.
- Agregué bSaltyNX al menú y lectura de ReverseNX-RT. La resolución por modo
  sólo se aplica si se configuró. Se mantienen los relojes del port.
- Revisé las 16 funciones solicitadas de renut. Ver [evaluación y uso](RENUT-Y-OVERLAYS.md).
  Queda validar la conexión del forwarder y el cambio de modo en hardware.

## GPT Astra · b197 · integración de Phase · 21/12

- Integré los 184 commits hasta `bf261ed7d` en `bdb5f22ad` y actualicé
  la versión de nvhost a 0.197. Adapté las tres rutas de Switch que
  chocaban con las funciones nativas nuevas. Ver [detalle](upstream-sync.md).
- Comprobé que Phase es ancestro del commit de integración y que el
  diff pasa `git diff --check`. La comparación en hardware contra b196
  queda separada de la tanda b193/b194. Se mantiene b176 como estable.
- [CI del workspace](https://github.com/Lau5555/NewVegas-nx/actions/runs/50807058528)
  compiló b197. Verifiqué la versión 0.197 del NACP y los dos SHA-256.
- Freebuff reprodujo el fallo del mando virtual en el menú de b176.
  En la verificación posterior confirmó HOME sin aplicación, b176 en
  ambas rutas y entorno original. No inició otra tanda.

## GPT Astra · b198 · constantes de shaders · 21/12

- Añadí la lectura opcional por grupo en el escritor directo de constantes
  de Horizon, su comprobación por palabra y contadores cada cinco segundos.
  La ruta normal de la capa de dispositivo queda como referencia independiente.
- Revisé el reparto de hilos, la ruta de preparación de dibujo y el perfil
  de FNV-NX de CypherNoodle. El [plan](PLAN-HILO-PRINCIPAL.md) detalla
  el ensayo previo a cualquier cambio de hilos. No se tocaron afinidad,
  relojes, calidad de imagen ni configuración de las partidas.

- Documenté los modos de `NVSW_CONST_SPAN` y los resultados históricos
  de `bMTRendering`. Identifiqué tres funciones con equivalentes Rust en el
  [mapa de fnv_decomp](PLAN-HILO-PRINCIPAL.md#variables-de-render-y-referencia-fnv_decomp).
  La primera a medir es `Lighting30Shader::SetupGeometryConstants`.

### Freebuff · desconexión temprana · `dae95b6a0`

Freebuff logró el cierre de b176 al soltar el mando tras A en HOME,
probar una dirección en el menú y verificar el diálogo de cierre. Adapté
el guion para soltar el mando tras A y esperar el cambio de foco con
una única pulsación de HOME. En ABBA se omite la dirección por la carga
automática. El kit puede informar home con el diálogo ya abierto. Tras X
se comprueba la imagen y la selección de Cerrar antes de confirmar.
En PC reproduje las capturas con ambas clasificaciones y comprobé dos
rechazos, foco que sigue en app y X sin diálogo. En `8wETuW0C` Freebuff completó el
recorrido de calentamiento de b193 pero HOME no respondió. La tanda
quedó pausada antes de A1. Falta validar el cierre en juego.

En la carpeta local `restaurar-b194-8wETuW0C` comprobé que los SHA-256
de `readback.nro` y `post-entorno.txt` coinciden con b176 y el entorno
base. Es una verificación de los archivos que dejó Freebuff en la PC.

### GPT Astra · escritorio y análisis manual de b197 · 21/12

Actualicé «Bajar datos NV», el lector y la guía local en Pruebas-NV.
Reemplacé FTP por consultas de sólo lectura a nx-autodev. Conservé
un respaldo local. El lector verifica las transferencias, separa los
registros acumulados y busca el álbum de emuMMC. Validé el análisis
con A1 en movimiento de b190, pruebas simuladas y la descarga manual
de b197. Los datos privados quedan en la PC. Ver el
[diagnóstico de pipelines y giros](PLAN-HILO-PRINCIPAL.md#prueba-manual-de-b197-y-prioridades-de-render).

### GPT Astra · cierre de b198 · 21/12

[CI del segundo intento](https://github.com/Lau5555/NewVegas-nx/actions/runs/50849599477)
aprobada. Verifiqué el NRO y el ELF. Dejé 34 NRO disponibles hasta b198
en `NVRS-NX-NRO/` de la SD externa de la PC, con `SHA256SUMS`, `INDICE.tsv`,
`LEEME.txt` y `PRUEBAS.tsv`. No hay NRO independiente de b186 en la
colección y el artefacto de b192 no estaba disponible. La prueba manual
de b198 queda a cargo del usuario. La revisión final de Phase a las 14:31 ART
confirmó la misma base y el mismo borrador #103.

### Claude · b200 · caché de shaders fuera del render · 21/12

La prueba manual de b199 mostró 171 creaciones lentas que sumaron 114 s: 69 %
en escribir la caché en la SD y 29 % en leerla. `shader_cache.rs` ahora
encola las escrituras en un hilo, y la clave previa usa
`shaders::TRADUCCION` en lugar del texto de `shaders.rs`. Nota: en b199,
naga tardó menos de 1 ms por etapa. Conviene comparar también con
`NVSW_SHADER_PREVIA=0`, que ahorra una consulta a la SD por etapa.

### Claude · b199 · pipelines lentos · 21/12

Analicé el log manual de b197. Los 4,28 s ocurren dentro de la creación
en wgpu-dk, no en los módulos de d3d9-wgpu. Agregué el desglose `[pipe199]`
y el turno de UAM medido. Pasaron las 10 pruebas de wgpu-dk en la PC.
El código de Horizon queda para la CI. «Bajar datos NV» genera
`pipelines199.tsv`. Sin cambios de imagen ni prueba en consola.
