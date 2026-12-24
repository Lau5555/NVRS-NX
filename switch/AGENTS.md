# AGENTS.md — nv-rs-switch: nv-rs (Fallout: New Vegas en Rust) a la Switch con deko3d directo

**[Plan general de NVRS-NX hacia los 30 FPS](PLAN-GENERAL-NVRS-NX.md)**

Al iniciar una sesión, consultá el plan para ubicar la próxima build y
los criterios de prueba. Revisá el relevo más reciente antes de trabajar.

**Estado · Claude · 23/12/2026.** Rama `local/switch-phase-b222`. En la consola se está probando la b241
(ruta B). b242 y b243 en compilación. Qué está hecho, qué falta y qué se descartó: principio de
[PLAN-HILO-PRINCIPAL.md](PLAN-HILO-PRINCIPAL.md). Decisiones de Lauty del 23/12: la b241 se publica para
testers sólo si pasa todas las pruebas, y PGO/LTO queda para más adelante.

**b208 · Claude · 22/12/2026.** Rama `local/switch-phase-b208`, sobre b207.
Quita la prueba de turnos por llamada directa y dos asignaciones por cuadro.
Sin medir.

**Resultado en consola, 22/12.** Los recortes b202–b205 dan +20 % de FPS de
media (+16 a +33 % según la zona) y 12,3 ms menos por cuadro. Tabla en
PLAN-HILO-PRINCIPAL.md.

**b206 y b207 · Claude · 22/12/2026.** b201 y b205 con la ruta de medición por
zonas (`NVSW_RUTA=1`, `ruta.txt`). Usarlas en lugar de b201/b205 para el ABBA.

**Decisión de Lauty, 21/12.** Primero medir b201 y b205 en consola. La rama
experimental con la extracción del PR #21 espera esos resultados. Orden en
PLAN-HILO-PRINCIPAL.md, «primero medir».

**b205 · Claude · 21/12/2026.** Al enlazar una textura se saltean sin llamada
los estados que ya tienen el valor (`quiet_target`, `shader/state.rs`).
xNVSE y `phys_blend` usan `AddrMap`. Sin probar en consola. Medir b201
contra b205.

**b204 · Claude · 21/12/2026.** `typed_direct` responde con una sola máscara
(`State::plain`) para las familias sin funciones reemplazadas. Todo cambio a
`direct` u `overridden_fams` debe llamar a `settle`. Sin probar en consola.
Medir b201 contra b204.

**b203 · Claude · 21/12/2026.** `Mem` lee su base y su límite una vez por
función en la consola (`Space::window`), en lugar de en cada acceso. No
reasignar esos campos después de `host::reserve`. Sin probar en consola.

**b202 · Claude · 21/12/2026.** La build de consola deja afuera la capa que
usaba el hilo de dibujo (~4,8 ms por cuadro en consultas inútiles). Con
`NVSW_CAPA_DIBUJO=1` al compilar se vuelve a incluir. Suma la multiplicación
de matrices con una sola comprobación y el perfilador de 64 niveles.
Sin probar en consola.

**b201 · Claude · 21/12/2026.** Mando: el cuadro mueve al jugador antes de
leer el mando, así que usa los sticks del cuadro anterior.
`NVSW_STICK_FRESCO=1` (apagado por defecto) copia los sticks actuales justo
antes de `main_frame`. Botones, gatillos y menús no cambian. `[pad173]` suma
campos `jug_*`: edad del stick que usa el jugador y retraso hasta el cuadro
que muestra el giro. El perfilador del host espera el primer cuadro.
Sin probar en consola.

**b200 · Claude · 21/12/2026.** Caché de shaders sin escrituras en el
render. En b199, el 69 % del tiempo de los pipelines lentos se fue en
escribir la caché en la SD y el 29 % en leerla; UAM fue cerca de 0. b200
escribe los archivos `pre-` y `uam-` en un hilo propio, `nv-shader-sd`. La
clave previa ya no depende del texto de `shaders.rs`, sino de
`shaders::TRADUCCION`, que se sube cuando cambia el GLSL (la prueba
`la_traduccion_no_cambio_sin_subir_la_version` avisa). El `[wgpu-dk]`
de cada 100 pipelines agrega `SD aparte: escritos/encolados`.
Probada en consola: ninguna creación de 500 ms o más. En la consola quedan
b200 en B, `NVSW_SHADER_PREVIA=0` en `entorno.txt` y la caché limpia.
El código nativo da un 74 % más de FPS (`NV_TYPED` off/all). En la escena
fija sólo queda un 0,76 % del hilo principal en código traducido y
`render_pass` ocupa un 46 % inclusivo. Para perfilar usar
`NVSW_PERFIL_HOST=1`, no `perfil.txt`. Detalle en PLAN-HILO-PRINCIPAL.md.

**b210 · Claude · 22/12/2026 · experimental.** b209 + extracción de escena del PR #21 de Phase, adaptada a
las secciones nativas. Rama `local/switch-phase-b210-pr21`. Apagada por defecto (`NV_NATIVE_RENDERER=1`).
Sin medir. Detalle en PLAN-HILO-PRINCIPAL.md.

**b209 · Claude · 22/12/2026.** b208 + Phase `06c427623` (284 commits: #69, #103, #109 y el resto de las
funciones; 47.513 de 47.770 nativas según Phase). Un conflicto (`mem.rs`) y tres adaptaciones. Repone las letras de la Switch en
los avisos, tapadas por la tabla nativa de Phase desde b194. Sin medir. Análisis en
[sincronización](upstream-sync.md).

**b199 · Claude · 21/12/2026.** Diagnóstico de pipelines lentos sobre b198.
Cada creación de wgpu-dk de al menos 50 ms deja `[pipe199]` en `log.txt`
con SD, naga, turno de UAM, compilación, candados y objeto de deko3d.
Sin cambios de imagen ni de caché. Phase sigue en `bf261ed7d`.
b198 en consola con `check`: 3,75 millones de grupos, `different=0`.
off/on/on/off: fijo 11,4 contra 11,5 FPS, sin mejora concluyente. Queda off.
Rutas restauradas: b176 en principal y b197 en B. Ver
[desglose](PLAN-HILO-PRINCIPAL.md#b199--desglose-de-pipelines-lentos--claude--2112).

**Relevo del 21/12 · GPT Astra para Claude.** Lauty prueba los NRO
manualmente. Dejarle la consola. Freebuff en pausa. Ver el
[análisis de b197](PLAN-HILO-PRINCIPAL.md#prueba-manual-de-b197-y-prioridades-de-render).
Priorizar la creación de pipelines al primer uso para los tirones largos
y la espera hasta leer el mando para los giros habituales. b176 sigue
como referencia. CI aprobada y b198 verificada en PC y SD externa.
Falta la prueba en consola. Ver [estado de b198](upstream-sync.md#b198).

**b198 · GPT Astra · 21/12/2026.** Experimento de constantes nativas sobre
b197, apagado por defecto. `NVSW_CONST_SPAN=check` valida frente a la
lectura normal. Sólo después comparar off/on/on/off según el
[plan](PLAN-HILO-PRINCIPAL.md). No mezclar con la tanda b193/b194.
Ver [variables de render y mapa de fnv_decomp](PLAN-HILO-PRINCIPAL.md#variables-de-render-y-referencia-fnv_decomp).
Mantener `bMTRendering` sin cambios. Priorizar la preparación del dibujo.
La desconexión temprana funcionó en el menú de b176 y falló al cerrar
el calentamiento b193 de `8wETuW0C`. No repetir la misma secuencia.

**b197 · GPT Astra · 21/12/2026.** Se integraron los 184 commits de
Phase hasta `bf261ed7d`, incluido #105. [CI aprobada](https://github.com/Lau5555/NVRS-NX/actions/runs/50807058528).
NRO y ELF verificados en `~/fnv/nro/b197/`. Prueba manual de Lauty el 21/12. Ver [sincronización](upstream-sync.md)
y [validación pendiente](PLAN-HILO-PRINCIPAL.md). b176 sigue como estable.
No reemplazar b193/b194 en la tanda de Freebuff. El último calentamiento
de b193 no volvió a HOME con el mando virtual. Se restauró b176 en ambas
rutas y se verificó el entorno original tras el cierre manual.

**b196 · GPT Astra.** [Evaluación de renut y overlays](RENUT-Y-OVERLAYS.md).
SaltyNX opcional desde la pestaña nv-rs. No mezclar esta validación con la
tanda b193/b194 de Freebuff. b176 sigue como referencia estable.

**b195 · revisión del panel · GPT Astra.** No crear perfiles ni imponer
valores al arrancar. Conservar ajustes personalizados. La tanda de Freebuff
sigue siendo b193/b194. Ver [cambios](CAMBIOS-CODEX.md).

**b194-native · 21/12/2026.** Lauty asignó los tests de consola
a Freebuff. GPT Astra se ocupa de código, Git, CI y análisis; no iniciar una
tanda en Switch desde Codex. La referencia estable probada es b176. La ABBA
b190/b191 ya está completa; b191 quedó algo por debajo de b190 en FPS y no
justificó reemplazar la estable. Ver [plan](PLAN-HILO-PRINCIPAL.md).

b194 integra Phase `main` hasta `7ce9e2e63` (69 commits desde b193), incluido
el #104 con 96 funciones nativas y la nueva ruta de XControls. CI de b193 y
b194 pasó; los dos artefactos están preparados en `/home/lautym/fnv/nro/`.
Al compilar b194, #105 seguía abierto, #103 en borrador y la cadena
de render #74–#100 sigue sin integrar; no usarla como si estuviera en `main`.
Ver [sincronización](upstream-sync.md) y [cambios](CAMBIOS-CODEX.md).

**Próximo paso**: Freebuff compara b193 y b194 con ABBA cuando la consola
esté libre para pruebas. Revisar en especial
el retardo del stick tras disparar, más movimiento, colisiones y animaciones.

**b192 · GPT Astra.** Diagnóstico de culling compacto sobre b191, sin
activar la optimización por defecto. Freebuff valida primero con `check`
según el [plan](PLAN-HILO-PRINCIPAL.md). [CI de b192](https://github.com/Lau5555/NVRS-NX/actions/runs/50708753744).
**b193** agrega los siete commits de Phase como bloque separado. Sólo
fuentes por decisión del usuario. Sin publicar ni instalar NRO. La referencia
estable sigue siendo b176 (`61178d6d1`), sin PGO. GitHub Releases conserva b170.

**NV_CULL_COMPACT=1 se interpreta como apagado**. Para verificar la copia
usar `check` y para ensayarla usar `on`. No asumir que da una mejora.
El usuario postergó optimizar las sombras solares. Comparar el juego
base con `NV_SUN_SHADOWS=0` sólo durante la medición. Conservar los
ajustes del launcher y restaurar al terminar. Ver [plan](PLAN-HILO-PRINCIPAL.md),
[cambios](CAMBIOS-CODEX.md) y [sincronización](upstream-sync.md).

Camino gráfico actual de Horizon según los Cargo.toml de nvswitch y d3d9-wgpu

`d3d9-stream` → `d3d9-wgpu` → `wgpu-dk` → deko3d. La estructura original
del 7/12 con overlay quedó atrás. Ver [inventario](inventario.md).

Objetivo: **30 FPS estables en exteriores con los relojes de fábrica**. LSFG y overclock, último
recurso. El port anterior (`$PORT_ANTERIOR/nv-rs-deko3d`, ~11 FPS en la escena fija) y el intento de
Freebuff (`nv-rs-directo`, bloque 49) son **sólo de lectura**: se copia lo que sirve.

## Reglas

- **Un bloque = un cambio, una medición, un commit.** Lo que no mejora se apaga o se revierte.
  Este archivo guarda lo aprendido (bitácora al final).
- **Antes de integrar una actualización de Phase, revisar cómo afecta al port** y qué partes conviene
  actualizar o cambiar para el port (regla de Lauty, 22/12). Recién después, commit y CI. Pasos en
  [upstream-sync.md](upstream-sync.md), «Revisión antes de integrar».
- **Una compilación por vez**, siempre por `~/fnv/build-un-solo.sh`, con `systemd-inhibit` en las
  largas y `JOBS=1` (la PC tiene ~7 GB). Antes de compilar, `free -m`: con menos de 2,5 GB
  disponibles, esperar.
- **Subir un NRO sólo con el juego cerrado** (`applicationStatus` con `running=0`) y verificar el
  SHA-256 bajando el archivo de la SD.
- No correr escenas automáticas si el usuario juega o si otra persona usa la consola.
- Sin sudo. No reinstalar sys-botbase. Nada a GitHub sin decisión del usuario.
- **No tocar las partidas del usuario ni `Save1_Exterior.fos`** (sólo leer o copiar).
- Los datos del juego viven en `sdmc:/switch/fnv-game-link/` y en la PC
  (`~/Games/npnp/drive_c/GOG Games/Fallout New Vegas/`); nunca entran a git.
- **Sin `create_dir_all` ni `mkdir` en el NRO**: las carpetas de la SD se crean desde la PC.
- `stderr` deja de llegar a la SD a los pocos segundos: todo diagnóstico va a archivos propios.
- El NRO **sólo escribe en `sdmc:/switch/nv-rs-switch/`**. Caché de shaders propia en
  `sdmc:/switch/nv-rs-switch/shader_cache/`.
- **Nunca `iTexMipMapSkip=1`** en los `.ini`.
- La versión del NRO es `0.<bloque>` (`const PARCHE` en `nvhost.rs`): se ve en el hbmenu.
- El 20/12 el usuario habilitó Gemini y Freebuff como apoyo para tareas simples.
  En la PC, usar `~/fnv/tools/nv-apoyo/metricas` para medianas de números agregados
  y `~/fnv/tools/nv-apoyo/revision` para ortografía de frases públicas breves.
  Ambos clientes externos usan directorios separados. Freebuff puede usar datos
  para entrenamiento. No enviar código, archivos, registros ni datos privados.
  Codex conserva diseño, integración, revisión técnica, Git y CI. Freebuff puede
  ejecutar las tandas de [FREEBUFF.md](FREEBUFF.md) cuando el usuario libere
  la consola para pruebas. No medir en paralelo con Codex.
  Si un cliente falla, resolver localmente. Ver el README junto a los comandos.

## Retomar una medición

- Leer el último bloque y [las reglas](reglas.md). La base de cada integración figura
  en [upstream-sync.md](upstream-sync.md). No confundir la versión instalada con la experimental.
- Compilar el NRO y el ELF en `.github/workflows/switch-build.yml` desde `switch-b174`
  con el SHA de código en `ref` y tres trabajos. La rama del workflow conserva la caché
  de devkitPro. El CI de pruebas del workspace es independiente.
- Si el runner pierde conexión, mirar las anotaciones de GitHub antes de atribuir
  una causa. Desde el 17/12 se compila engine-typed primero, con 128 unidades en
  release, 12 GB de swap y swappiness 10. Reintentar el mismo SHA si falló el runner.
- Guardar los artefactos en `~/fnv/nro/bNNN/` y los registros en `~/fnv/medidas/bNNN/`.
  `target/medidas/` puede borrarse con la limpieza de Cargo.
- Freebuff usa `switch/scripts/perf/medir-swkit.sh` con SWITCH_HOST
  actualizado por DHCP. Confirmar HOME dos veces, juego cerrado y tarjeta correcta
  antes de abrir. Para las pruebas temporales basta la copia `nvswitch-b.nro`.
  Al elegir una versión estable verificar las dos rutas, incluida `nvswitch.nro`.
- Evitar `corrida.py preparar` porque reescribe el guardado de referencia.
  Crear la carpeta de prueba desde la PC, aislarla con NV_SAVE_OUT y cargar con
  `65 load Save1_Exterior`. Restaurar entorno, retirar sólo los comandos propios,
  liberar el mando y verificar HOME y app=0. El antiguo attached=0 era de sys-agent.
- Descartar el calentamiento de caché. ABBA en la misma sesión, sin capturas
  intermedias ni perfilador durante la ventana. Separar escena fija y recorrido.

La carpeta del port es `sdmc:/switch/nv-rs-switch/`. El backup de las versiones
anteriores está en `~/fnv/backup-sd-nvrs-2026-12-07/`. Los scripts antiguos
pueden tener IP fija. sys-agent usa el puerto 6000 y FTP el 6001.

## Lo aprendido que manda el diseño (medido en el port anterior)

1. **Exteriores: el freno es el hilo principal del juego** (~88 ms de ~90). El backend no cambia
   eso. Lo que sí: hilos del juego en paralelo (necesita el desenrollado, `unwind`) y el dibujo en
   otro hilo con la lógica desfasada un frame (modelo NVForever). Más código nativo de nv-rs.
2. **Diálogos: limitados por la GPU**, pero no por los shaders: `SLS2001` son 14 instrucciones.
   El diálogo manda 3× dibujos (610 contra 209), 2× pasadas y 2× barreras completas (25 por frame),
   y el envío espera 150 ms. → Barreras mínimas y por recurso desde el inicio; medir por pasada.
3. **Constantes por dibujo** (`dkCmdBufPushConstants` o anillo por frame), nunca un buffer
   compartido por el lote (el error que frenó a Freebuff en los bloques 33–49).
4. **Shaders: bytecode D3D9 → GLSL directo → UAM en la PC**, para los 1.809 de los `.sdp`, con la
   caché en la SD. Sin los controles de límites de naga (ahorran ~8 % en el diálogo).
5. **Memoria:** pozos por uso y anillos por frame; nada de memblock por dibujo.
6. **Medir desde el primer frame:** `perf.txt` cada 4 s, tiempos de GPU **por pasada** (por dibujo
   infla: la suma daba 292 ms en un frame de 184).
7. nv-rs dejó el **dibujo nativo apagado por defecto** (`NV_NATIVE_DRAW`, #1378): el backend recibe
   los dos caminos (comandos del modelo D3D9 y `Cmd::Packets`). Se decide cuál con una medición.
8. Lo que no se repite: `NV_PAR_RENDER` (10,6 contra 11,1; en b207, 1 FPS), `NV_WAIT_SPIN_US`, `NV_PAR_BONES` (b207: sin mejora),
   `NV_PAR_TASKS`, saltear la espera de `00b63a90` (8,4 FPS y un pánico), PGO, overclock de GPU,
   bajar resolución.

## Plan por etapas

| # | Etapa | Cierre |
|---|---|---|
| 1 | Toolchain, host y backend nulo compilando para Horizon; NRO que arranca | log en la SD, **prueba de desenrollado** con veredicto |
| 2 | El juego llega al menú con el backend nulo | menú alcanzado (log), audio, mando, carga de una partida |
| 3 | Backend básico: device, swapchain, texturas, constantes por dibujo, shaders traducidos | **menú principal visible y correcto** (contra `nv-rs-directo/build/console/pc/menu.png`) |
| 4 | Mundo: Goodsprings exterior e interior | caminar y entrar a un interior sin errores visuales |
| 5 | Los 1.809 shaders compilados en el build | cero compilaciones en la consola |
| 6 | Funciones: guardar, DLC, diálogos, VATS, Pip-Boy, panel L+R+− | lista de verificación |
| 7 | Rendimiento: escena fija contra los ~11 FPS del port anterior | `perf.txt` |
| 8 | Paralelismo: hilos del juego y dibujo desfasado | 30 FPS en exteriores |
| 9 | Testers | NRO, `.ini`, caché, `LEEME.txt` |

## Bitácora

### Bloque 0 — proyecto nuevo (7/12)

- Pin `a9596a2a` (41 commits sobre `11a1dfaa`: pathfinding, magia, 348 de Havok, SpeedTree entero,
  terreno lejano y árboles, JohnnyGuitar NVSE, arreglos de texturas y del hilo de render al salir;
  dibujo nativo apagado por defecto).
- `overlay/`: 47 archivos del port anterior; 34 sin cambios arriba, 9 fusionados solos y 4
  conflictos resueltos a mano (`engine.rs` `new_mem`, `mem.rs` campos de prueba nuevos de
  `Space`, `engine-platform/lib.rs` `stop_render_at_exit` + el log de salida del bloque 64,
  `johnnyguitar` módulos nuevos + los `eprintln!` sin pánico). Rutas de la SD → `nv-rs-switch`.
- SD limpia: se borraron `nv-rs-deko3d`, `nv-rs-directo` y `/.deko3d` (backup verificado en la PC).

### Bloque 1 — primer NRO: desenrollado y menú (7/12)

- NRO 0.1, 111.697.009 B, sha256 `5378fed96818f6aa…`, subido con `running=0` y SHA verificado.
- `cargo check` pasó con 3 arreglos del backend: `WgpuBackend` (alias), `device()` (sin device
  todavía), `sink`/`latido`/`nativo`/`panel::debug_*` (del port anterior). Los `--wrap` de
  abort/exit/_exit/_stat_r van por `nvswitch/build.rs` (en el target recompilarían todo).
- **El desenrollado funciona en la Switch**: `catch_unwind` y `resume_unwind` desde otro hilo,
  con el `.eh_frame` registrado a mano. Abre la puerta a `ExitThread` con desenrollado (hoy el
  bloque 124 todavía termina los hilos «sin desenrollar»).
- **Menú a los 38 s** (`8r frame 1 … pantalla menu`), hilos reales en paralelo, 50.316 funciones
  traducidas. Audio y mando: OK (usuario). Pantalla: el color de fondo, sin dibujos (esperado).
- Pendiente de la etapa 2: cargar una partida con el backend nulo.
- **Partida cargada con el backend nulo** (corrida 2): sin pánico ni cuelgue, CPU 1020 MHz,
  GPU 460 MHz. **La lógica sola corre a ~11,4 frames/s** (11,5 y 11,4 entre las marcas de 600;
  14,8 en el primer tramo, cargando). El port anterior, dibujando, daba ~11,3 en la escena fija.
  O sea: **en el mundo, el render no es el freno; el techo es el hilo principal (~88 ms)**, también
  con nv-rs `a9596a2a`. El backend directo no va a subir los FPS de exteriores por sí solo.
- El dibujo nativo no abre secciones (`NV_NATIVE_DRAW` apagado por defecto desde #1378): el juego
  va por el modelo D3D9. Los hilos todavía terminan «sin desenrollar» (bloque 124) aunque el
  desenrollado ya anda: candidato a bloque propio.

### Bloque 2 — perfil de la lógica con el backend nulo (7/12)

- Corrida con `NVSW_PERFIL_HOST=1`, dos cortes (80 s y 260 s) restados: 180 s con la partida
  quieta (`build/console/p2perfil/`, `perfil-D.txt`, `res-D.txt`).
- **El hilo principal del juego es el 5** en esta versión (en el port anterior era el 4:
  `NVSW_PERFIL_HILO`/`COMPLETO` tienen que decir 5). **Espera sólo 7,3 %: está ocupado el 93 %.**
  El resto de los hilos esperan casi todo el tiempo (IA ~20 % ocupada, audio ~15 %): el juego es
  de un solo hilo.
- **Reparto del principal (inclusivo):** `render_pass`/`world_pass` (el código de dibujo del juego,
  ya nativo en `engine_typed`) **34 %**, `world_draw`/`first_half` ~23 %, `run_main` 15 %. Sin
  ninguna función propia por encima del 1 %. O sea: un tercio del frame es preparar el dibujo del
  mundo aunque el backend no dibuje nada; si eso sale del hilo principal o se abarata, el techo
  pasa de ~11,4 a ~17 frames/s.
- Siguiente medición (corrida 3): `NV_NATIVE_DRAW=1` (apagado por defecto desde #1378 por una
  duda de tirones nunca cerrada) con el perfil completo del hilo 5, para ver si el camino de
  paquetes nativos es más barato que el modelo D3D9.

### Bloque 3 — `NV_NATIVE_DRAW=1` con el backend nulo (7/12)

- Misma partida, perfil completo del hilo 5, 180 s quietos (`build/console/p3nativo/`).
- **Lógica: 10,7 / 13,5 / 12,6 frames/s** entre marcas de 600 (≈12,3 de media) contra ~11,4 con
  el modelo D3D9. `render_pass` baja de 34 % a 30 % del hilo principal. Ganancia chica (~8 %),
  cerca del ruido de la medición (±3 s por marca), pero en la dirección esperada.
- **Decisión:** el backend de la etapa 3 consume primero los paquetes nativos (`Cmd::Packets`) y
  el port enciende `NV_NATIVE_DRAW=1` por defecto; el camino del modelo D3D9 se mantiene para lo
  que todavía no es nativo. La duda de tirones de #1378 se mide cuando haya imagen.
- **Hallazgo nuevo: el audio en el hilo principal.** `bs_audio_manager_update`/`process` (y
  `update_sound`, `fn_00ad7740`) suman **~8 % del hilo principal** (~7 ms por frame). El juego
  tiene hilos de audio que esperan casi todo el tiempo: mover esa actualización fuera del
  principal es un candidato barato.
- Reparto del principal con dibujo nativo: dibujo del mundo 30 % (alfa 10 %), `run_main` 19 %
  (`fn_0086ff70` 10,5 %, `fn_0086e650` 9,1 %), actualización del grafo de escena 10 %, audio 8 %.

### Bloque 4 — `bMultiThreadAudio=1` (7/12): descartado

- Opción del propio juego (`[Audio]`): con 1, `BSAudio::Init` arranca `BSAudioManagerThread` y
  `BSAudioManager::Update` deja de correr `Process` en el hilo principal. nv-rs la soporta (TTW la
  usa en PC; #1283/#1438 arreglaron el cuelgue al salir).
- En la consola el hilo de audio arrancó (hilo 11, `Process` cada 1 ms), **pero la carga de la
  partida congeló el hilo principal ~5 minutos** (el contador quedó en el frame 2399 durante unos
  diez latidos de 30 s; en las corridas con 0 la carga no se nota) y **no hubo audio** hasta que
  terminó. El hilo de audio pasa 6,5 % esperando el `KernelLock` de nv-rs
  (`run_00aea770::fn_00aea8b0` → `locked_call`): sospecha de contención con la carga.
- Revertido a `bMultiThreadAudio=0`. Sacar el audio del hilo principal queda pendiente, pero como
  arreglo de verdad (por qué se traba la carga con el hilo de audio, en nv-rs y no sólo en la
  Switch), no como opción del `.ini`.
- **Salida desde el menú del juego con `bMultiThreadAudio=1`: normal** (sin el cuelgue de #1283).
- **Lo que dice `cuelgue.txt` de la carga trabada** (`build/console/p4audio/`): el hilo principal
  (invitado 1) lleva 5 s esperando la sección crítica `011d5a9c` (la del cargador de modelos,
  `modelloader.rs`), cuyo dueño es el hilo 14 (`00c42da0`, el de tareas de carga); el hilo 15
  espera `011f4380` (la del redibujo de la pantalla de carga, `loadingmenu.rs`), dueño el hilo 12
  (un `BSThread` `00aa64d0`, «espera al render 2»); el hilo de audio (9) en su bucle de `Sleep(1)`.
  O sea: contención de candados entre la carga, la pantalla de carga y el render, que el hilo de
  audio agrava. Para retomarlo: reproducir con `bMultiThreadAudio=1` y el volcado de
  `cuelgue.txt` cada 5 s, y ver qué espera el hilo 12 del render con el backend nulo.

## Dos versiones (decidido el 7/12)

- **A — «puente»** (`VARIANTE=a`): el `d3d9-wgpu` de nv-rs con el puente `wgpu_deko3d` del port
  anterior (wgpu → wgpu-core → wgpu-hal → bridge.c → deko3d). `d3d9-wgpu` y `wgpu-hal` no
  cambiaron entre `11a1dfaa` y `a9596a2a`: entran los del port anterior tal cual
  (`overlay-a/`). Rutas de la SD dentro de `nv-rs-switch` (`deko3d.log`, `shader_cache_a/`, sin
  crear carpetas). Arma `work/nv-rs-a` y deja `build/nvswitch-a.nro` («nv-rs switch A»).
  Sirve para jugar y de referencia para medir la B.
- **B — «directa»** (por defecto): la versión en la que se trabaja.

### Diseño de la B (etapa 3)

Lo que se aprendió al mirar el código: aun con `NV_NATIVE_DRAW=1`, los paquetes nativos entran al
mismo `Device` de `d3d9-wgpu` (`device/native.rs` son 442 líneas sobre `device.rs`, 14.660), y
las sombras, el agua, la primera persona, el post-proceso y la interfaz siguen llegando como
comandos D3D9. Rehacer `device.rs` es reescribir la corrección D3D9 de nv-rs entera (shaders
enlazados, registros, estados, formatos, consultas): semanas y deriva de upstream.

**Decisión (corregida el mismo día): la B conserva `d3d9-wgpu` y el crate `wgpu` real, y le pone
un backend propio.** wgpu 30 tiene la feature `custom` (`wgpu::custom`, `Instance::from_custom`):
la API pública queda como una capa que despacha a ~30 traits (`InstanceInterface`,
`DeviceInterface`, `QueueInterface`, `CommandEncoderInterface`, `RenderPassInterface`, …) y
**sin ningún backend nativo activado no se compila wgpu-core ni wgpu-hal**. `crates/wgpu-dk`
implementa esos traits sobre deko3d (reusando lo que sirva de `wgpu_deko3d`); `d3d9-wgpu` sólo
cambia dónde crea la `Instance` en Horizon. Los tipos y descriptores siguen siendo los de
`wgpu-types`. Lo que nv-rs no usa (raytracing, render bundles, texturas externas) queda sin
implementar. La idea original (un crate con la forma de wgpu) queda descartada: duplicaba ~128
tipos para nada.

**(Idea original:) la B conserva `d3d9-wgpu` y le cambia la capa de abajo.** Un crate propio,
`crates/wgpu-dk`, con la forma de la API de wgpu que `d3d9-wgpu` usa (~128 tipos y unas 60
llamadas: buffers, texturas y vistas, samplers, bind groups, pipelines de render y unos pocos de
cómputo, codificadores y pases, copias, lecturas mapeadas, consultas de tiempo, superficie)
implementada **directo sobre deko3d**, y `d3d9-wgpu` lo toma con
`wgpu = { package = "wgpu-dk", … }`. Se va: wgpu-core (validación, seguimiento de recursos,
`Arc` por objeto, **barreras automáticas**: ~25 completas por frame en los diálogos), wgpu-hal y
el puente en C. Se queda: toda la lógica D3D9 de nv-rs, que sigue llegando de upstream.

Pasos (cada uno, un bloque medible):
1. **Esqueleto**: `wgpu-dk` con todos los tipos y llamadas que usa `d3d9-wgpu`, vacíos, y
   `cargo check` de la B en verde con `d3d9-wgpu` como backend.
2. **Superficie y clear**: device, cola y swapchain de deko3d (de `present.c`/`bridge.c`); el
   fondo del menú con el `Clear` del juego.
3. **Memoria**: buffers y texturas (pozos por uso, anillos por frame, subidas por copia), vistas,
   samplers, descriptores.
4. **Shaders**: el WGSL de `d3d9-wgpu` → naga → GLSL (sin chequeos de límites salvo los que hagan
   falta) → UAM en la consola, con caché en `shader_cache/`; más adelante, GLSL directo.
5. **Pipelines y dibujos**: estados de deko3d, bind groups como handles, `draw`/`draw_indexed`.
   Cierre: **el menú se ve como en PC**.
6. **Barreras explícitas** (sólo donde una pasada lee lo que escribió otra) y medición por pasada.

### B, paso 1 — esqueleto de `wgpu-dk` (7/12, sin compilar todavía)

- `crates/wgpu-dk`: backend `custom` de wgpu 30 (`lib.rs`, `objetos.rs`, `grabacion.rs`, `tests.rs`).
  Buffers con sus bytes en la CPU, texturas descritas, todo lo grabado en listas propias
  (`Comando`, `Pasada`, `OrdenDePasada`) con `Arc` de los recursos; `submit` cuenta y descarta.
- `prepare.sh`: `VARIANTE=a|b|nulo`. A y B comparten el `d3d9-wgpu` de `overlay-a`; la B le cambia
  `wgpu_deko3d` por `wgpu-dk`. `build.sh`: la B deja `build/nvswitch-b.nro`, el nulo `nvswitch-nulo.nro`.
- **Falta:** compilar (`cargo test -p wgpu-dk` en la PC y `check` para Horizon) cuando termine el
  build de la A; seguramente haya errores de firmas para corregir.
- **Scripts de consola:** `scripts/corrida.py`, `escena.sh` y `sysagent.py` adaptados a
  `/switch/nv-rs-switch`; referencia del HOME nueva (forwarder «nv-rs switch» primero).
- **Check de la B para Horizon: exit 0** (`build.sh check`, 49 s): motor + `d3d9-wgpu` sobre `wgpu-dk`.
  Corrección del diseño: **wgpu-core y wgpu-hal se siguen compilando**, porque en plataformas
  nativas wgpu 30 siempre los incluye (`build.rs`: «On native, wgpu_core is currently always
  enabled, even if there's no backend enabled at all»). Pero quedan **sin ningún backend**, y
  todos los objetos que crea la instancia `custom` son de `wgpu-dk`: en tiempo de ejecución
  ninguna llamada pasa por wgpu-core (sólo el `match` del `Dispatch…`). Cuesta tamaño de binario,
  no tiempo. `wgpu-dk`: 4 pruebas en verde en la PC.

### Bloque 5 — versión A en la consola (7/12)

- NRO `nvswitch-a.nro` (120.347.761 B, sha256 `195286c8…`), subido como `nvswitch.nro` (el nulo
  quedó como `nvswitch-nulo.nro`), SHA verificado bajándolo. `shader_cache_a/` creada desde la PC.
- **Menú principal: se ve correcto, 30 FPS** (23 draws). nv-rs `a9596a2a` pregunta «Continue from
  your last saved game? Yes/No»: `corrida.py` ahora aprieta B dos veces. El forwarder nuevo es
  `056D48DC072F2000` (`TITULO` en `corrida.py`).
- **Mundo (Save1_Exterior, Goodsprings de noche, primera persona): ~11 FPS, ~90 ms por frame,
  814 draws**, CPU 1020 MHz y GPU 460,8 MHz. La imagen sale bien (sin manchas en el cielo).
  Igual que la lógica sola con el nulo (11,4–12,3): **en exteriores el render casi no suma**.
- Después de ~2 minutos quieto **entra la cámara automática en tercera persona** y el frame
  cambia (~400 draws, ~14 FPS): la escena fija hay que medirla antes de eso o apagarla.
- 0 `abort()`, sin cuelgues; cierre por `applicationTerminate` y vuelta al HOME.
- Evidencia: `build/console/p5a/` (menú) y `build/console/p5a-mundo/` (capturas `quieto-*.jpg`).

### Cómo reparte el juego su frame entre hilos (fnv_decomp, 7/12)

Leído en `fnv_decomp` (`src/fallout/misc/main.cpp`, `src/fallout/ai/ailineartaskthreadmanager.cpp`,
`src/bsshader/mtrenderingsystem*.cpp`, `src/fallout_shared/renderer.cpp`):

- **`iNumHWThreads:General`** (`011c3ea4`): `main` lo pone en `GetSystemInfo().dwNumberOfProcessors`
  (mínimo 2) antes de leer el `.ini`, que lo pisa. nv-rs en la Switch informa 3 (bloque 157,
  `NVSW_PROCESADORES`) y nuestro `.ini` dice 3.
- Con **`iNumHWThreads > 1`**, `Main::OnIdle` (`0086e650`) larga los **hilos de tareas lineales de la IA**
  antes del dibujo y los espera después de `Main::Swap`: corren **en paralelo con el dibujo del mundo**.
  Con `> 2` son dos (`AIThread1TaskFunc`: interfaz, combate, animación de actores, magia, luz,
  actores de la celda, `RunActorUpdates`; `AIThread2TaskFunc`: detección, movimiento de actores,
  cielo, ragdolls, destructibles, animaciones de celda). Con 2, uno combinado.
  Además pasan a paralelo los efectos temporales (`UpdateTempEffectsParallel`) y la animación del
  grafo de escena (`ParallelUpdateAnimationScenegraph`).
- **`bMTRendering:Display`** (`011c710c`, por omisión **0** en PC): enciende el `MTRenderingSystem`
  del Xbox 360. `Main::DrawWorld_DrawScene` reparte los objetos visibles en **dos pasadas de culling**
  y la segunda la hace el «Rendering Task Thread 2». No depende de nada más (`renderer.cpp`
  lo copia a `011f94b4`). nv-rs lo tiene traducido (`engine-typed/src/shader/tasks.rs`,
  `THREADS_ENABLED`). **Es justo la parte más cara del hilo principal medida (~30 %)**: el
  experimento natural es `bMTRendering=1`, una sola variable.
- Otros del Xbox, apagados en PC: `bUseThreadedAI`, `bUseThreadedParticleSystem`,
  `bUseThreadedMorpher` (0); `bRunActorMovementDuringRendering` (1).
- En la Switch nv-rs corre los hilos de verdad en paralelo (`NV_THREADS=real`, máscara de núcleos
  0x7), pero `NV_WAIT_SPIN_US` queda en 0 porque `available_parallelism` da 1 en Horizon.

### Bloque 6 — `bMTRendering=1` en la A (7/12)

- Única variable: `bMTRendering=1` en `[Display]` (`build/Fallout-switch-mt.ini`), entorno base.
- **Se cierra al cargar la partida, dos de dos** (`p6mt`, `p6mt2`), ~55 s después de Continue:
  `game thread 11: read of unmapped memory at 0000003c` en `BSCullingProcess::Process` (`00c4f070`)
  `< AccumulateSceneList (00b6bfc0) < MTRenderingSystem_TaskThreadCallback (00ba3190) <
  RenderingTaskThread::RunLinearTasks (00ba2d30)`: el «Rendering Task Thread 2» cullea un nodo
  que ya no está (o nunca llegó) mientras se carga la celda. No es la cámara automática: no se
  manda ningún comando.
- Sin datos de FPS del mundo (no llega). El `.ini` base quedó de vuelta en la SD.

### Bloque 7 — `bMTRendering=1` arreglado: no se cae, pero no acelera (7/12)

- **Causa del cierre del bloque 6** (pila nativa con `NVSW_FAULT_LOG` + `addr2line` sobre el ELF):
  `fn_00ba3190` (tarea del «Rendering Task Thread 2») → `AccumulateSceneList` → `bs_process_scene` →
  … → `register_object` → `batch::register_pass` lee `pGroups` del **batch renderer 1** del
  acumulador del mundo. La tarea del mundo (`AddAccumTask(.., m_88, .., 0x15, 1)`) pone el índice 1
  en el bloque del hilo (`+0x2bc`), pero el `.exe` de PC crea ese acumulador con **un** batch
  renderer (`BSShaderAccumulator(99, 1, 759)` en `Main::Main`); el del Xbox 360 tenía dos.
- **Arreglo** (`overlay/crates/engine-fallout-misc/src/units/fallout_misc/main.rs`): con
  `bMTRendering` encendido, `Main::Main` crea `m_88` con 2. Con 0, idéntico al `.exe`. Las otras
  tareas (sombras, agua, interfaz) usan el batch renderer 0 de acumuladores propios.
- Descartado en el camino: la mezcla de etapas entre hilos (registro `NVSW_MT_LOG`: 23 avisos por
  frame, siempre balanceados) y el dibujo nativo (`NV_NATIVE_DRAW=0` se caía igual). Queda en
  `shader/tasks.rs` la regla de «un dueño por vez» (nunca se activó; inofensiva) y los diagnósticos
  `NVSW_MT_LOG` y `NVSW_FAULT_LOG` (sólo con la variable).
- **Medición** (`p7mte`, escena fija, A, 460 MHz de GPU): sin cierres, imagen correcta, **10,9 FPS,
  92 ms, 814 dibujos** — lo mismo que sin `bMTRendering` (~11). Repartir el recorte de la escena no
  mueve el frame: el costo del hilo principal no está en el recorrido de esa mitad.

### Bloque 8 — perfil con y sin `bMTRendering=1` (7/12)

- `p8perf-mt` y `p8perf-base`: A, escena fija, 90 s quieto en el mundo (dos cortes de
  `NVSW_PERFIL_HOST` restados con `resta.py`, resueltos con `perfil_host.py` y `nvhost-a7d.elf`).
- **El segundo hilo de dibujo (hilo 17, `fn_00ba3190`) trabaja ~3 % del tiempo** y espera el 97 %:
  recortar su mitad de la escena es barato. Por eso `bMTRendering` no cambia el frame.
- **Hilo principal (hilo 5):** `world_pass` 38,5 % (mt) / 33,8 % (base), y casi todo es
  **dibujar**, no recortar: `batch::render_pass` → `render_standard` (~35 %), transparentes
  (`draw_alpha_group` ~24 %), `accumulator_draw`/`accumulator_finish` (~19 %). Es el código del
  juego armando cada uno de los 814 dibujos (shader, constantes, estados). Además `run_main` 16–22 %
  y la actualización de la escena (`update_downward`) ~15 %.
- Conclusión: la palanca no es el recorte en paralelo sino **el costo por dibujo en el hilo
  principal**. En el port anterior el «hilo de dibujo» (`NV_DRAW_THREAD`) dio 8,4 FPS: el
  principal lo esperaba ~56 ms en `00b63a90`.

### Bloque 9 — perfil detallado del hilo principal (7/12, `p9perf`)

- `NVSW_PERFIL_COMPLETO=5` (el principal es el hilo 5 en este port, no el 4) y 2.000 entradas
  inclusivas. Tiempo propio sumado por función con `addr2line` (script en el scratchpad).
- **Los transparentes no tienen un costo propio**: `render_next_alpha` sólo ordena atrás→adelante y
  llama al mismo camino por dibujo que los opacos (`render_group` → `standard_set_up_and_draw`).
  Su 18,5 % es ese camino aplicado a los grupos ordenados (incluye batch renderers enteros).
- Camino por dibujo (inclusivo, compartido): `standard_set_up_and_draw` ~9 % por entrada,
  `lighting30::setup_constants` 7,2 %, `setup_geometry_constants` 4,6 %, `render::stage::bind`
  4,6 %; propios chicos: `set_render_state`/`set_stage_state`/`apply_*` ~1,5 %,
  `texture_data` 0,65 %, `Recorder::emit`/`set_constants_with` ~0,7 %.
- **Candado global**: `KernelLock::acquire` 4,1 % + `svcArbitrateLock` 3,5 % + espera de condvar
  4,4 % ≈ 8–12 % del principal esperando a otros hilos (audio, IA).
- Despacho del motor (`call`/`vcall`/`push_frame`/`Store::load`) ~6 %. El 5,5 % «propio» de
  `with_stack` es el cierre inlinado de cada llamador, no costo del marco.
- Resto: recorte 8 %, scripts/NVSE ~6 %, audio 6 %, actualización de la escena ~12 %.

### Bloque 10 — el candado global medido (`NV_LOCK_STATS`, 7/12, `p10locks`)

- Escena fija con `NV_LOCK_STATS=sdmc:/switch/nv-rs-switch/locks.tsv` (sin compilar): 11,1 FPS, 89 ms.
- En los 1.665 frames de mundo el principal espera el candado del núcleo **1,43 % del tiempo**
  (811 esperas en total, 220 frames con alguna, ~1,3 ms por frame de media); objetos 0,08 %,
  `host_hold` 0,25 %, el candado del dispositivo 0.
- **Corrección del bloque 9:** el «8–12 %» sumaba tres renglones de la misma cadena anidada
  (`KernelLock::acquire` ⊃ `mutexLock`/`svcArbitrateLock` ⊃ espera del condvar). En el perfil la
  cadena entera es ~4 %; según las estadísticas, ~1,5 %. Techo de la palanca: 1,5–3,5 ms por frame.
- Lo que sí toma el candado: toda llamada a una importación de Windows que no sea reloj, D3DX o
  sincronización, y todo método COM (DirectSound `cursors_at` aparece en el perfil). Los hilos de
  IA esperan objetos ~11 veces por frame (`00b023f0`, 230 ms de mediana: duermen hasta el próximo
  frame, no es costo del principal).
- Decisión: el candado queda; se pasa al camino por dibujo (constantes de iluminación y geometría).

### Bloque 11 — `NV_DRAW_ITEMS=1` (registros de dibujo de nv-rs) en la A (8/12, `p11items`, `p11items2`)

- nv-rs ya trae la caché de preparación por dibujo: `NV_DRAW_ITEMS=1` (`engine-typed/src/draw/keep.rs`,
  apagada por defecto). Guarda lo que hizo la preparación de cada geometría quieta del mundo y la
  repite si no cambió nada; lo que sigue a la cámara (matrices, ojo, luces) se recalcula siempre.
- Overlay: `keep.rs` también escribe sus cuentas en `NVSW_ITEMS_LOG` (cada 40.000 dibujos), porque
  `stderr` no llega a la SD. NRO A bloque 11 = 120.368.241 B, sha256 `32c0c666f49267f1…`, ELF
  `build/nvhost-a11.elf`.
- Resultado: **peor**. 9,9 / 10,3 FPS (97–101 ms) contra 11,1 (89 ms), picos de 300–580 ms.
  Imagen correcta, 0 errores.
- Las cuentas (`p11items2/items.txt`): ~90 % de los dibujos se repiten (195.902 de 240.000); 7.501
  armados, 33.491 dibujados «a mano» mientras descansa una clave que se rompió.
  Microsegundos por dibujo: **armar 634, repetir 61, a mano 102** (50 en descanso). Del repetir,
  las preparaciones de cámara se llevan 22,6, el dibujo 14, las llamadas a setters 12,8.
- Lectura: repetir ahorra ~40 % por dibujo, pero los armados (634 µs), las claves en descanso y el
  costo de tenerlo encendido en el resto del dibujo se comen la ganancia en la Switch. Queda apagado.

### Bloque 12 — hilo de dibujo (`NV_DRAW_THREAD=1` + `NV_DRAW_THREAD_CHECK=1`) en la A (8/12)

- Sin compilar, escena fija. `p12draw`: **8,4 FPS / 119 ms**; `p12draw-sinesp`
  (`NVSW_GRUPOS_SIN_ESPERA=1`, del bloque 159 del port anterior): **8,2 FPS / 122 ms**. Base 11,1.
  Las dos cerraron bien, imagen correcta; los números calcan los del port anterior.
- `draw.txt`: el job del hilo de dibujo tarda **~56 ms por frame** (en main el mismo dibujo es ~31 ms:
  leer todo por el paquete casi duplica el costo) y el principal lo espera enseguida, ~57 ms:
  - con la espera de grupos, en `00b63a90` (600 de 600 uniones);
  - sin ella, en `00875110` (el dibujo en primera persona, que viene justo después): misma espera.
  No hay solapamiento: entre el corte y la primera unión el principal casi no tiene trabajo.
- Techo aunque se solapara perfecto: principal ~58 ms + corte ~2 ms contra un job de 56 ms →
  ~16–17 FPS. Para solaparlo, el primera persona y el resto de la cola del frame tienen que ir
  también al hilo de dibujo (o no unirse hasta el próximo OnIdle), y el job tiene que costar lo
  mismo que en main. Es trabajo del motor de nv-rs (el diseño es suyo, «experimental»).

### Bloques 13–16 — perfil por línea y quién bloquea al hilo principal (8/12)

- **13 — tabla de líneas**: `build.sh` pasa `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only` (variable `DEBUG_INFO`):
  el ELF trae `.debug_line` y el perfil llega a archivo:línea; el NRO no cambia. Evidencia `build/console/p13perf/lineas.txt`.
  Tiempo propio del hilo 5 en el mundo: `engine.rs` (with_stack/call/vcall/push_frame) 8,9 %, esperas del núcleo
  (`svcArbitrateLock` + `svcWaitProcessWideKeyAtomic`) 7,6 %, `shader/state.rs` 4,3 %, `Store::load` 2,2 %,
  `accumulator.rs` 1,9 %, `mem.rs` 1,8 %, `batch.rs` 1,7 %, `culling/bound.rs` 1,6 % (plane_distance con x87).
  El resto, debajo del 1,3 % por archivo: **no hay un punto caliente**, el costo está repartido.
- **14 — pilas de las esperas**: el perfilador guarda la pila entera de cada muestra del hilo `NVSW_PERFIL_HILO`
  parada en `svcArbitrateLock`/`svcWaitProcessWideKeyAtomic`/`svcWaitSynchronization` (líneas `C n dir…`).
  **Arreglo del perfilador**: recorría la pila de un hilo cuyo `sp` caía fuera de toda región; `svcQueryMemory`
  contesta el hueco sin mapear que empieza en 0 y leía la dirección 0 (Data Abort en `perfil_host::bucle`,
  `p14perf2`). Ahora sólo recorre regiones mapeadas y legibles. Es la causa probable de los cuelgues al cerrar con
  el perfilador encendido (dos seguidos, con Atmosphère caído): con el arreglo, `p16mundo` cerró limpio.
- **15 — `NV_RENDER_THREAD_FRAMES=2`**: 11,0–11,3 FPS, igual que la base (11,1). En toda la sesión el 80 % de las
  esperas era `Present` → `submit` (el hilo de render), pero eso es del menú y la carga: en el mundo no pesa.
- **16 — esperas del mundo** (`p16mundo/esperas.txt`, B − A): **8,2 %** del hilo 5. ~4 % es el candado del núcleo
  tomado por el hilo de audio (los métodos de DirectSound corren bajo él por estar en el área de la plataforma:
  `get_frequency` de JIP, `update_voices_together`), ~1,5 % el candado de `malloc` de newlib (scripts, partículas,
  `strgtold12_l`), el resto migajas. Sacar DirectSound del candado exige auditar `dsound.rs` (8.920 líneas) y da
  ≤3 ms. **Conclusión: el hilo principal está ~92 % calculando, repartido; ningún cambio chico llega a −5 ms.**

### Bloques 17–18 (8/12) — parches de nv-rs-nx y base nueva de nv-rs

- **17:** traídos de antoxa2584x/nv-rs-nx (rama switch-nro): caché de preparación (`NV_SETUP_CACHE`,
  `setup_cache.rs`), registros guardados con dibujo nativo + `NV_SETUP_TIME`, y `FindFirstFileA` /
  `GetFileAttributesA` preguntando al disco sin el candado del núcleo (adaptados a nuestras cachés
  del 96/106). El hilo de cierre de comandos (155a9de8) no aplica: overlay-a ya tiene el suyo.
- Escena fija (FPS): base 11,0; +SETUP_CACHE+SORT_DRAWS 11,0; +NV_PAR_TASKS=3 10,9;
  +PAR_RENDER+PAR_BONES 10,5. INI: bUseThreadedAI=1 11,0; +partículas/sangre/caras 11,0;
  bMultiThreadAudio=1 10,6. **Ningún interruptor mueve los FPS.** `NV_SETUP_TIME` no imprimió nada
  en nuestra escena; el perfil por línea del 13 ya daba ~4 % para la caché de estados.
- **18:** pin a nv-rs `fe101090` (8/12; resto del runtime de C, x87 y animación de Gamebryo nativos,
  9.518 funciones). Un conflicto en `engine-core/src/engine.rs` (marcas de arranque + flag de
  precisión), resuelto. Escena fija: **11,3** (base) y **11,1–11,2** (con caché): +3 %.
- nv-rs-nx: sus 15–20 FPS en exteriores son con la CPU a 1785 MHz por defecto; a 1020 da lo nuestro.
- Pendiente: audio fuera del candado (~3 ms), asignador con caché por hilo (~1 ms), LTO thin + PGO.
- **19:** `dsound.rs`: `CommitDeferredSettings` (cada frame, desde el hilo de audio, bajo el candado
  del núcleo) recalculaba el 3D de *todos* los buffers 3D; ahora sólo los que suenan, y `Play`
  pone al día el buffer 3D que arranca. Escena fija: **11,4 y 11,5** (antes 11,2–11,3). Falta
  escucharlo en una partida (posición de sonidos 3D al arrancar).

### Opciones pendientes (8/12, de NVForever y OpenMW)
- a) Medir si los tirones (diálogos, exteriores) coinciden con la primera reproducción de un sonido;
  si sí, decodificar voz/sonidos fuera del hilo principal (NVForever #1428: 9–15 ms por sonido nuevo).
- b) INI: límites de IA en escenas con mucha gente; `iNumHavokThreads` 2/3; menos precarga de celdas
  (`bBackgroundCellLoads`, búfer de celdas exteriores) — OpenMW Switch llegó a 30 en Vivec con física
  en hilo aparte, oclusión y precarga apagada.
- c) Promedio: sólo más código nativo de nv-rs; al final OC/LSFG.
- No sirve: repartir en hilos funciones chicas (NVForever midió que un solo hilo es más rápido;
  coincide con NV_PAR_TASKS/PAR_RENDER/PAR_BONES sin ganancia).
- Cuando haya RAM libre: repasar todo (repos, notas, perfiles) buscando ideas nuevas.
- **20 (LTO thin):** `LTO=thin TARGET_SUB=target-lto` en build.sh (target propio). Escena fija 11,2 y 11,1
  contra 11,4–11,5 del 19: sin ganancia (igual que el bloque 137 del port anterior). La SD vuelve al 19.
  El enlazado LTO roza los 7 GB: el script lo mató la falta de RAM y el contenedor terminó solo.

### Perfil por función del hilo principal, bloque 19 (p19perf, 8/12)
Herramienta: `~/fnv/herramientas/perfil_funciones.py perfil-B.txt,perfil-A.txt nvhost.elf 5 [top]`
(agrega el tiempo propio por función con `nm -S`; B menos A sin recorte). Resultado en
`build/console/p19perf/funciones.txt` y `crudo.txt` (sin colapsar closures).
- Código traducido "crudo" (fn_/run_): **1,8 %**. Lo caro ya es nativo de nv-rs (engine_typed, 56 %) más
  su maquinaria (Engine::call/vcall/push_frame/Store::load/zero_raw, ~7 %) y marcos de pila emulados
  (`with_stack`, 11 %: los cuerpos de funciones nativas que reservan pila en la memoria emulada).
- Grupos: matemática de matrices (multiply 2,0, compose 1,3, invert 0,65, inverse_4x4 0,4, transpose
  0,3, rotate 0,7, row 0,2, d3dx matrix 0,5) ~6-7 %; estados de render (set_render_state/stage/sampler/
  texture/blend/alpha, apply_*) ~5 %; culling (plane_distance 1,6, read_children_ahead 0,9, do_culling,
  bound_update, update_world_transform) ~4,5 %; grabación d3d9 (Recorder emit/set_constants, Bits::take)
  ~2 %; hash SipHash de std (`RandomState::hash_one`) ~1 %; sin símbolo ~6 %.
- Ninguna función pasa del 2 %: no hay un punto caliente. Reescribir los grupos de arriba para que
  trabajen en registros (sin marco de pila emulado ni memoria emulada) podría dar ~10-15 % en total.
- **21:** `dispatch/math.rs`: `multiply` (0043f8d0) y `compose` (0062c250) en registros (sin marco de
  pila emulado ni copia), mismas lecturas antes de escribir, mismos pasos del slicer, sólo en release
  sin call trace/bloques chequeados y con todas las llamadas directas. Escena fija **11,6 / 11,5**
  (19: 11,4–11,5). Goodsprings se ve bien (`build/console/p21vista2/mundo.jpg`). El script de build se
  cortó por RAM; el contenedor terminó solo y el NRO se armó a mano.
- **22:** `transpose` (004768c0), `invert_non_uniform` (004b4880) e `inverse_4x4` (00c4c2d0, fixed=0) en
  registros, mismas reglas que el 21 (más: el destino igual al origen o sin superponerse). Escena fija
  **11,8 / 11,8** (21: 11,5–11,6). Goodsprings idéntico al 21 (`build/console/p22vista/mundo.jpg`).
  Nota: para entrar al mundo a mano, `corrida.py --pasos lanzar,menu` y después `--pasos continuar`
  en otra llamada (los clics sueltos se pierden).
- **23:** `culling/update.rs` `update_world_transform` (00a68bf0): el producto padre×local con
  `compose_registers` directo a `world` (sin local ni copia). Escena fija **12,2 / 12,3** (22: 11,8).
  Goodsprings bien (`build/console/p23vista/mundo.jpg`). Con la swap de 8 GB el build no se cortó.
  Para entrar al mundo a mano: tras `continuar`, a veces queda el «Yes/No»: un `click B` más.
- **Perfil del 23 (p23perf):** los marcos de pila emulados casi desaparecieron (queda `render::stage::apply`
  1,1 %). `esperas.py` (`~/fnv/herramientas/`) resuelve las pilas de espera, pero las líneas `C` son
  ACUMULADAS desde el arranque (carga y menú incluidos): el 7,8 % «esperando al hilo de dibujo en
  present» es de la carga; en el mundo `perf.txt` da `main espera: present 0,0-0,2 ms` y el render ocupado
  13-14 ms de 80. `NV_RENDER_THREAD_FRAMES=2`: 12,1 (sin ganancia, descartado).
- Lo que queda propio del hilo principal está repartido: Store::load 2 %, Engine::call/vcall 3,3 %,
  estados de render ~5 % (ya livianos: `capture::own_at` + comparación), test de planos 1,6 % (emulación
  x87 exacta, no se toca).
- **Hilo de dibujo sobre el 23** (`NV_DRAW_THREAD=1` + `_CHECK=1`, p23draw-a/b): **8,7 FPS** contra 12,25.
  Sigue igual que en el bloque 12; descartado.
- **Repaso (8/12)**: MultithreadedPhysicsNV no aplica (física ~2,5 % del principal en el perfil
  inclusivo). FNV-NX/F3NX (recompilación de la versión de 360) sin medición en Switch: camino a
  largo plazo. Perfil inclusivo del 23: armado del dibujo (`world_pass`) ~36 %, culling (`bs_process`) ~28 %.
- **24:** `render/stage.rs` `apply` sin su marco de 0x10 (`apply_registers`): `cached_stage_value` y
  `texture_data_values` devuelven valores; mismo orden de llamadas y slice steps.
  Escena fija **12,4 / 12,1** (23: 12,2/12,3): dentro del ruido, ~+0,5 % como mucho. Imagen igual
  (`build/console/p24vista/mundo.jpg`). Se queda (correcto y no cuesta). El script de build fue cortado
  por falta de memoria; el contenedor terminó solo y el NRO se armó a mano.
- **Etiqueta de bloque:** desde el 18 el log decía «bloque 17» porque `build.sh` compila
  `work/nv-rs-a/crates/nvswitch` y el PARCHE sólo se subía en `crates/nvswitch`. Era sólo la etiqueta
  (diff de una línea). Ahora se copia `crates/nvswitch/src/bin/nvhost.rs` al árbol antes de compilar.

### B, paso 2 — device, imágenes, cadena y pasadas con clear (8/12)

- `wgpu-dk` usa `bridge.c` del puente anterior tal cual (copiados `native/bridge.c`, `build.rs`,
  `dk.rs`, `ffi.rs`; `conv.rs` sin `format_capabilities`, que era de wgpu-hal).
- `nativo.rs`: `dkp_open` al pedir el dispositivo, un fence por envío y **la basura**: sin wgpu-core
  nadie espera a la GPU antes de soltar un recurso, así que los `Drop` (textura, vista, lista de
  comandos) anotan el recurso con el último envío y `recoger()` (al principio de cada `submit`)
  libera lo que el fence ya pasó.
- Texturas y vistas con su imagen y vista de deko3d (`textura_nativa`, `vista_nativa`, como el puente).
- Superficie: cadena real (2-3 imágenes RGBA8 con Render|Present|HwCompression), `dkp_acquire`,
  `dkp_present`, el intervalo del panel; se rehace si falta.
- `ejecutar.rs`: un `dkp_cmd` por envío; las pasadas abren sus adjuntos con sus clears
  (`dkp_pass`/`dkp_end_pass`). Copias, cómputo y lo grabado dentro de las pasadas: pasos 3-5, se
  cuentan (`[wgpu-dk] envío N: ... comandos todavía sin ejecutar`).
- Pruebas de `wgpu-dk` en la PC: 4/4 (desde `work/nv-rs`, `--target x86_64-unknown-linux-gnu`: el
  `raw-window-handle` parcheado sólo está en el árbol). `build.sh check` de la B para Horizon: exit 0.
- Lo esperado en la consola: el menú sin dibujos (sólo los clears) y `primer frame presentado`.
- **Prueba en la consola (8/12 20:28, NRO B 0.24, `ea02088e…`)**: arranca, `deko3d abierto`,
  `cadena 1280x720 de 3 imágenes, 1 vblank(s)`, `envío 1: 1 pasadas ejecutadas, 1 clears`,
  `primer frame presentado`. El usuario: **sonido y mando andan, imagen negra** (el clear del juego;
  sin dibujos todavía). Sin cuelgues ni pánicos fuera de la prueba de desenrollado. Lo que pide el
  juego y todavía no se ejecuta: clear de buffer y copia de buffer (paso 3), cómputo (paso 5).
  Evidencia en `build/console/b2/`.
- La B tiene ícono propio (`assets/icon-b.jpg`, invertido con una «B»); `build.sh` lo elige solo.

### B, paso 3 — memoria: buffers reales, escrituras de la cola, copias y lecturas de vuelta (8/12)

- Buffers con memoria de `bridge.c` (`dkp_buffer`; los `MAP_*` en el pozo sin caché de GPU). En cero
  como promete wgpu: los mapeables o mapeados al crearse, desde la CPU; los demás, con un clear de
  GPU al principio del próximo envío. Se liberan por la basura del fence (`dkp_buffer_free` supone
  que nadie los usa más).
- `memoria.rs`: `write_buffer`/`write_texture` quedan pendientes y van **al principio del próximo
  envío**, desde **un** intermedio por envío (filas de textura reacomodadas a 256 B). Si lo
  pendiente pasa de 32 MiB se envía solo.
- `ejecutar.rs`: un envío = escrituras → barrera → listas. Copias y clears de buffer y textura
  ejecutados; **barrera conservadora entre comando y comando** (`Image|Shader|L2Cache`) hasta el
  paso 6.
- `map_async` y `on_submitted_work_done` salen cuando el fence pasa el último envío (antes,
  en el momento); `poll(Wait)` espera a la GPU.
- Pruebas en la PC: 5/5 (nueva: el reacomodo de filas de `write_texture` con BC1, capas y mip 2x2).
- **Consola (8/12 20:46, NRO B `789bfa30…`, lanzada por el forwarder con `scripts/perf/forwarder.sh b`
  y devuelta a la A después)**: menú a los ~60 s (`pantalla menu`), estable; a los 1800 envíos:
  3773 pasadas, 348 copias, 4368 escrituras de la cola (37 MiB). Lo único sin ejecutar: **cómputo**
  (174, paso 5). Pantalla negra, como se esperaba. Evidencia en `build/console/b3/`.

### B, paso 4 — shaders y pipelines nativos (8/12)

- `shaders.rs`: el WGSL se parsea y valida con naga al crear el módulo; las ranuras por etapa salen
  de la disposición del pipeline (misma regla que `create_pipeline_layout` del puente); GLSL 450 con
  las mismas opciones del puente; DKSH con UAM en la consola y `shader_cache.rs` copiado
  (`sdmc:/switch/nv-rs-switch/shader_cache_b`, carpeta creada desde la PC).
- `pipelines.rs`: `ffi::PipelineDesc` + `dkp_pipeline` (y `dkp_compute_pipeline`) al crear el
  pipeline de wgpu, como el puente. Lo que falla queda sin objeto y con su motivo en el log.
  Disposición automática: nv-rs la usa sólo en los cables finos de las sombras (sin recursos), así
  que va una vacía; con recursos sería un error.
- **El GLSL sale igual que en la A**: `shader_cache_b` se sembró con los 111 programas de
  `shader_cache_a` y la B no compiló ninguno.
- Pruebas en la PC: 6/6 (nueva: WGSL → ranuras → GLSL con la textura combinada en su ranura).
- **Consola (8/12 21:13, NRO B `6cb8e268…`)**: menú estable, **12 pipelines creados, 0 sin crear;
  14 programas de la caché, 0 compilados**. Pantalla negra: los dibujos son el paso 5. Evidencia en
  `build/console/b4b/`.

### B, paso 5 — dibujos y cómputo: **el menú y el mundo se ven** (8/12)

- `dibujo.rs` (sólo consola): el codificador del puente sobre lo grabado. Las ranuras de los grupos
  se resuelven **al dibujar**, con la disposición del pipeline atado (lo grabado no la trae);
  texturas combinadas con su muestreador (muestreadores con `dkp_sampler` ahora), inmediatos a un
  uniform buffer (`dkp_upload`), índices sin repetir el mismo, despachos con barrera después.
- **Consola (8/12 21:30, NRO B `3ec94606…`)**: menú **idéntico al de la PC** (fondos, textos,
  selección, transiciones); «Continue» → **Goodsprings de noche correcto** con HUD, vegetación y
  cables. A 6600 envíos: 1.019.774 dibujos, **0 salteados**, 0 comandos sin ejecutar, 82 pipelines
  y 0 fallidos, 85 programas de la caché y 0 compilados.
- **FPS en el mundo (misma partida que la escena fija): 11,0–12,4**, como la A (12,1–12,4): manda el
  hilo principal (lógica ~80 ms). Render ocupado ~11–12 ms, cola ~6 ms (envío 5 ms, con la barrera
  entre cada comando). Capturas y logs en `build/console/b5/`.
- Forwarder devuelto a la A (`91f0046d…`).

### B, paso 6 — barreras por riesgo y la primera medición A contra B (8/12)

- `riesgos.rs`: cada comando declara qué lee y escribe (grupos, vértices, índices, adjuntos,
  copias); la barrera va sólo con lectura tras escritura, escritura tras lectura o escrituras que no
  sean de adjuntos de pasadas. Una fija al principio de cada envío. `NV_B_BARRERAS=todas` vuelve a
  la del paso 3. Prueba nueva en la PC (7 en verde).
- **Consola (NRO B `0332880a…`, `scripts/perf/pipboy-fps.sh`)**: 18.007 barreras en 4.200 envíos
  (~4,3 por envío; antes ~1 + una por comando, ~6,6), 0 dibujos salteados; menú, mundo y Pip-Boy
  correctos (`build/console/b6pip/`).

| Escena (misma partida) | A (`91f0046d`) | B paso 6 |
|---|---|---|
| Mundo, quieto 40 s | 12,00 FPS | 12,28 FPS |
| Pip-Boy abierto 40 s | 6,50 FPS | 6,50 FPS |

- **Lectura**: en el Pip-Boy las dos esperan a la GPU ~150 ms por frame (A: `swap 151`; B: `cola
  envío 142`, con 202 dibujos). No es costo del controlador ni de las barreras: es trabajo de GPU.
  Lo siguiente es medir **tiempo de GPU por pasada** (timestamps de deko3d) en el Pip-Boy para ver
  qué pasada se lleva los 150 ms.

### B — tiempo de GPU por pasada (`NV_B_GPU_TIEMPOS=1`, 8/12, `build/console/b7gpu/`)

- `tiempos.rs`: timestamps de deko3d antes y después de cada comando del envío; se leen al pasar el
  fence y van al log cada 4 s sumados por pasada (etiqueta, medida, adjuntos). El reloj de la GPU
  cuenta en marcas de 384/625 ns: la corrida (NRO `e251ad52…`) se hizo sin la conversión y los
  números de abajo ya están **corregidos ×625/384** (con eso el total del Pip-Boy da 153 ms, justo
  el frame medido). El código ya convierte.
- **Mundo** (Goodsprings de noche, 12,15 FPS = 82 ms): GPU **~24 ms** por frame (3 pasadas 640x480
  con z, 125 dibujos c/u, ~20 ms; sombra 256x256 ~2 ms). La GPU está ociosa 70 % del frame:
  manda la CPU.
- **Pip-Boy** (6,5–6,9 FPS = 154 ms): GPU **~153 ms** por frame, todo el frame:

  | Pasada | Por frame | GPU por frame |
  |---|---|---|
  | 1280x960, 1 color, 50 dibujos | 2 | **72,8 ms** |
  | 640x480 con z, 24 dibujos | 4 | **65,8 ms** |
  | 256x256, 1 dibujo | 3 | 9,0 ms |
  | 640x480, 1 dibujo | 1 | 4,3 ms |
  | blit 1280x720 | 1 | 1,4 ms |

- Lo siguiente: tiempo por dibujo (por pipeline) dentro de esas dos pasadas, para saber qué shader
  se los lleva (sospecha: el desenfoque `fBlurRadiusPipboy=3.5` y las líneas de barrido).

### B — tiempo de GPU por dibujo en el Pip-Boy (8/12, `build/console/b8gpu/`, NRO B `3e14f094…`)

- `tiempos.rs`: además de por pasada, un timestamp después de cada dibujo; se suma por pipeline y
  medida de la pasada, y el WGSL del fragmento de los más caros va a `gpu-shaders.txt`.
- **Un solo dibujo se lleva 60,7 ms de los ~153 del Pip-Boy**: el fragmento `fs255346e1` a 1280x960,
  1 por frame. Es el desenfoque de la pantalla del Pip-Boy: 9 lecturas de `t0` alrededor del píxel,
  más `t1`, `t2` (líneas de barrido, coordenadas × `c0.w`) y `t3`, con `textureSampleBias`. Son ~15 M
  lecturas por frame: tendría que costar unos pocos ms. Sospechas por revisar: el muestreador del
  juego (anisotropía o filtro de `t0`), el formato/tamaño de `t0` o el sesgo de LOD. La A tiene el
  mismo costo (6,5 FPS): es común a las dos.
- Lo demás: `fsee7b8703` 640x480, 12 dibujos, 10,4 ms; `fse2b4026c` 1280x960, 99 dibujos, 9,8 ms;
  `fs9bf41089` 8,8; `fs9f899e1a` 8,7; `fs8d7648c8` 256x256 7,4.
- Queda para después: el usuario eligió ir primero al hilo de dibujo.

### Hilo de dibujo — medición e1 (8/12, A `91f0046d`, `build/console/e1base`, `e1hilo`)

- `scripts/perf/etapas-mundo.sh`: entorno base + `NV_STAGE_TIME`/`NV_FRAME_LOG` (+ extra), 60 s en el
  mundo. `frames.tsv` sale **vacío**: el `BufWriter` se vacía al salir y la app se cierra con HOME.
  Para la próxima: bajar las columnas por otro lado o vaciar cada N frames.
- Mundo: base **12,0 FPS**; `NV_DRAW_THREAD=1` **7,8–9,1** (los 14,6/13,8 del final son V.A.T.S.:
  un bighorner atacó y en V.A.T.S. el dibujo vuelve al principal; captura `e1hilo/mundo.jpg`).
- `draw.txt` (600 frames): el trabajo del hilo de dibujo tarda **~50 ms** por frame (en el principal
  ~29) y el principal lo espera **51 ms por frame en `00b63a90`** (la cuenta del grupo de refracción
  del acumulador). Sin esa espera (`NVSW_GRUPOS_SIN_ESPERA=1`, bloque 159 del port anterior) la
  espera se corre a `00875110` (el resto del dibujo del frame) y una corrida leyó la dirección 0.
- Conclusión: tal como está en nv-rs, el hilo de dibujo no puede solaparse. Todo lo que sigue al
  mundo en el mismo frame (normales de refracción, primera persona, agua, interfaz) usa el
  acumulador. Para ganar hace falta que el resto del frame también vaya al otro hilo y que el
  principal siga con el frame siguiente (modelo NVForever), y que el trabajo cueste en ese hilo lo
  mismo que en el principal.

### Pausa (8/12)

El usuario pausó el port. Estado: A en el forwarder (`nvswitch-a24.nro`, `91f0046d…`), entorno base en
la SD, consola cerrada. Opciones abiertas, sin decidir: render con un frame de desfase (techo ~18–20 FPS),
candado propio de DirectSound + funciones en registros (~+5 %), desenfoque del Pip-Boy (`fs255346e1`,
60,7 ms de GPU), pin a `0b057a66`. `etapas-mundo.sh` deja `frames.tsv` vacío: arreglarlo antes de usarlo.

SD limpiada el 8/12 (pedido del usuario): se borraron `nvswitch-nulo.nro` y `nvswitch-a5.nro`. Quedan
`nvswitch.nro` (el del forwarder, hoy la A 0.24) y `nvswitch-b.nro`. En sphaira, mientras la B está en el
forwarder se ven dos «nv-rs switch B»: es el mismo nombre en los dos archivos.


### Bloques 25–28 (11/12) — opciones del launcher en el panel L + R + − (B)

- **25** (sin commit hasta acá): `NVSW_MUTEX_GIRO_US`, el giro de `mutexLock` antes de dormir
  (`compat.rs`, `build.rs`). Sin medición propia anotada.
- **26:** dos filas nuevas en el panel, «Hilos del juego» (`bSteppedThreads`) e «Hilo de dibujo»
  (`bRenderThread`), y `nvhost` las lee de `settings.ini` en vez de fijar `render_thread = true`
  (`NV_RENDER_THREAD` del entorno sigue mandando). NRO 0.26 `e868ca17…`.
  Medición en la B, quieto en la misma zona (`build/console/b26base`, `b26rt0`): con ~310–370 dibujos
  **18,3–19,3 FPS con el hilo propio contra 18,4 en el principal**; con ~580–620 dibujos **14,1–14,2
  contra 13,4–13,5**. El hilo de render propio no cuesta nada y gana ~5 % con carga: queda «Propio».
- **27:** el panel no cambiaba nada salvo el contador, por tres causas:
  1. escribía `own/.../Fallout.ini` y `FalloutPrefs.ini`, que el arranque pisa con
     `Fallout-switch.ini` / `FalloutPrefs-switch.ini` (bloques 104 y 148): ahora escribe en esas copias;
  2. el host sólo lee las claves `[nv-rs ...]` del `Fallout.ini` en una partida del launcher
     (`host::fixes::is_play_run`: `NV_SETTINGS` puesto y ninguna variable de prueba ni de arreglo):
     `nvhost` pone `NV_SETTINGS=sdmc:/switch/nv-rs-switch/settings.ini` y lo dice en el log
     (`bloque 27: partida del launcher: se leen las claves [nv-rs ...]`);
  3. las distancias iban en `[Display]` y el juego las lee de `[LOD]` y `[Grass]`.
  Además: `640x480` y distancias «Switch» en las listas (si no, guardar las pisaba), el perfil ya no
  toca `iNumHWThreads`/`bUseThreadedAI`/`iMinGrassSize`, y una **pestaña nv-rs** con la tabla del
  launcher (`host/data/game_ini.tsv`, sin las claves de Gráficos ni las que sólo sirven en Windows):
  57 opciones, Izq/Der cambia, A guarda. Pestañas: Gráficos, nv-rs, Mods, Debug. NRO 0.27 `7e57213d…`.
  Verificado en la consola: `FalloutPrefs.ini del juego = … 1280x720` y reflejos encendidos después de
  guardar en el panel. A 1280x720 con reflejos la escena cae a **12–14 FPS** (entrada con retraso).
- **28:** el panel guarda solo al cerrar (B o L + R + −) y al cambiar de pestaña si quedó algo sin
  guardar (antes sólo la A de la misma pestaña). NRO 0.28 `adde9a72…`, en `nvswitch-b.nro` y en el
  forwarder (`nvswitch.nro`), SHA verificado bajándolo. Sin probar todavía en la consola.

### Bloque 29 (14/12) — base nueva: nv-rs main 8da4958c

- Recuperación: el commit local 9f0f2f2 (bloques 25–28) quedó en `~/fnv/archivo-942ddce7/nv-rs-switch.bundle`
  (Freebuff archivó y borró el proyecto 942ddce7 el 13/12). Rearmado desde el registro sobre esta rama
  (`switch-bloques-25-28`), los 4 archivos son idénticos al bundle y el NRO B 0.28 compilado de nuevo da
  **el mismo SHA** que el de la SD (`adde9a72…`): el build es reproducible. ELF en `~/fnv/nro/nvhost-b28.elf`.
- Base: `nv-rs-phase.zip` (main 8da4958c, ~11.500 funciones nativas, 14/12) importado sobre f03e427e.
  Fusión del bloque 28 con tres conflictos:
  1. `engine-platform/src/d3dx.rs`: `file_bytes` de upstream (no lee más allá de lo que describe el
     encabezado DDS) + el cambio de texturas del bloque 80 aplicado sobre esos bytes;
  2. `engine-typed/src/shader/mod.rs`: los módulos nuevos de upstream + `setup_cache`;
  3. `host/src/lib.rs`: `this_display` devuelve dos valores (upstream sacó el rechazo de tarjetas sin
     BC); `horizon_display` se adaptó.
- Build: en la PC el `rustc` de `engine-typed` llegó a 4,5 GB y el OOM lo mató (14/12 19:34, con `-j 1`).
  Desde ahora se compila en GitHub Actions (`.github/workflows/switch-build.yml`, runner de 16 GB, `-j 3`,
  ~23 min en frío; libs de deko3d/uam del release `deko3d-libs`). El artefacto trae el NRO y el ELF.
- NRO 0.29 `2ec91950…` (run 49412719065), en `nvswitch-b.nro` y en el forwarder (`nvswitch.nro`), SHA
  verificado bajándolo. ELF en `~/fnv/nro/nvhost-b29.elf`.
- **Escena fija de la 0.29 (14/12, 1280x720, entorno de la SD: `DKP_CHUNK_POOL=128`,
  `DKP_SUBMIT_UNLOCKED=1`, `NV_NATIVE_DRAW=1`):** log «build del parche 29», 0 aborts, 180 s quieto
  sin crash. **9,7 FPS** de mediana (14 tramos, 8,8–14,1), 103 ms por frame, peor 238 ms, **lógica
  103 ms**, 941 draws. El render ocupa ~8 ms: el freno sigue siendo el hilo principal. Más lento que
  lo anotado antes (12,2–12,4 en el bloque 24 de la A; 12–14 en el 27 a 1280x720 con reflejos), pero
  esas no son corridas iguales: falta el perfil para saber si la caída es de la base nueva.
- **Perfil del host (14/12, `perfiles/b29/`):** `NVSW_PERFIL_HOST=1`, `COMPLETO=5`, `HILO=5`, cortes a
  90 s en el mundo (9,4 FPS, 941 draws). El principal sigue siendo el hilo 5. Ojo: `resta.py` recorta
  a 2.000 direcciones por hilo (perdía el 46 % del hilo 5); usar `perfil_funciones.py B,A`.
  **`with_stack` volvió a 7,9 %**, y lo que más pesa son `compose`, `invert_non_uniform`,
  `update_world_transform`, `inverse_4x4` y `transpose`: los caminos en registros de los bloques
  21–24 no se toman con la base nueva. Plan completo en `PLAN-CPU.md`. El `entorno.txt` de la SD
  volvió a las tres líneas de arriba.
- **corrida.py, lo que falla hoy** (arreglado sólo en una copia del scratchpad; falta pasarlo acá):
  1. `TITULO`: la tarjeta «nv-rs switch B» es **`05FC7BA04DE58000`**, no `056D48DC072F2000`.
  2. `build/console/referencias/` no existe en este repo (se perdió con el proyecto de Freebuff):
     faltan `home-nvrs-seleccionado.jpg` y `aviso-cerrado-por-error.jpg`. Se rehacen con una captura
     (`sysagent.screen`) mirada antes de usarla; `cerrar` tiene que tolerar que falte el aviso.
  3. `ZONAS` compara la **primera** tarjeta del HOME. Después de jugar, la B queda primera; si otra
     app se abrió después, queda más atrás y la búsqueda se mueve: mirar la captura antes de lanzar.
  4. La copia de `Save1_Exterior.fos` apunta a `$PORT_ANTERIOR/...` (literal, no existe). La buena
     está en `~/fnv/backup-sd-nvrs-2026-12-07/switch/nv-rs-deko3d/own/game/Documents/My Games/
     FalloutNV/Saves/Save1_Exterior.fos` (SHA `47e8806b…`, el que verifica el script).
  5. El `.ini` de la SD (`Fallout-switch.ini`, 20.423 B) **no es** el de `config/`: para medir sin
     cambiar nada, bajarlo y pasarlo como `--ini`.
- **Espacio:** el scratchpad vive en `/tmp/claude-1000`, que tiene cuota. Un ELF de la B pesa ~700 MB:
  no dejar copias ahí; guardarlos directo en `~/fnv/nro/`.

### Bloques 30–32 (14/12) — familias typed apagadas por registros encima (PLAN-CPU paso 1)

- **30:** log en `stderr.txt` (`[typed] …`) de las familias encendidas (53, todas las reales) y de
  cada registro que apaga una. Ocho familias pasaban a ir **enteras** por dirección: `dispatch` (9)
  por el inflate del host (`00b43fe0`, `host/src/native_inflate.rs`), `topic_search` (5) por JIP
  (`0061a310`), `script_lines` (12) y `scripts` (11) por xNVSE/JIP, `wrapped` (42) por
  `host/direct_files.rs`, `interface` (44) por JIP, `havok` (49) y `main` (56) por
  `host/phys_blend.rs`. Por eso `compose`, `invert_non_uniform`, etc. volvían a `with_stack`.
  La escena no se midió: la carga se trabó (el atasco conocido de las secciones críticas del
  cargador, `011d5a9c`, ver «Bloque 4»; no lo trae este cambio).
- **31:** lista fija con esos 8 miembros. 9,8 FPS (sin cambio): detrás de cada uno había más
  registros en las mismas familias (`00b45db0` inflateEnd, `004512a0`, `005e1160`, `007304b0`,
  `008705d0`). El análisis estático no sirve (las traducciones registran casi todo: 6.822 cruces).
- **32:** arreglo general en `engine-core/src/typed/mod.rs`: en una familia en modo `on`, lo
  registrado encima de un miembro saca **sólo esa dirección** del modo directo (`State::overridden`,
  mirado en `typed_direct` sólo por las familias que tienen alguno). Límite documentado: una
  llamada de Rust a Rust sin `typed_call!` a ese miembro no ve lo registrado. Las familias
  `dual`/`moved`/`freed` siguen como antes.
- La CPU en el mundo está a **1020 MHz**; en las pantallas de carga sube a 1785 (lo hace el sistema).
- **32 medido:** 9,9 FPS (escena), 9,8 con perfil. Las familias quedan en directo (19 direcciones van
  por dirección) y `compose_registers` aparece en el perfil: los caminos en registros se toman, pero
  el frame casi no cambia (el mundo de la 0.29 dibuja 941 draws contra 814 en el bloque 24). Efecto
  lateral: `.text` +17,6 MB porque la búsqueda quedó en línea en cada `typed_call!` → **33** la saca.
- `medir.sh` con `PERFIL=1` cortaba el perfil durante la carga de la partida (23 % de «sueño» en
  `install_io_wait` era la carga, no el mundo): ahora espera >600 draws en `perf.txt`.
- Perfil del mundo del 32 (`perfiles/b32/`): `render_pass` 43 % inclusivo, culling (`bs_process`)
  31 %, `run_main` 17 %, `update_downward` 14 %, scripts 7 %; el principal espera ~5 % a los hilos de
  IA (`scripts after the AI tasks`, `wait_without_taking` → `svcSleepThread`). `with_stack` 5,4 %
  repartido en funciones de ≤0,4 % cada una.

### Bloques 33–35 (15/12)

- **33** (búsqueda de pisados fuera de línea): escena **10,1 FPS** / 99 ms. Variantes sin compilar:
  `NV_CULL_COMPACT=1` 10,3 (y 10,6 en la corrida de candados) → **entra al entorno base** (corrección 20/12: el motor actual interpreta 1 como apagado);
  `NV_NATIVE_DRAW=0` no llega al mundo; `NV_DRAW_THREAD=1` lo rechaza la base nueva («not working
  yet: the first posted frame stops the run»); `NVSW_NUCLEOS=12` (principal solo en el núcleo 0)
  9,5; `NV_PAR_RENDER=1` con 2 ayudantes (sobre el 32) 9,4.
- **Candados** (`NV_LOCK_STATS`, 900 frames del mundo): el principal espera el candado del núcleo
  5,6 ms por frame de media, pero en **picos**: 112 de 900 frames, de hasta 0,56 s. Alguien lo
  tiene tomado mucho tiempo (sospecha: E/S de la SD bajo el candado, la lección de MKDD-NX). El
  registro de tirones nombra al dueño pero va a stderr → **35** agrega `NVSW_TIRONES=ruta`.
- **0.28** recompilada en CI (entrada `ref` del workflow; pkg.devkitpro.org da 403 a los runners,
  sólo sirve la caché de la imagen de esta rama): el juego se detiene al cargar la partida con los
  archivos de la SD de la 0.29. No se siguió.
- **34**: `--symbol-ordering-file` (rust-lld) con las 3.547 funciones calientes del perfil del 32
  (5,7 MB) al principio de `.text` (idea del `hot_order.ld` de MKDD-NX). `NVSW_SIN_ORDEN` al compilar
  lo apaga; la lista se regenera con `scripts/perf/orden_funciones.py`.
- **35**: lecturas y escrituras de la memoria del juego en [64 KiB, ventana baja) sin la tabla de
  páginas (el heap de Horizon siempre está respaldado; «unchecked memory access» de MKDD-NX;
  `NVSW_MEM_CHECADA=1` lo apaga) + filtro de 256 bits para los miembros pisados + `NVSW_TIRONES`.
- Perfil del 32 por módulo (tiempo propio del principal): `engine_typed::shader` 19 %, `engine::`
  9,6 %, `draw` 8,4 %, `render` 6,8 %, `culling` 6,1 %, `dispatch` 5,4 %. Ninguna función pasa
  1,5 %: ~48 µs por draw a 1020 MHz, perfil plano de código que espera memoria/instrucciones.
- **Hilo de dibujo en la base nueva** (`NV_NATIVE_DRAW=0 NV_DRAW_THREAD=1 NV_DRAW_THREAD_CHECK=1`, sobre
  el 33): llega al mundo sin caerse, pero **7,4 FPS** (sin el hilo, con `NV_NATIVE_DRAW=0`: 9,6). El mismo
  cuadro que en el bloque 12: el trabajo en el ayudante cuesta más y el principal lo espera enseguida.
- **Reparto de los hilos** (perfil del 32, mundo): el principal está ocupado ~94 % del tiempo; los
  demás casi nada (IA ~2,5 %, render ~4 %, sonido ~4 %). Los núcleos 1 y 2 están libres: lo único que
  multiplica los FPS es sacar trabajo del principal. Los ~5 % que el principal espera a la IA son los
  ayudantes corriendo en serie después de que el principal suelta el semáforo al final de su dibujo.
- **35** medido: 10,1 FPS (dos corridas; `NVSW_MEM_CHECADA=1` no llegó al mundo). El orden y la
  lectura sin tabla no ganan nada solos, y `.text` creció a 144 MB (la prueba en línea delante del
  camino de siempre). Con 35: `NV_PAR_RENDER=1` 1 ayudante/mín. 32 10,1; 2 ayudantes/mín. 64 9,9;
  `NV_PAR_BONES=on` 9,7 (el peor frame baja de ~310 a ~190–210 ms en los tres).
- **36** (en Horizon el camino con la tabla fuera de línea; `.text` 116 MB, NRO 142 MB): **10,9 FPS
  / 92 ms en dos corridas** (antes 10,1). Achicar el código sí gana → **37**: las unidades traducidas
  frías (`engine-fallout-*`, gamebryo, speedtree, jip, johnnyguitar, nvse) con `opt-level = "s"`.
- En Switch nadie crea el registro de tirones (`HitchLog::from_env` lo llama el bucle del binario de
  PC): `NVSW_TIRONES` del 35 no escribe nada.
- **37** (unidades frías con `opt-level = "s"`; `.text` 112 MB, NRO 140 MB): **10,9 FPS / 92 ms** en dos
  corridas, igual mediana que el 36 pero el peor frame baja de 249–268 a 203–212 ms y la ventana más
  lenta sube de 9,9–10,2 a 10,1–10,6. Se queda.
- **Fase 0 del plan del hilo principal** (`draw.txt` de la SD, corrida de 7,4 FPS sobre el 33): con
  `NV_DRAW_THREAD`, el trabajo del ayudante tarda **~68 ms por frame** (en el principal el mismo dibujo
  es ~40 ms) y el principal espera ~69 ms en `00b63a90` en los 1.200 frames: cero solapamiento.
- Upstream: `slaterain/nv-rs` main sigue en `f03e427e` (14/12). Las ramas `claude/draw-call-cost`
  (estados y constantes repetidos sin mandar: ya está en la base), `draw-late`, `draw-c4h`,
  `hand-back-off-main` y `contrib-chazm-perf` son de oct.–nov. y no entraron a main.
- **38** (el lado por dirección de `typed_call!` en un cierre frío): **no compila en CI**: `rustc` de
  `engine-typed` muere por memoria (SIGKILL, dos intentos) con miles de cierres nuevos. Revertido en
  el 39 (queda el arreglo del comentario de `Cargo.toml`).
- **39**: la ventana alta (0x7E000000.., donde están las pilas y la TLS de los ayudantes del hilo de
  dibujo y del culling en paralelo, `HELPER_AREA`) también sin la tabla de páginas, dentro del camino
  fuera de línea. El perfil con el hilo de dibujo mostró 4,4 % del ayudante en `load_checked`.
- **39** medido: normal **10,9 FPS** (igual que 36/37); con el hilo de dibujo 8,0 (antes 7,4–7,7): el
  trabajo del ayudante baja de ~68 a **~62 ms** por frame (`draw.txt`: 1.200 trabajos en 74,2 s) y el
  principal sigue esperando en `00b63a90` en todos; `NV_PAR_RENDER=1` con 2 ayudantes 10,7.
- **Repaso (15/12)**:
  - `LuMarans30/nv-rs` (port a Android, ARM64; clon en `~/fnv/repos/lumarans-nv-rs`): misma base que
    la nuestra (upstream hasta el #1527). No tiene cambios de rendimiento en el motor: lo suyo es
    lanzador, toque, AAudio y archivos por SAF. Tiene tres arreglos de cuelgue que se pueden traer si
    aparecen en Switch: `a5a24765` (forma de equipo nula en `Actor::PickAnimations`), `4f67b9e2`
    (HUD sin sus tiles al arrancar) y `9f6c8bd2` (FOV inválido desde scripts NVSE). La rama
    `feat/bc-texture-fallback` no hace falta: Maxwell tiene BC.
  - `fnvOunce` (Descargas/REPOS V2): el mismo `FalloutNV.exe` de PC recompilado estático a ARM64,
    para **Switch 2** (60 FPS en exteriores; sin medición en Switch 1). Las mismas ideas que nv-rs:
    culling nativo (`hook_cull.cpp`, `NiAVObject::Cull` + `BSCullingProcess::Process`), orden alfa
    nativo, grupo de etapas de textura, matemática Ni a mano, un sistema de trabajos (cola Vyukov,
    3 obreros). Dos datos: su recorrido de culling en paralelo y el orden alfa nativo **vienen
    apagados por defecto** (cuelgues en sesiones largas), y su escritura con orden x86 (stores
    release salvo en la pila) arregló corrupción entre hilos que se veía a los ~8 min. No aporta
    nada medido para Switch 1.
  - `horizon-nx-switch` es Minecraft en Rust (no aplica). NoXblivion, F3NX y FNV-NX son
    recompilaciones de 360 (otra base). Ya vistos: MultithreadedPhysicsNV (no aplica).
- **40** (`NV_STAGE_TIME=1` → `etapas.txt` cada 30 s): sin la variable, **10,9 FPS** (igual que el 39).
  **Con `NV_STAGE_TIME=1` la carga de la partida se traba (2 de 2, con y sin hilo de dibujo)**: el
  principal espera la sección crítica `011d5a9c` (dueño hilo 13), el 13 el spinlock `20788460`
  (dueño 14) y el 14 la sección `011c5cf0` (dueño el principal). El aid sólo lee el reloj: destapa
  una carrera latente de la carga. Los tiempos por paso se sacan con el perfilador.
- INI liviano sobre el 40 (`bUseRefractionShader=0`, `bDoCanopyShadowPass=0`, `bDoActorShadows=0`,
  sombras de actores 0): **10,9 / 10,9**, los mismos 940 draws. En la escena fija esas pasadas no
  cuestan nada (no hay agua ni sombras). Ya estaban apagados pasto, sombras y reflejos; los
  multiplicadores de LOD ya son bajos. Por el INI no queda CPU que ganar en esta escena.
- **41** (fase E0): `RemoveAllParts` nativo (`engine-typed/src/cell_refs/reference_queries.rs`) con el
  orden partes → cola del cargador, como el bloque 131 en la unidad traducida. La copia nativa (la que
  corre con la familia en directo desde el 32) seguía con el orden del exe y cerraba el círculo
  partes → FaceGen (`011d5a9c`) → cola (spinlock del cargador) → partes. **3 de 3 cargas con
  `NV_STAGE_TIME=1` sin trabarse** (antes 2 de 2 trabadas), 10,9 FPS en las tres.
  `NV_ORDEN_BIPED=exe` vuelve al orden del exe (una carga así pasó por suerte: es una carrera).
- Tiempos por paso del principal (`etapas.txt`, 41, ms por frame): pase del mundo 25,5 (primera mitad
  16,7, segunda 3,1), antes del corte 8,4, interfaz 1,0, cierre 0,04; `st_u` 10,8, `st_p1` 17,9,
  `st_p2` 7,8.
- **42** (prototipo de la fase B: `NVSW_COLA_AYUDANTE=1` lleva todo lo que `world_frame` corre después
  del pase del mundo al trabajo del ayudante; `NVSW_UNION_TARDIA=1` saca la unión de `OnIdle`).
  Apagado: **10,8 FPS** (igual). Hilo de dibujo sin la cola: 8,0. **Con la cola: la carga se traba
  2 de 2**: el principal espera la sección `20ef7340`, dueño el ayudante (`65792`). Obstáculo para la
  unión tardía: `00876850` (cierre del frame) vacía los acumuladores del mundo y es punto de unión.
- **43**: diagnóstico `NVSW_SECCIONES_AYUDANTE=1` (las secciones que toma el ayudante, con su pila,
  a `secciones.txt`) y `NVSW_COLA_AYUDANTE=3d` (al ayudante sólo la parte 3D: refracción, primera
  persona, `00875110`, agua; interfaz, márgenes y cierre en el principal).
- **43** medido. Cola entera + diagnóstico: se traba igual (el diagnóstico se llenó con la sección
  `20ef7440` de `00b66520`, la preparación del modo de render, tomada y soltada cada frame).
  **Cola sólo 3D: lee la dirección 0 en el primer frame**, y no en la cola sino en la **primera mitad
  del mundo** en el ayudante: `world_draw_first` → `hand_camera` → `set_camera_data`, `vcall` 0x4c
  sobre la palabra `+0x8b8` del renderer (el objeto de estado de render), que el paquete no copia.
  Con la cola en el ayudante el principal ya no espera en `00b63a90` y corre la interfaz mientras el
  ayudante dibuja el mundo: la interfaz cambia esa palabra. Traza con `NVSW_FAULT_LOG` + addr2line.
  **Conclusión para la fase B**: el paquete sólo cubre lo que cambia el principal entre el corte y
  `00b63a90` (casi nada). Para solapar, el paquete tiene que cubrir también el renderer (cámara,
  estado de render, destinos) y todo lo que cambian la interfaz y la lógica del frame siguiente. Hace
  falta una herramienta que anote las lecturas del ayudante fuera de las copias.
- **44**: herramienta de cobertura de la fase B, `NVSW_CONFLICTOS=1` con `NVSW_MEM_CHECADA=1`
  (`engine-core/src/conflictos.rs`). Mientras hay un trabajo del ayudante en curso, anota en dos
  tablas de bits (líneas de 32 bytes, 8 MB cada una) lo que lee el ayudante y lo que escriben los
  otros hilos. Cada línea leída y escrita en el mismo trabajo va a `conflictos.txt` con la pila
  nativa (`addr2line` contra el ELF, como `NVSW_FAULT_LOG`). Ganchos sólo en el camino con tabla,
  así que el juego normal no paga nada. Además, `secciones.txt` anota sólo combinaciones nuevas.
- **44** medido. Variante 3D con `NVSW_CONFLICTOS`: **214 conflictos en el primer trabajo**
  (herramienta: `~/fnv/medidas/herramientas/conflictos.py ELF conflictos.txt`). Casi todos vienen
  de que el principal **dibuja la interfaz con el mismo renderizador global**: cámara `011f474c`,
  modo de shader `011f91b8`, acumulador `011f95f0`, pase `011ad8ec`, etapas `0126f680`, texturas
  prestadas, nodos de las listas de dibujo y estado del renderizador `20ef7xxx`. Unos pocos son
  lógica (agua `006317f0`, iluminación de objetos, cámara del jugador). **Conclusión**: el
  ayudante tiene que dibujar todo el frame (mundo, interfaz, espacio de imagen) y el principal
  quedarse sólo con la lógica.
  Cola entera con `NVSW_SECCIONES_AYUDANTE`: la sección de la traba, `20ef7340`, es el candado de
  texturas del renderizador (`[011f4748]+0x180`). El ayudante lo toma en `00b6b2a0`
  (BSRenderedTexture) y `00e74120`, desde el espacio de imagen `00c03d80`.
- **45**: el volcado del bloque 127 incluye al ayudante (ids desde `0x10000` en la última casilla)
  y el estado "espera la sección crítica X", para ver qué espera el ayudante mientras retiene el
  candado.
- **45** medido (cola entera): el principal espera `20ef7340` **dentro de `OnIdle`** (`0086e650` →
  `0086a850`), es decir, ya pasó la unión. El ayudante no aparece en el volcado: no espera nada y
  sigue siendo el dueño del candado con su trabajo ya terminado. Hipótesis: en la cola el ayudante
  entra al candado más veces de las que sale, y el par se cierra en otra parte del frame.
- **46**: `NVSW_SECCIONES_AYUDANTE=todas` anota cada entrada y salida del ayudante, y cada salida
  de otro hilo de una sección cuyo dueño es el ayudante, en orden, con la cuenta, el dueño y la
  pila (las primeras 3000).
- **46** medido: el registro se llenó con la sección del modo de render (`20ef7440`), 1500
  entradas y 1500 salidas equilibradas desde `00b66570`, antes de llegar a `20ef7340`.
- **47**: `NVSW_SECCIONES_AYUDANTE=<dirección hex>` anota sólo esa sección.
- **47** medido: **causa de la traba de la cola entera**. El ayudante entra a `20ef7340` en
  `00b6b2a0` (BeginUsingRenderTargetGroup) desde el espacio de imagen (`00c03d80`). Con
  `00b6b8d0` (modo 2, texturas de render) la salida está en `00b6b790` y queda equilibrada. Con
  `00b6b890` (renderizador en modo 0 → **modo 1, el frame del renderizador**) el candado queda
  tomado hasta el cierre del frame `00b6b730`, que corre en el principal al final de `0086ff70`. El
  principal ya lo había corrido antes de que el ayudante abriera el frame, así que el frame queda
  abierto con el ayudante como dueño, y el principal se traba en el frame siguiente en
  `004a0370` (calcomanías, **lo primero de `0086ff70`**), que toma el mismo candado.
  `0086ff70`: `004a0370` (candado) → lógica → `008706b0` (render) → presentación `00c458f0`
  → cierre `00b6b730`. **Para la fase B**: el cierre del frame (y lo que dibuja después de
  `008706b0`) tiene que ir al ayudante, y el principal se tiene que unir antes del próximo uso del
  candado del renderizador. El ayudante tiene el candado todo el frame, así que cualquier creación
  de recursos de la lógica (calcomanías, carga de texturas) espera al ayudante.
- **48**: unión `finish_at(0x00c4_58f0)` antes de la presentación y del cierre del frame del
  renderizador, al final de `0086ff70`. Sin trabajo en curso no hace nada. Con la cola en el
  ayudante debería sacar la traba; el solapamiento queda en lo que el principal corre entre el
  render (`008706b0`) y la presentación.
- **48** medido: la traba se invirtió. Ahora **el ayudante espera `20ef7340` y el dueño es el
  principal**, que abrió el frame del renderizador antes del dibujo del mundo y lo tiene tomado
  mientras espera al ayudante en la unión. En el original todo el render corre en el mismo hilo y
  el candado admite reentradas.
- **49**: con la cola en el trabajo, el candado del renderizador (`[011f4748]+0x180`) **pasa al
  ayudante al mandar el trabajo**, con la cuenta tal cual, si el dueño es el principal, **y vuelve
  al principal en la unión** si el ayudante todavía lo tiene
  (`real_threads::hand_section_to_draw_helper` / `take_section_back_from_draw_helper`).
- **49** medido: sigue trabado y el dueño sigue siendo el principal. Cuando el principal manda el
  trabajo todavía no tiene el candado (no hubo pase); lo toma después, entre el render del mundo y
  la unión antes de la presentación.
- **50**: el registro `NVSW_SECCIONES_AYUDANTE=<dir>` anota también las entradas de otros hilos con
  un trabajo en curso (`entra-otro`). Además, `NVSW_UNION_CANDADO=1`: con una cola en curso
  (`tail_in_flight`), la entrada del principal al candado del renderizador es un punto de unión
  (`draw_thread::join_at_renderer_lock`).
- **50** medido (diagnóstico): sólo dos eventos. Primero el ayudante **sale** de `20ef7340` con
  dueño el principal y cuenta 2: `00b6b790`, llamado directo desde `first_person_node` en la cola,
  cierra el modo 2 que el principal abrió antes del trabajo. Después entra y se traba. El
  principal no entra durante el trabajo. Entonces el trabajo llevaba la cola y el principal tenía
  el candado (cuenta 2), pero el pase del bloque 49 no ocurrió.
- **51**: `pases.txt` anota cada intento de pase (renderizador, dirección, hilo, dueño antes,
  cuenta y resultado) y si cada trabajo lleva la cola (los primeros 40).
- **51** medido: el pase buscaba en el lugar equivocado. El renderizador está en `20ef72c0`, así
  que el candado de la traba (`20ef7340`) está en **`+0x80`**; `+0x180` es `20ef7440`, el del modo
  de render. El trabajo llevaba la cola (un solo trabajo antes de la traba).
- **52**: el pase y la unión usan `RENDERER_LOCK = 0x80`.
- **52** medido: **el pase del candado funciona** (`dueño antes 1, cuenta 2, hecho true`).
  Corrieron tres trabajos con la cola y **no hay traba**. Después el principal cayó leyendo
  `0x34`: estaba dibujando **los menús** (`007028b0` → `00713fb0` → `scene_draw_now` →
  acumulador → `is_skinned`) al mismo tiempo que el ayudante dibujaba la cola. Es el conflicto
  del bloque 44. Después de `008706b0`, `0086ff70` corre `005d4a40` (scripts), `00b55a10`,
  `00709b40` (interfaz) y `007028b0` (menús).
- **53**: unión `finish_at(0x0070_28b0)` antes del dibujo de los menús. El solapamiento queda en
  casi nada, pero sirve para verificar que el ayudante dibuja bien la cola entera.
- **53** medido: **estable** (11 tramos, sin trabas ni caídas, 940 draws). **7,8 FPS**: la unión
  antes de los menús espera en cada frame (1200/1200, el trabajo ~65 ms). **Pero el 3D sale negro**
  (el HUD y el sonido andan; lo vio el usuario y se confirmó en `quieto-0061.jpg`). Sin la cola (b42)
  el 3D se ve bien. Hipótesis: después de mandar el trabajo, el principal sigue en `world_pass` con
  `scope_restore` y los dos `extra_pass`. Esos dibujos se graban detrás de todo el ayudante, incluida
  la copia final del espacio de imagen, al revés del orden original, y la tapan.
  **Desde ahora, cada medición se revisa con capturas.**
- **54**: diagnóstico `NVSW_SIN_PASES_EXTRA=1`: con la cola en curso, saltea los dos `extra_pass`
  (`draw_thread::tail_in_flight`).
- **54** medido (`NVSW_SIN_PASES_EXTRA=1`): **sigue negro** (estable, 7,9 FPS). Los pases extra
  no eran la causa.
- **55**: bisección de la cola. `NVSW_COLA_HASTA=K` (0..=5): el ayudante corre los pasos de la parte
  3D anteriores a K (0 aviso del mundo y dueño, 1 agua con primera persona, 2 refracción,
  3 primera persona y `00875110`, 4 agua) y el principal, después de la unión en `0087_5fd0`, los
  demás más el resto (marcador, interfaz, márgenes, cierre). `=5` es la parte 3D entera en el
  ayudante. El modo `3d` ahora también se une antes del resto.
- **Repaso del código 42–55**: **error de diseño en el 42**. La cola corría en el ayudante **con
  el paquete de valores todavía adoptado**: leía los valores del corte por los accesores y la
  memoria del juego sin el estado propio de las mitades, que volvía recién en `capture::end`, en la
  unión del principal. Además, sus escrituras directas a bytes del estado propio contaban como del
  principal en la regla de la unión. Orden original: mitades → cierre → cola. Candidato fuerte para
  el 3D negro.
- **56**: con la cola, el ayudante cierra el paquete él mismo (`hand_back` + `join` en el ayudante)
  antes de correrla. El principal recibe `None` y su unión no cierra nada.
- **56** medido: **el 3D se ve bien** con la cola entera en el ayudante (capturas `quieto-0062` y
  `quieto-0187`: escena, actor, arma y HUD correctos). El 3D negro de 53–54 era el orden del
  paquete. Estable (11 tramos), 940 draws, **7,8 FPS**: la unión antes de los menús (`007028b0`)
  espera el trabajo entero en cada frame (1200/1200, ~65 ms). Sin solapamiento todavía; cola en el
  ayudante = correcta.
- **LTO/PGO** (pregunta): no. LTO thin ya se midió en el 20 (sin ganancia, y el enlazado roza los
  7 GB: el runner se queda sin memoria). PGO está en la lista de lo que no se repite.
- **57**: `NVSW_FIN_AYUDANTE=1` (con la cola). El final de `0086ff70` después del render (scripts,
  HUD, menús, espera de hilos, controles, cierre y presentación, cámara, desbloqueo) se suma al
  trabajo en curso con `append_to_job` + `seal_job`. El ayudante lo corre después de la cola
  (`run_extras`, fuera del código del juego mientras espera, 3 s de tope con aviso) y el principal
  vuelve enseguida. La unión sella el trabajo. `NVSW_CANDADO_COMPARTIDO=1`: el principal entra como
  reentrada al candado del frame del renderizador (+0x80) pasado al ayudante. La cuenta del candado
  pasa a ser atómica. Junto con `NVSW_UNION_TARDIA=1`, la lógica del frame siguiente corre mientras
  el ayudante termina el frame.
- Corrida del usuario (b56, entorno normal, `~/fnv/medidas/run-usuario-2227`): sin errores. Juego
  10–14 FPS a 1020 MHz. El tramo final de 18–19,5 FPS fue **overclock de CPU puesto a mano para
  probar** (fuera del log): unas 1,45 veces más FPS. Confirma el límite de CPU del hilo principal. El
  objetivo sigue siendo 30 FPS **sin overclock**.
- **57** medido: las dos variantes abortan al arrancar el juego con `a Present from the drawing
  side` (`d3d9-stream/src/runner.rs:706`): el slot del ayudante no presenta.
- **58**: en el ayudante, `present` (d3d9device) calcula la respuesta y deja la presentación real
  para la unión (`draw_thread::defer_to_join`). El principal la hace después de `device_finish`, o
  sea después de los comandos del ayudante. Los rectángulos van nulos.
- **58** medido, capturas OK en las dos variantes:
  - `b58-fin`: **8,9 FPS**, estable, 13 tramos. Unión en OnIdle (`0086e650`), unos 50 ms de espera
    por frame. Trabajo del ayudante: unos 75 ms.
  - `b58-solape` (`NVSW_UNION_TARDIA=1 NVSW_CANDADO_COMPARTIDO=1`): **9,8 FPS** durante 3 tramos y
    después una falla en `nv-draw`, lectura de 0x10. Al liberar un árbol de NiNode (`scene/node.rs`)
    se borra una restricción de Havok (`bhk_constraint` → `havok/deletion`) mientras el principal
    corre la lógica y la física.
  - Techo: con el trabajo del ayudante en ~75 ms, el solapamiento perfecto da ~13 FPS. Hay que
    bajar el costo del ayudante, que es más lento que en serie.
- **59**: el recorte de la lista global (`00c458f0`, suelta referencias: borra nodos y Havok) no
  corre en el ayudante. Queda para la unión, en el principal (`defer_to_join`).
- **Repaso (16/12) de upstream, la versión de 360 y fnv_decomp**:
  - `slaterain/nv-rs` main sigue en `f03e427e` (nuestra base). Ramas sin integrar que tocan el
    dibujo:
    - `claude/draw-late` (70 commits, 23/11): unión tardía del hilo de dibujo hecha de raíz.
      `NV_DRAW_THREAD_LATE` pasa seis uniones; los arreglos de cursores del acumulador, las cadenas
      de repuesto de las listas y las cuentas de los contenedores pasan a ser estado propio del
      dibujo. Es lo mismo que intentamos en 57–59 desde el otro lado.
    - `claude/draw-b1` (29 commits): `NV_D3D9_ONE_PASS` y `NV_DRAW_WRITER` ya están en la base.
      Falta `NV_DRAW_KEEP`: registros de dibujo guardados y repetidos entre frames, con las partes
      que siguen a la cámara o al tiempo vueltas a llamar. Ataca el costo del armado del dibujo.
    - `hand-back-off-main`: liberaciones de memoria del principal en un hilo aparte.
  - FNV-NX (recompilación estática de la 360, ReXGlue + deko3d): **~16 FPS** en la primera
    habitación en la Switch (1/12), así que tampoco llega a 30. Usa **cuatro núcleos** con un
    NPDM del forwarder (`four_core_mode`, CPU 0–3 por el reemplazo de ExeFS de Atmosphere) y pone
    audio y trabajo de fondo en el núcleo 3. Nosotros tenemos la máscara 0x7: tres núcleos.
  - fnv_decomp: `bUseThreadedAI` (`011dfb68`, AITaskManager::UpdateTasks en 3 hilos de IA) ya se
    midió (11,0, sin ganancia). `bUseThreadedMorpher`, `bUseThreadedParticleSystem` y
    `bUseThreadedTempEffects` (`011ded20`, `011deaec`, `011decbc`) no tienen lectores en el
    decomp: en PC no hacen nada.
- **59** medido (`b59-solape`, `NVSW_UNION_TARDIA=1 NVSW_CANDADO_COMPARTIDO=1`): imagen bien (`quieto-0155`),
  12 tramos, **9,8 FPS** (rango 7,5–18,3), por debajo de la base sin hilo de dibujo (10,9). Unión en
  `00b5fd60`, unos 50 ms por frame; trabajo del ayudante unos 81 ms. Al final, una lectura de 0 en el
  principal (`culling/scene_graph.rs` desde OnIdle, `main/unit.rs:1418`) y `exit(3)`: la carrera entre la
  lógica y el ayudante no está cerrada del todo. La fase B no le gana a la base mientras el ayudante tarde
  el doble que el dibujo en serie.
- **60 — rebase sobre phaseone main (16/12)**: rama `switch-rebase` (worktree `~/fnv/repos/nvrs-switch-rebase`).
  Arranca como phaseone main `6f23f73a2`, que contiene slaterain main `f03e427e4`, más 6 injertos (target y CI,
  backend, plataforma, motor, hilo de dibujo apagado, `switch/`), todos aplicados limpios. Prueba de cierre:
  los archivos que difieren de phaseone son exactamente los injertos. `d3d9-deko3d` queda atrás (rama
  `archivo/d3d9-deko3d`). Guía nueva: `switch/reglas.md`, `switch/inventario.md`, `switch/upstream-sync.md`.
  Medición: ABBA contra la build 59 sin hilo de dibujo.
- **60** no compiló: el runner mató el rustc de `engine-typed` a los 4,4 min por falta de memoria. phaseone
  trae 1,47 M líneas en ese crate (antes 1,25 M); en el 59 compilaba en ~7 min.
- **61**: `engine-typed` en `codegen-units = 64` en release (antes 16) y swap del runner de 4 a 6 GB. `-j 3` sin
  cambios. El ABBA mide el rebase junto con este cambio.
- **62** (rama `switch-b62`, paso 2 del plan): tres commits de CPU de `phaseone/perf/full-pipeline-opt`.
  - `774bb4e46` (Havok, barridos 3-ejes con memoria del host): entró limpio.
  - `e4d43f9b2` (`point3_dot` rápido, matemática NiTransform, culling paralelo, empaquetado de quads): en
    `compose`, `multiply` y `update_world_transform` queda nuestra versión en registros (bloques 21–23).
    En `culling/par.rs` va la de phaseone.
  - `5a2d4ed30` (bucle `update_low`, distancia de fundido sin pila, orden por profundidad con búfer del
    host): `render/passes.rs` de phaseone con el `typed_call!` de `005bf7b0` de upstream (946a2549b) repuesto.
  - Los commits del renderizador nativo (`NV_NATIVE_RENDERER`) quedan afuera: son otro backend (fase 6).
- **ABBA 59 contra 61** (sin hilo de dibujo, escena fija, 940 draws): 59 **10,9**, 61 **10,9**, 61 **10,9**
  (repetida: la primera quedó en el «Continue?» del menú por un toque perdido), 59 **10,9**. Capturas bien.
  El rebase sobre phaseone main y las 64 unidades de compilación no cambian nada: **paso 1 cerrado**.
- `NV_DRAW_KEEP` (slaterain `claude/draw-b1`) no se injerta: es la línea vieja de `NV_DRAW_ITEMS`, que ya
  está en la base con los arreglos de upstream (#1237). Se vuelve a medir `NV_DRAW_ITEMS=1` (bloque 11: peor).
- `NV_DRAW_ITEMS=1` sobre el 61 (entorno base, `NV_NATIVE_DRAW=1`): **10,9 / 11,0**, imagen igual. Cuentas:
  85 % de los dibujos repetidos (48 µs contra 72 µs del camino común), armar 595 µs, 11 % en descanso. El
  backend no recibe ningún item: con dibujo nativo el mundo va en secciones nativas y `d3d9items` no retiene
  (`d3d9items.rs:100`). Lo que se ahorra en el armado se lo comen los armados y los descansos.
- **62 medido**: **10,9 / 10,9**, imagen bien. Neutro en la escena fija; se queda (no cuesta y viene de phaseone).
- `NV_DRAW_ITEMS=1` con `NV_NATIVE_DRAW=0` (62): los items sí llegan al backend (232.543 dibujados, 8.709
  registros), pero **10,4 FPS** contra **10,7** sin items (repetir 59 µs, común 94 µs). **Descartado.**
  Dato: `NV_NATIVE_DRAW=0` en la base nueva da 10,7 (antes 9,6); el nativo sigue un poco arriba (10,9).
- **Perfil del 62** (`~/fnv/medidas/perfil62b`, 90 s en el mundo, 10,9 FPS): el primer intento salió en la carga
  con `main … Stopped` y `exit(3)` (sin pánico ni `falla.txt`; el motivo va a stderr, que no llega). La
  repetición entró bien: intermitente, para vigilar.
  - Tiempo propio del principal: nativo 58,6 %, maquinaria 15,9 % (`with_stack` 5,6 % repartido en ≤0,3 % por
    llamador), traducido 1,3 %. **Ninguna función pasa el 1,2 %.** El paso 3 (regla del 10 %) no tiene blanco.
  - El 8,3 % «sin símbolo» son los stubs `svc*` de libnx (sin tamaño en `nm`): `svcWaitProcessWideKeyAtomic`
    4,6 %, `svcArbitrateLock` 2,8 %. Pilas: lo mayor es `present` esperando al hilo de render
    (`Threaded::submit`) desde el cierre del frame `00b6b730`; después el candado del núcleo desde el audio
    (`set_volume`, `update_position`) y el fin de frame del principal. `perfil_funciones.py` ahora debería
    resolver esos stubs (pendiente).
- **63** (rama `switch-b63`): fusión de `slaterain/claude/draw-late` (70 commits, 23/11): `NV_DRAW_THREAD_LATE=1`.
  El principal pasa sin unirse por la cuenta del acumulador (`00b63a90`), la consulta del sol y el resto de
  los dibujos del frame (`LATE_POINTS`); el trabajo sigue en el ayudante hasta el próximo punto que une (agua,
  refracción, reinicio de listas, OnIdle). Los cursores del acumulador, las cadenas de repuesto y las cuentas
  de los contenedores pasan a ser estado propio del dibujo. Conflictos: `finish_posted` (nuestra sección del
  bloque 49 + su salto tardío) y dos constantes de `shader/batch.rs`; `docs/PLAYTESTING.md` borrado en la base.
  Apagado por defecto. Se mide con `NV_NATIVE_DRAW=0 NV_DRAW_THREAD=1 NV_DRAW_THREAD_CHECK=1 NV_DRAW_THREAD_LATE=1`.
- **63 medido** (`late63-1/2`, `hilo63`, `base63`):
  - base (dibujo nativo, sin hilo): **10,9**. Hilo de dibujo sin unión tardía: **8,0** (igual que en 33–39).
  - `NV_DRAW_THREAD_LATE=1`: **7,9** durante 3 tramos y después **pánico en las dos corridas**: el ayudante
    (`nv-draw`) lee la dirección 0 en `world_draw_first` → `hand_camera` → `set_camera_data` (`camera.rs:336`,
    `vcall` sobre el objeto de estado de render del renderizador). Es la falla del bloque 43: el paquete no copia
    el estado del renderizador y el principal, que ya no se une, lo cambia.
  - **Descartado.** Aun antes de caerse no gana: el ayudante sigue costando ~2× el dibujo en serie y el techo del
    solapamiento queda debajo de la base. La palanca no es dónde se une sino **por qué el ayudante tarda el doble**.
- **Por qué el ayudante tarda el doble** (63, perfil de todos los hilos: `~/fnv/medidas/perfil63hilo` con hilo
  de dibujo, 7,8 FPS, contra `perfil63serie`, `NV_NATIVE_DRAW=0` en serie, 10,3 FPS; scripts `hilos.py` y
  `comparar.py` en el scratchpad):
  - Con el hilo de dibujo, el principal está ocupado el 41 % (~52 ms) y el ayudante el 51 % (~66 ms): **se turnan**,
    la suma da el frame (128 ms).
  - Lo que el ayudante paga y el principal en serie no (ms por frame): `OwnView::read_into` 2,4 (lecturas por
    el paquete), `load_checked`/`store_checked` 2,2 (memoria con tabla), `Slot::submit` 0,9, `malloc`/`free` 0,6,
    `on_draw_helper` 0,3, `anotar_paso_de_seccion` 0,2 (el diagnóstico del 46: se llama en cada sección aunque
    esté apagado), candados ~0,5. Unos **7–8 ms**.
  - El resto: las mismas funciones de estado y armado, cada una ~20–40 % más lenta en el ayudante (caché fría:
    lee lo que el principal acaba de escribir en otro núcleo). Unos 10 ms.
  - Aun bajando todo eso, el ayudante quedaría en ~50 ms y **sin solapamiento no gana**: la unión tardía (63)
    se cae por el estado del renderizador que el paquete no copia.
- `NV_RENDER_THREAD_FRAMES=2` sobre el 62: **10,9 / 10,9** (igual). La espera de `present` no se mueve con eso.
- **Camino 1 (decidido el 16/12): el ayudante dibuja todo el frame y el principal queda con la lógica.**
  - Punto de partida en el 63 (entorno del 59: `NVSW_COLA_AYUDANTE=1 NVSW_FIN_AYUDANTE=1 NVSW_UNION_TARDIA=1
    NVSW_CANDADO_COMPARTIDO=1` con `NV_NATIVE_DRAW=0 NV_DRAW_THREAD=1 NV_DRAW_THREAD_CHECK=1`): **9,9 FPS**,
    estable, capturas bien. Trabajo del ayudante ~80 ms; el principal lo espera ~49 ms en `00b5fd60`.
  - Perfil (`perfil63solape`): principal ocupado ~48 ms, ayudante ~77 ms. **El ayudante es el cuello.** Inclusivo:
    primera mitad ~27 %, segunda ~32 %; los scripts del fin de frame no pesan.
  - Pilas de espera del ayudante (`perfil63pilas`, `NVSW_PERFIL_HILO=37`): 1.862 muestras en el candado de
    `malloc` de newlib (`rmutexLock`), **1.633 desde `capture::image`** (un `vec!` por llamada, desde
    `setup_geometry_constants` y `geometry_pass`). ~4 ms de espera + `calloc`/`free`.
- **64**: `capture::image` copia en un búfer de la pila del host hasta 512 bytes (sin `malloc`), y los
  diagnósticos de secciones (43–47) detrás de una lectura en línea.
- **64** no compiló: el runner perdió la conexión (memoria). **65** = 64 + `NVSW_NUCLEO_DIBUJO=n` (el ayudante fijo en el núcleo n, solo).
- **65 medido** (primeras dos): solapamiento **10,2 FPS** (63: 9,9), trabajo del ayudante ~75 ms (antes ~80): sacar
  `malloc` de `capture::image` sirve. Con `NVSW_NUCLEO_DIBUJO=1 NVSW_NUCLEOS=2` (ayudante solo en el 1, el resto en
  el 2): **7,2**, mucho peor: los demás hilos amontonados en un núcleo. Descartado ese reparto.
  La corrida de 10,2 terminó con la falla del 59: el principal en OnIdle (`0086e650` → `set_camera_fov` →
  `extents`, `scene_graph.rs:239`) lee el destino actual del renderizador mientras el ayudante lo cambia.
- **66**: en `extents`, con un trabajo de dibujo en curso y desde el principal, el destino se toma como el de la
  pantalla (lo que ve el orden original en OnIdle: el frame ya terminó).
- **66 medido**: solapamiento 10,4 FPS sin falla. El usuario ve parpadeo de la luz (grabado: saltos de brillo de
  ~25 % durante ~1 frame, cada pocos segundos). Causa (decomp `Main::OnIdle_UpdateImageSpace` 0086fd90): el
  principal reinicia los parámetros del espacio de imagen a la base (`00b8b500`/`00b8b9a0`) y los rearma con el
  clima mientras el ayudante corre la cola (HDR/espacio de imagen) del frame anterior.
- **67**: con un trabajo en curso, `update_image_space` se guarda y corre después de la unión de `008706b0`
  (`NVSW_ISM_DIFERIDO=0` lo apaga).
- **Medición con recorrido (16/12)**: el usuario mostró que la escena fija tiene viento/partículas que pesan de más
  (perfil 63 serie: `draw_alpha_group` ~23 % del principal). `RECORRIDO=1 ./medir.sh`: ida y vuelta 3 s + giro de
  cámara. Ruido grande entre corridas (draws 300–430 según hacia dónde mira). Resultados (dos corridas c/u):
  base 66 15,9/16,9; ini A (`uGridsToLoad=3`, búfer 16) 15,6/18,3; `NV_WAIT_SPIN_US=50` 13,6/17,4 (descartado);
  solapamiento 67 15,3/17,1. Nada se separa del ruido. Referencia nueva en movimiento: ~16–17 FPS.
- phaseone/main (6f23f73a2, 15/12) ya está entero en nuestra rama; ellos convierten a nativo (74 %, engine-bs 23 %),
  sin trabajo de deko3d.
- **67 con ráfaga (16/12, `~/fnv/medidas/parpadeo67`)**: el parpadeo sigue con el solapamiento: con la cámara quieta
  la misma imagen alterna de brillo (26,8 → 31,0 → 26,8; 24,9 → 28,5 → 25,1 → 28,6). El diferido del espacio de
  imagen no alcanza; hay otra carrera principal/ayudante. **El usuario lo deja para después**: los hilos los van a
  resolver las próximas actualizaciones de nv-rs. El foco pasa al hilo principal sin consola.
- **Dónde se va el principal** (perfil63serie + cuentas del 61): ~940 dibujos por frame en la escena fija a ~72 µs
  cada uno (camino común) ≈ 68 ms de ~90. Las esperas son ~3 % (2,5 % `present` esperando al hilo de render; el
  candado del audio 0,3 %): el principal calcula el 96 % del tiempo. La lectura/escritura de memoria ya es una
  rama y una carga (36/39). `with_stack` (5 %) es la suma de los cierres inlineados de cada llamador.
- **68**: SipHash fuera de tres mapas calientes (`hash_one` ~0,8 % propio del principal; llamadores sacados del
  desensamblado del 63): `ExtendState::slots` (`TypeId`, cada `ext::<T>()`), `ExtendState::active` (cada
  `call_next`) y `Mem::asked` (cada `malloc`/`free` del juego) pasan a `AddrMap` (`AddrHasher`). Queda SipHash en
  mapas de jip/nvse/johnnyguitar (~0,3 %). `NV_SETUP_TIME` escribe a stderr, que ahora sí llega (`stderr.txt`):
  usarlo en la próxima corrida para repartir los 72 µs por fase.
- **Registros (`NV_DRAW_ITEMS`) en régimen** (`items61-2/items.txt`, ventana 240k→280k dibujos): 25.423 repetidos
  a 48,4 µs, 177 armados a 595 µs, 14.005 en descanso a 37,8 µs ≈ **47 µs de media contra 72 del camino común
  (−34 %)**, y sin embargo 10,9 FPS como sin registros. Falta saber dónde se va lo ahorrado: el informe no tenía
  tiempo real. Con la lógica sola a ~11,4 FPS (backend nulo, bloque 2) el freno es el principal, así que la
  ganancia debería verse.
- **69**: instrumentos para resolverlo en la próxima corrida. `NV_DRAW_ITEMS` + `NVSW_ITEMS_LOG`: cada línea
  suma la ventana en segundos, los dibujos por segundo y los ms por segundo dentro de los dibujos guardados.
  `NV_SETUP_TIME=1` + `NVSW_SETUP_LOG=<archivo>`: las líneas por fase también a archivo (stderr deja de llegar
  a la SD a los pocos segundos). Corrida propuesta: base con `NV_SETUP_TIME` contra `NV_DRAW_ITEMS=1`, las dos
  con recorrido, y comparar los ms por segundo del armado con los FPS.
- **Ajuste lineal de `perf.txt` (16/12, sin consola)**: ms por frame contra dibujos por frame, ventanas del mundo con
  peor <400 ms. Base 61 (`abba61-2/3/3b`, 22 ventanas): **62,6 µs por dibujo + 33,0 ms fijos**. Con
  `NV_DRAW_ITEMS=1` (`items61-1/2`, 22): **52,4 µs + 43,4 ms**. El 59 (`abba61-1/4`, 23): 57,9 + 37,3. O sea:
  los registros abaratan cada dibujo ~10 µs pero suman ~10 ms por frame fuera de los dibujos; en 940 dibujos se
  anulan. Lo único que el modo cambia fuera de `keep.rs` es `native_draw` y sólo con `check`. Falta un perfil del
  host con `NV_DRAW_ITEMS=1` para ubicar esos ~10 ms (primera corrida cuando vuelva la consola).
- Docs actualizados (16/12): `PLAN-HILO-PRINCIPAL.md` (estado al 16/12, meta 30 FPS sin OC con ~20 como hito, recorrido, camino 1
  en pausa), `PLAN-CPU.md` (68–69), `PLAN-DEKO3D.md` (en espera), `UPSTREAM.txt`, `upstream-sync.md`, `README.md`.
- **Plan 6b arrancado (16/12, sin consola; `PLAN-DEKO3D.md` reescrito)**: la semántica D3D9 de `d3d9-wgpu` se
  queda; salen las capas entre ella y la GPU, siguiendo a renut/banjo-nx.
  - **70 (E1)**: `switch/deko3d/uam-renut` = el uam de renut-nx (frontend residente + pases de banjo-nx) con
    `dkp_uam.cpp` (API C de wgpu-dk). El CI lo compila (`switch/scripts/build_uam_renut.sh`, caché por hash) y
    reemplaza el `libuam.a` del release; entrada `uam: stock` para volver. `NVSW_UAM_FLAGS` (0 por omisión)
    elige pases y entra en la clave de la caché DKSH (los archivos llevan `-f<flags>`). Ojo: con otro
    `libuam.a` la caché de la SD se rehace entera la primera vez (clave por hash de la lib).
  - **71 (E2a)**: caché previa a naga (archivos `pre-…` en `shader_cache_b`): una etapa con acierto no parsea
    ni valida WGSL ni escribe GLSL; el módulo naga es perezoso. `NVSW_SHADER_PREVIA=0` vuelve atrás. El log
    de pipelines dice cuántas etapas salieron de memoria, de la SD y por naga.
  - **72 (E2b)**: la luz de escena (AO, `NV_AO=1`) ya puede crearse en la consola: wgpu-dk pasa a textura float
    las profundidades que sólo se cargan, y `scene_light::possible` pregunta con `wgpu_deko3d::llega_a_glsl`.
    Verificado en la PC con los 6 programas reales (sin la reescritura fallan 4). Medir su costo de GPU.
    `NVSW_PROFUNDIDAD_FLOAT=0` la apaga.
  - **73 (E4a)**: grupos de ligado preparados al crearlos (orden y dinámicos), sin Vec ni sort por dibujo.
  - Medir cuando vuelva la consola: arranque y tirones (dos corridas: la primera rehace la caché), luego
    `NVSW_UAM_FLAGS=447` (lo que usa renut) contra 0 en escena fija y Pip-Boy, con capturas; `NV_AO=1` aparte.
- **`NV_DRAW_ITEMS`, cerrado (16/12, sin consola)**: el «+10 ms fijos» del ajuste lineal lo hacían 3 ventanas de
  387–600 dibujos por corrida (transición a la cámara automática). En la escena (18 ventanas ≥900 dibujos): base
  **92,0 ms**, registros **92,7 ms**. Los 72 µs del «plain» de `keep.rs` son la muestra con caché fría (en
  descanso, 31–38 µs): repetir a 48 µs no gana. Para ajustes lineales de `perf.txt`: separar poblaciones antes de
  creer la ordenada.
- **Sesión de consola lista para el 6b** (`switch/scripts/sesion-6b.sh [NRO|-] [corridas...]`): sube el 75 a
  `nvswitch-b.nro` y `nvswitch.nro` verificando el SHA, y corre 10 mediciones con capturas (dos arranques,
  `NVSW_UAM_FLAGS=447` ×2, cuatro de Pip-Boy con `NV_B_GPU_TIEMPOS=1`: base, 447, compresión, aniso 4; `NV_AO=1`;
  `NVSW_BIND_DIFF=0`). Antes de cada una mira el HOME y se detiene si está ocupado. ~1 h. Resumen en
  `~/fnv/medidas/s6b-resumen.txt`. `medir.sh` y `corrida.py` traídos al día desde `switch-phase` (recorrido,
  `home_libre`) y `medir.sh` con `PIPBOY=1`.
- **Cómo medimos contra renut ultimate base (16/12, sin consola).** Sus reglas: nada de capturas durante lo
  medido (`pixelPeek` frena el juego ~250 ms), control de la misma sesión en orden ABBA (la consola deriva unos %
  entre sesiones), la primera corrida con caché de shaders nueva no cuenta, FPS con el juego sin instrumentar
  (sus timestamps por ítem «leen más rápido» que lo que da el frame), entradas desde el propio juego mejor que por
  red, y A/B dentro de la misma corrida (mitades alternas de 4 s) para sacar el ruido de la escena. Lo nuestro,
  revisado en las 100 corridas guardadas: relojes en el mundo siempre 1020/460,8/1331,2 MHz, SoC 43–46 °C, la
  batería no pesa (la misma escena da 92,0–92,9 ms en 5 sesiones, con 89 % y con 62 %), y el juego escribe poco
  (~300 líneas de log por corrida, `perf.txt` cada 120 frames): **la forma de medir no explica los FPS**.
  Corregido en `sesion-6b.sh`: control 66/75/75/66 en la misma sesión, corridas de calentamiento que no cuentan,
  el Pip-Boy medido sin `NV_B_GPU_TIEMPOS` (los timestamps por dibujo esperan a la GPU: sólo una corrida aparte
  para repartir), y un par `CAPTURAS=extremos` (`corrida.py`: sin capturas en medio, una al final) para medir lo
  que cuestan las capturas. Pendiente de código: recorrido desde el propio juego y A/B dentro de la corrida.
- **Bloque 76: recorrido desde el juego** (`NVSW_RECORRIDO=1`, o los segundos; 1 = 170). El hilo del mando
  (`horizon_window.rs`, `Recorrido`) pone los sticks él mismo: espera tres segundos seguidos de más de 600 dibujos
  por frame (el mundo, con `latido::dibujos()` nuevo), 10 s para asentar, y repite avanzar 3 s / volver 3 s /
  girar 1,2 s / quieto 0,5 s, con dos giros a la derecha y dos a la izquierda (cada cuatro ciclos vuelve al rumbo:
  el error de un giro no se acumula). Las fases van al log desde el latido (`[nvhost] bloque 76: recorrido…`); el
  hilo del mando no escribe en la SD. `medir.sh RECORRIDO=juego` lo usa y no manda órdenes por red (por red,
  dos corridas iguales del 66 dieron 15,9 y 16,9 FPS). `sesion-6b.sh` pasa al 76: ABBA 66/76 quieto (el 66 no lo
  tiene) y un par `rec-1`/`rec-2` para ver si el recorrido del juego repite.
- **Bloque 77: `perf.txt` abierto una sola vez.** Hasta el 76 el hilo principal lo abría y cerraba en cada línea, en
  medio de `present` (cada 120 frames). futari-nx tuvo tirones de 1.022 y 277 ms por escrituras a la SD desde un
  hilo del juego, y renut sacó las suyas del hilo de render; nuestro latido ya había visto que abrir un archivo
  nuevo se queda esperando si la tarjeta se traba. Ahora queda abierto (como `latido.txt`; no en otro hilo: el 67
  mostró que un hilo escribiendo al cerrar tumba el proceso) y cada línea termina con `escritura de perf X ms`, lo
  que tardó la anterior. La sesión 6b pasa al 77.
- **Lo leído de renut ultimate y sus enlaces (16/12)**, lo que nos sirve: (1) PGO + LTO fue su mayor ganancia
  (+9,2 % en SASRT), pero un perfil viejo se descarta en silencio (SASRT perdió 9 %, N&B 13 %) y hay que entrenar en
  la escena que importa: el nuestro (4/12, `~/fnv/pgo`) es anterior a 60 bloques: si se repite, reentrenar en el
  mundo. masseffect-nx también midió LTO y PGO sin ganancia. (2) Cuatro núcleos: NPDM del forwarder con CPU 0–3 en
  `atmosphere/contents/<id>/exefs/main.npdm` (el id de sphaira sale del SHA-256 de la ruta del NRO); ojo: el
  `pthread_create` de libnx le da a cada hilo la máscara entera, hay que sacarle el núcleo 3 a los hilos del juego
  (renut envuelve `svcSetThreadCoreMask`), y el sistema usa ~la mitad del núcleo 3: sólo audio y compilación de
  shaders. (3) El modo rápido oficial de CPU baja la GPU a 76,8 MHz (masseffect: 3,2–4,5 FPS); el nuestro sólo
  corre en la carga. (4) Medir sin OC (a nfsmw y masseffect los engañó días). (5) Un hilo de presentación subió
  1,5 FPS de media pero triplicó la dispersión (nfsmw: apagado). (6) No leer de memoria de subida (no cacheada en
  la Switch, futari: 91 % de su hilo). (7) Nuestros eventos y relojes no tienen el problema de candados de renut
  (fila 65: 0,4 % del principal en esperas) ni el de `mallinfo`.
- **Segunda lectura (16/12): measuring/optimization-paths/known-issues/performance-history/native-renderer/startup de
  masseffect-nx; measuring/toolchain/platform-notes/mesa/console-overlays de nfsmw-nx; pgo-lto/four-core-mode/
  render-thread-for-ports/deko3d-port-faq/deko3d-shader-optimisations/porting-start-here de renut-nx.** Lo que nos toca:
  - **Prioridades de Horizon:** sólo 0x3B se reparte por turnos (~10 ms); las demás son cooperativas (un hilo ocupado
    no suelta su núcleo ante iguales o menores). Nuestros 77 hilos nuevos son todos 0x3B (log del bloque 93) y el
    principal 0x2C: no hay hambre entre iguales, pero el hilo de render/cola compite por turnos con los del juego y el
    principal lo espera ~3 ms por frame («respuestas»). masseffect subió su render a 0x2B: +1,8 FPS. Candidato a
    bloque: render/cola a 0x2C o 0x2B con un interruptor, medido con ABBA. Regla de nfsmw: bajar al que acapara, no
    subir al que pasa hambre; un hilo de presentación con la misma prioridad que el render llevó los frames de más
    de 50 ms del 8 al 48 %. El núcleo preferido no fija; la máscara exclusiva sí, pero empeoró los peores frames.
  - **SD:** ~2,3 ms fijos por llamada de lectura más 69,5 MB/s (masseffect): abrir/leer de a poco es caro. Apoya el 77;
    revisar si el principal lee archivos en el mundo.
  - **Ruido:** 2–4 % entre sesiones (renut), ~3 FPS corrida a corrida (masseffect); pares de 15 s marcan mal, usar
    mitades de 30 s o más y un control que no hace nada. Contar sólo ventanas en movimiento; reportar la fracción de
    frames de más de 50 ms además de la media. Dos procesos medidos a la vez dieron todo 60 % más lento (nfsmw).
  - **Relojes leídos con cronómetro por paquete/dibujo** (~50.000 lecturas por frame) costaron ~¼ del hilo de anillo de
    nfsmw: muestrear 1 de cada N. Nosotros no medimos por dibujo salvo `NV_DRAW_ITEMS`/`NV_B_GPU_TIEMPOS`.
  - **PGO:** renut no publica ganancia de PGO/LTO propia (sólo tiempos y tamaños); masseffect: LTO y PGO sin ganancia
    (su primer +5 % fue ruido de sesión); nfsmw: LTO+PGO+orden de funciones ~+12 % junto con llamadas directas. Trampas:
    perfil viejo descartado en silencio (verificar con los avisos de desajuste encendidos), contadores de hilos que
    salen negativos (`-fprofile-correction`), entrenar con los perfiladores apagados, UB que aparece al inlinear
    (xxHash con LTO+PGO rompió las claves de caché de nfsmw).
  - **Cuatro núcleos:** NPDM en `sdmc:/atmosphere/contents/<id>/exefs/main.npdm` (CPU 0–3, núcleo 0, prioridades 28–59,
    principal 44, espacio de 39 bits); id de sphaira = primeros 8 bytes del SHA-256 de la ruta del NRO; lanzar dos
    veces. renut no publica ganancia de FPS sólo por el núcleo 3; el sistema deja ~55 % libre. Nuestro `compat.rs` ya
    tiene `NVSW_NUCLEO3` y vuelve a poner la máscara tras `pthread_create` (bloques 93 y 150).
  - **Varios de Horizon:** nunca leer `cntvct_el0` (fallo); `apmSetPerformanceConfiguration` vuelve antes de cambiar
    el reloj; el modo rápido de CPU baja la GPU a 76,8 MHz; `std::thread::detach` aborta con libnx 4.12; `fflush` no
    llega a la SD, hace falta `fsync` para que sobreviva a un cierre desde HOME (caché DKSH).
  - **Shaders (uam de renut):** la mayoría de las ganancias de sus pases son estáticas (instrucciones, GPR); pocas con
    A/B en consola. El total estimado de una ronda fue −5 % PS / −10 % VS pesado por GPU. Esperar poco de 447 en FPS.
- **Bloque 78 (16/12): `NVSW_PRIORIDADES`.** Prioridad por nombre de hilo (prefijo; hex 0x1c–0x3b), puesta por el
  propio hilo al arrancar en `qos::thread_started` (`crates/qos`, módulo `horizon`), que llaman `nv-render`,
  `nv-wgpu-submit`, `nv-wgpu-finish 0`, `game thread N`, `render helper N`, `nv-draw` y los demás del port. Ejemplo:
  `NVSW_PRIORIDADES=nv-render=2c,nv-wgpu-submit=2c`. El latido lleva a `log.txt` una línea por hilo cambiado
  («bloque 78: hilo "nv-render" de prioridad 0x3b a 0x2c») y el arranque dice la prioridad del principal (se espera 0x2c; no estaba medida). Sin la
  variable no cambia nada. Motivo: sólo 0x3b se reparte por turnos en Horizon; el render compite con los hilos del
  juego en 0x3b y el principal lo espera ~3 ms por frame. masseffect subió su render a 0x2B (+1,8 FPS). En la sesión:
  prio-2c y prio-2b en ABBA contra prio-base y b78-1/2, y una con recorrido. Riesgo a mirar: con 0x2b el render no
  suelta su núcleo ante el principal; ver los frames de más de 50 ms y que el audio no corte.
- **`sesion-6b.sh` tenía dos listas `CORRIDAS` viejas (del 75 y anterior) después de la buena:** bash usaba la última
  (sin columna de NRO). Borradas el 16/12; la sesión ahora mide el 78 (que incluye 76 y 77).
- **Bloques 79–83 (16/12, sin consola):** reescrituras chicas del hilo principal encontradas con el perfil a nivel
  de instrucción (`scripts/perf/perfil-asm.py`, ver `PLAN-CPU.md`, «Actualización 16/12, tarde»): contador de
  audio sin salto, `Recorder::emit` sin `dyn`, `Store::load/store`, `Mem::zero_raw/read` y `push_frame` con el
  caso común primero. Mismo resultado (pruebas contra la versión anterior). Se miden juntos: NRO del 83 contra
  el 78 en la misma sesión. Las pruebas de engine-core vuelven a compilar; dos de familias fallaban de antes.
- **Pip-Boy, sin consola:** las imágenes se crean en bloques (no lineales) y el sesgo del muestreador es 0: no
  son la causa de los 60 ms del desenfoque. Hipótesis por revisar con el WGSL: una textura de barrido grande sin
  mipmaps muestreada con coordenadas multiplicadas (`c0.w`) que destroza la caché de texturas.
  `corrida.py` ahora borra y baja `gpu-shaders.txt`: la corrida `pip-tiempos` de la sesión trae el shader.
- **`llvm-addr2line-21` de la PC** en lugar del de devkitA64: el de devkitA64 se queda sin memoria (código 137)
  con algunas direcciones del ELF de ~650 MB.
- **Tirones al crear pipelines (corrida del usuario, 17/12, NRO del 86, `~/fnv/medidas/usuario-1217-0230`):**
  el 2 FPS en VATS y los cortes de 0,5–4,5 s al entrar a zonas nuevas son programas que no estaban en la caché
  de la SD: 66 compilados por naga + UAM en plena partida, 45 s en total (~0,7 s de media, el peor 4,5 s), en el
  hilo del dispositivo, así que el principal espera el present y se congela todo. La primera corrida de la misma
  sesión salió entera de la SD (0 compilados) y no tuvo esos cortes. Lo compilado se guardó (132 archivos nuevos
  en `shader_cache_b`, familia `a8b9809387e9a96c-f0`, 176 programas en total): esos no se repiten en el 86.
  Pero la clave lleva el hash de `libuam.a` y el de `shaders.rs` + naga, así que un build que cambie cualquiera
  de los dos recompila todo de nuevo (en la SD conviven las familias `f882…`, `8fce…`, `a8b9…-f447` y `a8b9…-f0`).
  Opciones: (1) compilar en otro hilo y saltear los dibujos de ese pipeline hasta que esté (sin congelamiento,
  un objeto que aparece un instante tarde); (2) llenar la caché desde la PC con un UAM para x86 y el WGSL de
  cada shader (`sdp-convert` ya convierte los paquetes, pero el WGSL depende del enlace de cada dibujo:
  formatos de vértices, varyings, recorte, así que habría que volcar los enlaces que se usan); (3) no
  cambiar UAM ni `shaders.rs` sin necesidad, para no invalidar la caché.
- **Bloque 161 (17/12): la lista de pipelines también en la Switch.** nv-rs ya prepara antes del menú, pero en
  dos partes: los módulos (los 763 del log, «made ahead on the module threads») y los pipelines de su lista
  (`d3d9-wgpu/data/pipelines.txt`, 275 entradas grabadas en la PC: intro, menú, carga, Doc Mitchell, creación
  del personaje, Goodsprings; más la lista local que cada partida va sumando). La lista sólo se lee con
  `NV_WGPU_CACHE`, que pone el launcher de la PC: en la Switch nunca se cargaba (ninguna línea «pipeline list»
  en el log), así que cada pipeline compilaba con UAM en su primer dibujo. Ahora nvhost pone
  `NV_WGPU_CACHE=sdmc:/switch/nv-rs-switch/wgpu-cache` (`NVSW_LISTA=0` lo apaga; `corrida.py preparar` crea la
  carpeta) y `cache::write_replacing` borra el archivo viejo antes del rename en Horizon (libnx no reemplaza;
  sin eso la segunda escritura de la lista fallaba y no se escribía más). Qué mirar: la línea «pipeline list: N
  entries», cuánto tarda el arranque hasta el menú (la primera vez compila lo que falte en la caché de la SD),
  que `wgpu-cache/pipelines.txt` crezca entre partidas, y que VATS/zonas ya vistas no corten.
- **Merge de phase-1ne main (17/12, `58559be9b`, Havok nativo, arreglo del #39, LOD Fixes)**: compila en CI con
  `codegen-units=128` en engine-typed y 12 GB de swap (sin eso el runner se queda sin memoria; a veces igual hay que
  relanzar). ABBA contra la b161: escena fija 10,8/10,9 contra 10,9/10,9; caminando sin diferencia fuera del ruido.
  Cuidado: si los relojes del log (bloque 115) marcan 1428 MHz todo el tiempo, quedó un override temporal del
  overlay de sys-clk (no se guarda en `config.ini`); el juego pide 1785 en la carga y 1020 jugando.
- **163–164 (17/12) — la escena fija estaba limitada por la GPU**: con `NV_B_GPU_TIEMPOS=1`, ~61 ms de GPU por frame
  a 460,8 MHz, casi todo en la pasada principal a 1280x720 (da 10,9 FPS con la CPU a 1020 o a 1428). El traductor
  emulaba en cada `mul`/`mad`/`dp*`/`lrp`/`nrm` la regla de D3D9 «0 por cualquier cosa da 0» (multiplicar, dos
  comparaciones y un select). ABCD DCBA (`~/fnv/medidas/gpu-1217`), GPU por frame: base 62,7/59,7 ms; multiplicación
  directa 25,0/25,1; `NVSW_RES=960x540` 33,2/33,1; las dos 18,2/18,2. Capturas: la multiplicación directa igual a la
  base. FPS 10,9 → 11,9: con la GPU libre manda el hilo principal (~84 ms de lógica; render y cola casi ociosos).
  **164**: la multiplicación directa es la de la Switch por defecto (`inf()` da el mayor finito, así `rcp(0)·0`
  sigue en 0); `NV_D3D9_MUL=d3d9` vuelve a la regla exacta para buscar un píxel roto. En PC sigue la exacta.
  `NVSW_RES=ANCHOxALTO` queda como opción (cambia iSize W/H sólo en la copia del ini que lee el juego).
  **165**: en el preludio directo, `rcp`, `rsq`, `lg`, `pw` y `nrm` pasan a la operación del hardware con un tope en el
  mayor finito (un clamp en vez de hasta tres comparaciones y selects por llamada); `0·resultado` sigue en 0.
- **Higiene (18/12)**: `sin_pases_extra` (bloque 54) estaba entre el marcador `// Typed from 00873200` y `world_pass` (le
  robaba el marcador); la copia del final del frame del bloque 57 se llama `frame_end_in_helper`; los `.xz` de
  `perfiles/b29` y `b32` salen del repo (no admite binarios; copia en `~/fnv/medidas/perfiles-repo`). Pendiente:
  `frame_end_in_helper` es una copia de ~150 líneas del final de `fn_0086ff70`; conviene una sola función para los dos
  caminos (riesgo: el original cambia y la copia no).
- **166 (18/12) — partida del usuario con la b161 (`~/fnv/medidas/usuario-1218-2204`)**: un crash (Atmosphère,
  User Break) en el hilo de envío: `dkp_view_free` → `mutexLock` sobre basura. La vista llegaba a su contexto por
  `view->texture->ctx`; con la textura ya liberada (las imágenes de la cadena se liberan directo, sin la cola de
  basura) eso es memoria reciclada. Revisión: la causa es una carrera, el hilo de envío y `poll` recogían la
  basura a la vez y liberaban fuera del candado; uno podía liberar una textura mientras el otro tenía su vista.
  Ahora la vista guarda su propio `ctx` y la basura se libera de a un hilo, en el orden en que se tiró. Para traducir las direcciones de un
  crash usar `nm -n` con `ulimit -v` y buscar por bisección: `addr2line` sobre el ELF de 665 MB se queda sin
  memoria y tira la PC. También: el modo rápido (1785) se pedía en todo menú, VATS/Pip-Boy/diálogos incluidos;
  ahora sólo en cargas y en el menú principal (`NVSW_BOOST_MENUS=1` vuelve a lo de antes). Y el retraso de los
  controles: `desired_maximum_frame_latency` 1 en la Switch (dos imágenes en la cadena en vez de tres, un frame
  menos entre el control y la pantalla); `NVSW_LATENCIA=2` vuelve a la de antes.
- **166 probado por el usuario (18/12)**: Pip-Boy a 30 FPS, VATS mejor (la segunda vez; la primera compila sus
  pipelines), los controles con menos retraso, el mundo apenas más fluido (ahí manda el hilo principal). Cerró a
  la hora (`~/fnv/medidas/usuario-1218-2308`): `failed to spawn thread: OutOfMemory` en un `std::thread::spawn`
  de `d3d9-wgpu` que guarda la lista de pipelines (bloque 161) en un hilo nuevo, con el heap ya lleno tras una
  hora de juego (texturas 27 → 76 MB, búferes 64 MB más su copia, espejos de lectura 44 MB). No hubo informe de
  Atmosphère: fue el pánico de std, `exit(3)`.
- **167**: esos guardados (las dos listas de `device.rs` y `cache.rs`) usan una pila de 256 KiB y, si el hilo no
  se puede crear, escriben en el momento en vez de cerrar el juego. Pendiente: la presión de memoria en sí
  (copias de búferes y espejos de lectura). Los hilos del juego ya no piden 64 MiB (bloque 63: 1 MiB).
- **168**: la línea del 115 dice el heap libre de newlib (`mallinfo`: lo libre dentro de lo pedido más lo que
  el heap todavía no pidió). El kernel cuenta el heap entero como usado desde el arranque, así que hasta ahora
  no había número de cuánto quedaba durante la partida. Revisión: la reserva de emergencia de 64 MiB se suelta
  antes del primer frame (bloque 64), así que durante la partida no hay colchón; y la memoria de deko3d va por
  el `malloc` de C, que la reserva (de Rust) no cubre. El heap del juego en sí (su ventana de 1 GiB) no fue lo
  que se llenó: fue el del proceso (host, texturas y búferes de deko3d, espejos).
- **Partida del 18/12 con la 168 (usuario)**: la radio anda perfecta; VATS con varios enemigos (interior) bien;
  las charlas con NPC a 30 FPS; el retraso de los controles se nota más en interiores (a confirmar en el log si
  ahí manda la GPU); «a veces al disparar no responde».
- **169**: el disparo perdido era un toque corto del gatillo apretado y soltado entre dos consultas del juego: el
  hilo del mando lee cada 10 ms y deja sólo el último estado, y el juego pregunta una vez por frame (60-70 ms a
  15 FPS). Ahora lo apretado desde la última consulta cuenta como apretado en la siguiente (`PULSADOS` en
  `horizon_window.rs`, botones y gatillos). 169b, tras «un tiro funciona, luego se retrasa»: soltar y volver a
  apretar entre dos consultas se veía como «sigue apretado» (sin disparo nuevo); ahora también se recuerdan las
  sueltas (`SOLTADOS`) y cada consulta ve en orden suelto y después apretado. Si el juego preguntara dos veces
  por frame, la segunda consulta ve el paso siguiente; `XInputGetCapabilities` también consulta, pero el juego no
  la importa.
- **Partida del 18/12 con la 169b (usuario)**: fluido al cambiar de celda; en combate, después de disparar, el
  control pierde la fluidez. Perf: ~16 FPS de media en el mundo, la lógica sube a 140-165 ms por frame en los
  tramos de combate y hay congelamientos de 2 a 11 s fuera de las cargas (frames 3004, 10205, 12005, 12965…).
  `tirones.txt` quedó vacío: nvhost nunca creaba `HitchLog`.
- **170**: con `NVSW_TIRONES` en `entorno.txt`, nvhost crea el registro de tirones de nv-rs y lo llama después de
  cada frame (`record(engine, None)`, sin las marcas de etapas). Sin la variable no existe ni enciende contadores.

### Arreglos de motor a futuro (cuando nv-rs esté estable; idea, no implementar todavía)

Candidatos de la comunidad de PC para los tirones en combate y la carga en el hilo principal (el usuario recuerda
que en el original pausar ayudaba al hilo principal; coincide con la carga en segundo plano apagada en nuestro INI):
1. **New Vegas Heap Replacer (NVHR)**: el asignador del juego, nativo y más rápido (coordinar con phaseone).
2. **New Vegas Tick Fix (NVTF)**: precisión del reloj, tablas hash más grandes (`bRedoHashtables`), espera de las
   secciones críticas, física dependiente de los FPS.
3. **lStewieAl's Tweaks & Engine Fixes**: filtrar los de rendimiento (combate, IA, carga de celdas).
4. **JIP LN NVSE**: ver qué arreglos de motor faltan en la crate `jip`.
5. **New Vegas Stutter Remover (NVSR)**: viejo, como referencia (suavizado de frames, secciones críticas).
6. **New Vegas Anti Crash (NVAC)**: estabilidad.
7. INI: marcas en los personajes (`bSkinnedDecals`, `uMaxSkinDecals`, `uMaxSkinDecalsPerActor`), lo primero a probar
   para el disparo; carga en segundo plano (`bUseBackgroundFileLoader`, `bBackgroundLoadLipFiles`,
   `bUseThreadedAI`, hoy en 0, riesgo de crashes); `iPreloadSizeLimit` (hoy 25 MB).
Ordenarlos con lo que diga `tirones.txt`.
- **Partida del 18/12 con la 170 (registro de tirones, `~/fnv/medidas/usuario-1218-0221`)**: 263 tirones. Causas:
  `ov_read` del hilo 13 del juego (voces OGG en combate) 97 tirones, 28 s; lecturas de `textures*.bsa` en el hilo
  principal 70, 21 s; música por DirectShow (hilo 10) 10, 10 s; 6 pipelines hechos al usarse (uno de 1,5 s);
  ráfagas de 30.000-85.000 bloques de memoria al abrir menús. Nipton con la Legión: 5-8 FPS; centauro de noche
  6-13. A confirmar: la cara del personaje en tercera persona se ve blanca y lisa; el suelo de Nipton de noche,
  muy blanco.
- **171**: un hilo del juego cuyo `ov_read` no encuentra nada decodificado espera su tanda con el candado global
  suelto y lo despierta el decodificador (`wait_batch`), como ya hacía el hilo principal; antes daba turnos de
  `Sleep(1)` que volvían a tomar el candado mil veces por segundo. El mismo cambio, con un test, va a la rama de
  integración del fork (`phase/integracion`, 11 de 11 tests de `vorbisfile` en la PC). Los tests de
  `engine-platform` no compilan en la PC en esta rama (partes sólo de Horizon: `audout`, `defer_to_join`); ya
  pasaba. Ojo: pasados `WORKERS_MAX` (4) decodificadores, un sonido se decodifica dentro de `ov_read` con el
  candado tomado; si los tirones de `ov_read` siguen, mirar ese camino.
- **172** (diagnóstico local, pendiente de compilar y medir): con NVSW_TIRONES, el latido imprime
  [pad172] cada 5 s tras la espera inicial. main sigue el índice de tirones.txt y perf el último
  presentado en la ventana. Máximos en ms@main: intervalo HID, intervalo entre lecturas de mando,
  edad de la última muestra al leer, espera desde un cambio sostenido del stick derecho de al
  menos 4096 unidades hasta la consulta y separación de presentaciones. Los máximos pueden ser
  de cuadros distintos. No es latencia física hasta pantalla. Comparar al cambiar de celda y al
  subir los FPS en interiores. El usuario estaba probando gráficos altos con Ignacio Rivas.
  No hay bug de cara blanca. Brillo del cielo y algunas superficies de prioridad baja.
  - **Medido 18/12 23:36**. Build 50428318285 instalada, SHA e578d8b36f59… en ambas rutas.
    En 16 cambios por escena, edad máxima de muestra 10 ms, cambio a lectura 62 ms exterior y
    37 ms en Solar Collection Tower. En el interior hubo hasta 113 ms entre lecturas y 115 ms
    entre presentaciones. Frames 1351 y 1951 con 71,6 y 49,5 ms en Present. La carga por coc
    no mide la latencia de cámara al abrir una puerta. Separar usuario 0 de las otras consultas
    (mando_actual se llama antes del filtro), seguir el paquete hasta Present y controlar el costo
    de las capturas. Ver ~/fnv/medidas/b172/informe.md. Entorno original restaurado.
  - Después de cada prueba por red, también las manuales y las que se interrumpen, ejecutar
    `detachController` de sys-agent y confirmar `attached=0` en `controllerDump`. No enviar más
    botones después. El mando virtual quedó en el puesto 1 tras la prueba de la b172, el físico
    pasó al 2 y el port sólo lee 1 y portátil. Soltar el virtual no renumera el externo que ya está
    conectado. En HOME, Mandos, Cambiar el orden, L + R en el externo. Confirmar `npad=0` físico.

### b173 — XInput y giro hasta Present

GetCapabilities y GetState de usuarios distintos de 0 ya no consumen pulsos. En [pad173], hid_swap es el máximo desde el cambio HID hasta que vuelve queue.present del primer Present enviado tras leerlo. tramos_ms separa HID a lectura, lectura a envío y envío a retorno para ese mismo pico. Se sigue el primer giro por envío. perdidos cuenta marcas sobrescritas sin retorno. No mide la pantalla ni garantiza que el juego haya aplicado el giro a ese cuadro.

#### Cierre de sesión · Codex · 19/12/2026

- Codex documentó las pruebas de b172 en `8c1f3a41e` y agregó la liberación del mando
  virtual en `corrida.py` y la nota de reasignación de arriba en `1f18c2e95`.
- En `eef484fd0` Codex separó la consulta de conexión de la lectura de pulsos y agregó
  la correlación con Present. Pasaron las cuatro pruebas de `pad_timing` y la
  [compilación b173](https://github.com/Lau5555/NVRS-NX/actions/runs/50435041016).
  Ambas copias del NRO en la SD dieron SHA-256
  `739a7b8dd9b2522fd64f98a1976d0c86f4ff53368ad0b1f3c3d213f2f82fd70d`.
- Prueba de Codex con mando virtual. Máximos HID a retorno de Present de 140 ms
  en Mojave (5 cambios) y 75 ms en HELIOS One (16). Separar los 7096 ms durante
  la carga por `coc`. Se restauró el entorno y se verificó `attached=0`.
- El usuario informó que el delay mejoró muchísimo. Es una percepción de la partida,
  sin comparación controlada. Codex revisó dos capturas y un video de 30 s.
  Sigue el brillo del cielo y algunas superficies, prioridad baja. Sin bug de cara blanca.
  Los máximos del contador de FPS no miden el delay del mando.
- Informes locales de Codex en `~/fnv/medidas/b173/informe.md` y
  `~/fnv/medidas/b173/partida0132/informe.md`. El segundo directorio conserva los
  registros y el material de la partida. Para b174 ver [sincronización](upstream-sync.md).

### b174 — integración experimental

Base b173 más phaseone/main b92c6f083 (126 commits). CI 50438861471 en verde, NRO instalado según el usuario (SHA-256 local d879e9098ab0…). Falta la comparación controlada con b173.

### b175 — código nativo de phaseone (19/12)

Sobre b174, integración completa hasta 01e425922. Incluye 45 lotes de Havok, animación,
colisiones, ragdoll y serialización, además de rutinas de Core, Gamebryo y arranque.
Sin cambios de configuración, render ni mando del port. Medición ABBA en PLAN-HILO-PRINCIPAL.md.

#### Diagnóstico de audio b175

Con NVSW_TIRONES, cada línea [pad173] va acompañada de [ogg175] en latido.txt.
Se acumulan cantidades y microsegundos por camino sin escribir por lectura.
El commit e47f09731 permite aislar el cambio de base si se necesita un control
sin instrumentación. No se cambió el límite de trabajadores ni la política de bloqueo.
No usar corrida.py preparar para estas pruebas porque reescribe Save1_Exterior.fos.

#### Cierre de b175 en la consola (19/12)

- NRO de 45b006d91, 163.968.140 bytes. SHA-256 de nvswitch-b.nro y nvswitch.nro
  leído de la SD tras el último control de b174, en ambos casos
  `fa15b90a96f984f982224e9a75704f01eb724577f086b103c32dd975c2b5b3fc`.
- Para cargar sin modificar partidas se usó `65 load Save1_Exterior` en comandos.txt
  y NV_SAVE_OUT apuntando a b175-prueba. Entorno original restaurado y archivo
  temporal retirado después de cada corrida. HOME, running=0 y attached=0.
- Goodsprings, 941 dibujos por cuadro. b174 dio 11,80 y 11,75 FPS, b175 dio
  12,00 y 12,55. Conservar b175 para probar combate. No cambiar los cuatro
  trabajadores sin reproducir el tirón. El registro log.txt superó 1 MiB.
  Respaldarlo y rotarlo antes de la próxima prueba para recuperar los relojes.

#### Pruebas de juego b175 (19/12)

- Cuatro sesiones en consola, sin cierres inesperados. Evidencia local en
  `target/medidas/b175/{campo,combate,vats,ritmo}`. Se respaldó el log anterior
  como log-previo-b175.txt en la SD. Entorno restaurado y attached=0 al cerrar.
- Se reprodujo el tirón de combate y el de la puerta de HELIOS One. Ver
  PLAN-HILO-PRINCIPAL.md. El Pip-Boy abrió a 30 FPS. VATS llegó al tutorial
  con un Powder Ganger seleccionado. Queda pendiente ejecutar la secuencia completa.
- Gatillo, prioridad baja. Pistola de 9 mm, cargador de 13, sin invulnerabilidad.
  Seis pulsaciones de ZR espaciadas consumieron seis balas. Con clickSeq y pausas
  W800 también seis. Con W400 se consumieron tres en dos pruebas de seis pulsaciones
  cada una. Recargar con Y funcionó. Falta separar cadencia del arma y lectura de
  XInput antes de atribuirlo al mando.

### b176 — recuperar los hilos terminados de Horizon

En el ELF de b175, `__syscall_thread_detach` es débil y sin definición. El código
de `pthread_detach` devuelve 88. Al descartar el JoinHandle de un trabajador de
Vorbis no se liberaban su pila y su handle. En las cuatro pruebas los registros
del bloque 64 se detuvieron en 94, 95, 96 y 97 entradas respectivamente y los
archivos nuevos pasaron a decodificarse sin hilo. Ningún caso por límite de cuatro.

En b176, `crates/nvswitch/src/detached.rs` registra los hilos separados. Antes de
crear otro y en el latido comprueba la señal de salida sin esperar. Sólo entonces
cierra el hilo y libera el objeto de libnx. Referencia local, bevy-horizon-deko3d
compat.rs. Con NVSW_TIRONES, [hilos176] da totales de altas, cierres, errores y
falta de cupo. No cambia el código de los decodificadores ni el bloqueo del motor.
Verificar en el ELF que la función se enlaza y en combate que se superan las 100
creaciones, crecen los cierres y no aparecen lecturas sin_hilo.

#### b176 verificada · 19/12

Commit 61178d6d1 en b176-native, CI 50487519951. NRO y ELF en ~/fnv/nro/b176.
Las dos copias de la SD dieron SHA-256
`f37fd9b83bdb59badd9872571f13e0dcb7332025aa8c22e8672c5b2398071670`.
El ELF confirma la llamada a __syscall_thread_detach. Cuatro sesiones de consola
con 117, 164, 136 y 177 cierres al último latido, sin errores ni falta de cupo.
Cero lecturas sin_hilo en las cuatro. Conservar el cambio. Se recupera la
decodificación en segundo plano. Queda el autoguardado al viajar y optimizar
el hilo principal para subir los FPS. Ver PLAN-HILO-PRINCIPAL.md.

### b177 — conversiones nativas de Bethesda (19/12)

Base b176 más phaseone/main c3c8b150c, 104 commits. El paquete #57–63 incorpora
1314 funciones, entre ellas preparación de pasadas, propiedades de iluminación,
hierba y gestión de materiales. En batch.rs el comparador de tipos de pasada va
por typed_call y conserva la ruta por dirección para otros comparadores. No se
añadieron optimizaciones locales de dibujo a esta medición. Mantener de control
el NRO de b176 (61178d6d1). Ver upstream-sync.md y PLAN-HILO-PRINCIPAL.md.

Resultado del 19/12. Mantener instalada b176. En ocho lanzamientos ABBA,
b177 perdió 4,2 % en la escena fija y 3,5 % caminando. Sin errores de hilos
ni diferencias visuales evidentes en las capturas. Se restauró nvswitch-b.nro
con lectura y SHA-256 de b176. nvswitch.nro siguió en b176. Entorno restaurado,
HOME con running=0 y attached=0. Siguiente paso en PLAN-HILO-PRINCIPAL.md.

### b178 · diagnóstico del slot 0x7c

Sobre la integración completa de b177, con b176 como control instalado.
NV_SETUP_TIME=1 informa llamadas y ticks por destino del slot de constantes
en cada ventana. Conserva la consulta de la tabla después de texturas y los
hooks. Sin la variable no se consulta el mapa. Ver PLAN-HILO-PRINCIPAL.md.

[CI b178](https://github.com/Lau5555/NVRS-NX/actions/runs/50518369030)
y prueba fija completadas. Lighting 3.0 suma 53,48 % de los ticks de
constantes del slot 0x7c. Restaurada b176 con SHA-256 verificado. Para
b179 ver el candidato en PLAN-HILO-PRINCIPAL.md.

### b179 · despacho de constantes Lighting 3.0

NVSW_LIGHTING30_DIRECT=1 activa typed_call! para 00bbef90 en el slot
0x7c. Apagado por defecto. Mantener la lectura del destino tras texturas.
Comparar 0/1/1/0 en el mismo binario, sin NV_SETUP_TIME.

[CI b179](https://github.com/Lau5555/NVRS-NX/actions/runs/50523569890)
de dc6e784ba pasó en el segundo intento. El primero perdió comunicación
con el runner sin diagnóstico de Rust. No se cambió la configuración.
ABBA con calentamiento aparte. +0,86 % fijo y −0,18 % en movimiento.
Dejar apagado. Ambas rutas verificadas con el hash de b176 tras restaurar,
entorno original, running=0 y attached=0. Registros en ~/fnv/medidas/b179/.

### b180 · costo interno de Lighting 3.0

Con NV_SETUP_TIME=1, cada ventana registra llamadas y ticks por fase de
constants_with en NVSW_SETUP_LOG. Incluye las geometrías con esqueleto.
Mantener NVSW_LIGHTING30_DIRECT apagado. Separar diagnóstico y FPS.

[CI b180](https://github.com/Lau5555/NVRS-NX/actions/runs/50536710074)
de 5e68fef45 pasó al primer intento. Verificado el SHA-256 del NRO en la SD
`3fc47cdd0928c44836811e24f2070d06dc0c6a5de36c26e5a20ac6bf339d689c`.
Luces 37 %, mapas 24 % y modelo 22 % dentro de constants_with. Detalles en
PLAN-HILO-PRINCIPAL.md. Se restauró b176 y se verificaron las dos copias,
el entorno original, running=0 y attached=0.

### b181 · luces de Lighting 3.0

NV_SETUP_TIME=1 registra cinco intervalos de light_set_up por combinación
de luces direccionales y puntuales transformadas. Misma configuración de
b180, sin cambiar cálculos ni hooks. Separar el calentamiento.

[CI b181](https://github.com/Lau5555/NVRS-NX/actions/runs/50541175946)
de 074fc1ace en verde. SHA-256 local del NRO
`7bf6fb468e100c5618fefbd4bcceeaf75be299476748564c5b0f8337dd53b7a1`.
El 19/12 sys-agent no respondió antes de la primera comprobación de HOME.
No hubo escritura en SD. Última versión confirmada b176. Se retomó sin
recompilar según PLAN-HILO-PRINCIPAL.md.

Medición completada el 19/12 al recuperarse la conexión. Verificado el hash
de b181 por lectura de la SD. Las 231.187 llamadas analizadas en Goodsprings
transformaron una luz direccional y ninguna puntual. Ver el desglose en
PLAN-HILO-PRINCIPAL.md. Se restauró b176 y se verificaron las dos rutas.
Entorno original restaurado, running=0 y attached=0.

### Revisión de prioridades tras b181 · 19/12

Antes de compilar b182 se volvió a medir b176 con NV_STAGE_TIME=1. El
dibujo ocupa 52,88 ms de 82,79 en fijo y 38,33 de 69,64 andando. Priorizar
las dos mitades del mundo. Se archivó localmente el ensayo XY y se retiró
del árbol sin subir ni compilar un NRO. Ver PLAN-HILO-PRINCIPAL.md.
Entorno restaurado, running=0 y attached=0. Sigue instalada b176.

### b182 · revisión de Havok de phaseone

Rama experimental con el PR #70 completo sobre b181. No incluye el ensayo
XY ni cambios de render. El objetivo es corregir física y animación.
Comparar contra b181 con los diagnósticos desactivados. Ver upstream-sync.md.

[CI Horizon b182](https://github.com/Lau5555/NVRS-NX/actions/runs/50548806099)
de fc51b2fd3 pasó. Artefactos locales verificados en ~/fnv/nro/b182/.
La automatización de consola se detuvo antes de acceder a la Switch.
No quedó programada ninguna instalación. Retomar sólo cuando vuelva a estar
disponible. Sigue pendiente validar las correcciones y medir contra b181.
