# Plan de hilo principal y FPS · actualizado el 25/12/2026

## Estado: qué está hecho y qué falta · Claude · 25/12

**Para seguir el trabajo: [relevo/README.md](relevo/README.md)** (builds, próximo paso, reglas) y [relevo/PROBLEMAS.md](relevo/PROBLEMAS.md) (medidas).
Acá queda el registro por fecha: las secciones viejas valen como historia.

**Dónde estamos** (b257, relojes de fábrica): celdas al aire libre 29,5 / 23,7 FPS; peleas 8 a 14 disparando. Interior de prueba 38,7 (b256). Casino, sin repetir desde la b241: ~20 cruzando
y ~24 quieto. Meta: 30 estables.

**En uso**

| Qué | Medido |
|---|---|
| `DKP_CHUNK_POOL=512` | salón con plantillas 9,1 → 17,5 FPS (b217) |
| Plantillas de dibujo (`NV_NATIVE_RENDERER=1`) | +8 a +16 % al aire libre (b210) |
| Luces que titilan, reflejos, carteles y atajos (b232–b235) | casino 16 → 20; sin intercalar |
| Tres imágenes (`NVSW_LATENCIA=2`) | celdas al oeste 20,1 → 23,0; hasta un cuadro más de demora |
| Índice de archivos sueltos (`NVSW_INDICE_SD=1`) | la SD pasa de 15,0 s a 0,2 s por corrida |
| Shaders en un archivo (b225), registro en su hilo (b230) | arranque 52,4 → 44,7 s; sin tirones por registro |
| Memoria por hilo (b236), cola de obstáculos y `fmod` (b237) | sin medir por separado |
| Compresión del color (medida en la b256, encendida desde la b258) | interiores +2 a +4 %, celdas +2 %, misma imagen |
| **Memoria contigua (b257)** | pelea +22 a +66 % en casi todos los tramos contra la b256 |
| Sonido que se reintenta (b241) | no era la causa de la traba: la b241 se trabó una vez después de 13 arranques buenos |

**Medido y apagado:** reparto entre núcleos de la b242 (esqueletos sin ganancia; visibilidad, 2 a 3 FPS).

**Builds:** la b257 es la recomendada para jugar. La b258 y la b259 ya se compilaron y probaron; la b259 está medida pero el usuario todavía no la aprobó. La b260 (la b259 más el
arreglo de ZR, el menú «Mods» y la carpeta `mods`) compiló y se instaló el 26/12; falta probarla. Qué trae cada una: [relevo](relevo/README.md).

**Pendiente, en orden**

1. GPU: en cerca de la mitad de los tramos de la b259 es el límite muy probable. Confirmar con `NV_B_GPU_TIEMPOS=1`; después `NVSW_PREVIA_Z=2` (faltan fotos), comprimir la profundidad y contar los dibujos
   que quedan tapados del todo (idea de NoXblivion, última sección).
2. Peleas grandes: manda la física. En dos hilos ya no se cierra (b259), pero la mejora es chica o ruido. Sigue: `NVSW_FISICA_CUENTA=1`, `NVSW_CAJA_TERRENO=1` y estudiar cómo aplazar las escrituras a la física (lo hace Fallout 4).
3. Tirones: guardar (la foto al final baja de ~395 a ~278 ms; falta cargar esa partida tras reiniciar), cambio de arma, cruce de celdas, personaje que aparece (~250 ms), pipelines nuevas.
4. Preparar un cuadro mientras se dibuja el anterior: lo que más podría dar y lo más riesgoso.
5. Sesión de una hora cambiando de zona, por la memoria (cierre de la b241).
6. Cielo y bloom contra el original; comprobar que el menú rápido guarde.

**Descartado con medición** (la lista completa está en PROBLEMAS.md): `NV_CULL_COMPACT=on` (−18 a −27 %; ojo, `=1` equivale a apagado),
PGO (b257, sin mejora fuera de pelea; en pelea no hay dato), `NV_PAR_BONES`, `iNumHavokThreads=2`, `NVSW_OPACOS`, `NVSW_COLA_KB`, `fSplitDistanceMult=0.5`.
`NVSW_CAMINO_FONDO=1` no cambia los FPS y queda apagado.

## Prioridad tras b197 · GPT Astra (histórico)

b197 integra Phase hasta `bf261ed7d`. Para aislar este cambio, comparar
b196 y b197 con los mismos INI y SaltyNX apagado en ambas. Comprobar
la carga de texturas al cruzar celdas, los mipmaps elegidos, el movimiento
de actores, las transformaciones de cámara y la visibilidad del sol.
Separar los tirones de carga del coste en escena fija y revisar `pad173`.

Antes queda resolver el cierre de la tanda b193/b194. Cuatro intentos de
warmb193m llegaron al exterior y fallaron al volver a HOME. El cuarto
(`8wETuW0C`) terminó el recorrido con desconexión temprana y tampoco
volvió a HOME. La prueba de menú en b176 había incluido una dirección
antes de HOME. Las condiciones son distintas. Los calentamientos se
excluyen de las métricas. Cuando el cierre esté resuelto, Freebuff compara
ambos en ABBA, con relojes de fábrica,
sin perfilador y sombras solares desactivadas sólo durante la medición.
Usar la guía actualizada de [Freebuff](FREEBUFF.md).

1. **b190 frente a b191**: ABBA completada, sin mejora de rendimiento de b191.
   Mantener b176 como referencia probada; ver el resultado final abajo.
2. **b193 frente a b194**: validar la sincronización amplia de Phase,
   especialmente la nueva ruta nativa de `Controls::Poll` y XInput. El código
   puede reducir despacho emulado, pero no hay evidencia de menor latencia.
   Revisar FPS, colas, `pad173`, carga, cierres y diferencias visuales.
3. **Juego base**: tras confirmar b194, comprobar movimiento, puertas,
   colisiones, pendientes y animaciones en recorrido específico. Separar
   estas pruebas de la ventana ABBA.
4. **Diagnóstico b192**. Medir la cobertura de `NV_CULL_COMPACT=check`.
   El valor `1` deja la función apagada. Antes de comparar `off` y `on`
   con el mismo binario, verificar que haya recorridos y que no se registren
   discrepancias ni casos sin resolver. Conservar el valor predeterminado.

[Registro de cambios de Codex](CAMBIOS-CODEX.md). La numeración cambió al
priorizar la sincronización con phaseone. b183 actualiza main, b184 integra
los PR hasta #92 y b185 retira la caché de b17. El diagnóstico b186 separó el costo de
sombras. El usuario decidió priorizar el juego base y postergar las sombras.
b189 y b190 parten de b187. La prueba b188 no dio mejora clara. Se mantiene b176 como referencia estable.

El último clip de Fallout es en un interior; el usuario observa que el giro
se vuelve escalonado tras disparar, aunque el contador de FPS varía poco, y
que mejora al volver a girar. Es un síntoma visual, no una medida botón-píxel.
La nueva conversión de XControls de Phase hace pertinente cruzar HID, lectura
del stick, lógica y presentación al repetir ese caso.

Reducir el trabajo de dibujo del mundo que hace el hilo principal. Antes de
elegir otro cambio, estimar el máximo ahorro por cuadro sobre la escena
completa. El ensayo de transferencias XY queda en pausa. Ver al final los
tiempos de b176 y el alcance propuesto para el próximo bloque de render.

### Revisión de b197 · qué reescribir primero

1. **Constantes por dibujo**. En `engine-typed/src/shader/batch.rs`,
   `standard_set_up_and_draw` pasa por `shader_geometry_setups`. Para
   Lighting 3.0, `draw/lighting30.rs::constants_with` calcula la inversa
   del modelo, prepara luces y recorre los mapas de vértices y píxeles.
   `shader/constants.rs::set_shader_constants` vuelve a recorrer dos listas
   por mapa. Primero contar tiempo y entradas por clase con el mismo reloj
   del dibujo. Probar una ruta para entradas float contiguas sólo si el
   escritor nativo está activo, los datos se leen del mismo estado del cuadro
   y se preservan orden, errores y llamadas personalizadas. Volver al camino
   normal ante alias, direcciones parciales o llamadas que puedan cambiar
   el mapa. b190 ya compara constantes al escribir el paquete. El objetivo
   aquí es reducir preparación antes de esa escritura.
2. **Texturas**. En `shader/textures.rs::setup_geometry_textures` contar
   cambios efectivos de textura y sampler por pasada. Validar contra la
   segunda serie de texturas del terreno y las transiciones de celda.
   Leer los indicadores de la copia del cuadro, tal como hace Phase.
   b189 midió 15,39 ms de constantes y 6,32 ms de texturas dentro de
   37,482 ms de preparación y dibujo estándar en fijo. Esos costes incluyen
   trabajo necesario. Repetir el perfil en b197 antes de elegir el cambio.
3. **Giros**. Reanalicé las cuatro pasadas móviles de b190/b191 con el
   criterio de `giros_abba.py` y descarté ventanas sin swaps. Entre 48
   máximos de ventana, el tramo más largo fue lectura→envío en 30,
   HID→lectura en 12 y envío→retorno en 5. En una empataron los dos
   primeros. El máximo de B1 (219 ms) se repartió en 3/41/175 ms.
   Son máximos por ventana en exteriores, no la distribución de todos
   los giros ni una medición de la escena interior tras disparar.
   Para aislar esos picos, correlacionar por número de cuadro el envío de
   `engine-platform/src/d3d9real.rs`, la entrada a `Device::present`,
   la adquisición de imagen y el retorno de `queue.present`. No atribuir
   al mando ni a la GPU el intervalo completo antes de medirlo.

### Candidatos revisados en Phase para acercarse a 30 FPS · 21/12

30 FPS deja 33,3 ms por cuadro. La referencia medida de b176 gastó 82,79 ms
en fijo, de los que 52,88 ms correspondían a dibujo en el hilo principal;
las dos mitades del mundo sumaban 37,21 ms. Por ese reparto, el primer trabajo
es bajar y repartir preparación/dibujo de escena, no convertir al azar más
funciones de pathing ni optimizar getters de baja frecuencia.

| Prioridad | Funciones o ruta | Estado Phase | Evaluación para Switch |
|---|---|---|---|
| 1 | Extracción/preparación de escena y despacho de dibujos: `engine-typed/src/draw/extract.rs`, `draw/drivers.rs`, `d3d9-wgpu/src/device/native_scene.rs`; culling y armado de pasadas (`culling/update.rs`, `culling/par.rs`, `shader/batch.rs`). | PR [#21](https://github.com/phase-1ne/nv-rs/pull/21), borrador. | Es el candidato que coincide con los 52,88 ms de dibujo principal. El PR informa mejoras en PC, pero también más tirones interiores/transiciones y no tiene validación Switch. Revisar el paquete completo, no cherry-pickear piezas. |
| 2 | Reparto de trabajo del frame: extracción/dibujo en hilo auxiliar y culling en paralelo; proteger snapshots, recursos y liberaciones entre frames. | #21, #74 y partes de #76–#100 siguen fuera de `main`. | Probablemente necesario para acercarse a 30 FPS si el ahorro serial no alcanza. El plan de fases B/C ya registra bloqueos de concurrencia; requiere medir y cerrar esos riesgos, no sólo portar funciones. |
| 3 | Actualización de procesos y lógica del frame (`Main::OnIdle_UpdateProcessLists`, `ProcessLists::UpdateProcessLists`, update del jugador). | Existe en `main`, con llamadas nativas traducidas. | Medir su tiempo inclusivo en b194 antes de reescribir. El perfil disponible señala más costo en preparación/dibujo que en una función individual de lógica. |
| 4 | Broad phase Havok (`hkp3AxisSweep`), pathing, shaders individuales y XControls. | Havok y render en PRs abiertos; #104 ya está integrado para pathing/terreno/main/interfaz. | Prioridad por síntoma: física si domina movimiento/colisiones, shaders si GPU limita, XControls si crece `pad173`. #104 y el nuevo polling no prueban por sí mismos una mejora hacia 30 FPS. |

El PR #21 describe extracción SoA, culling, reutilización de buffers y
preparación nativa; reporta tiempos de PC (Goodsprings 16,84→11,13 ms y
transición 13,36→5,81 ms), no de Switch. Su cuerpo también advierte más
hitches interiores/transiciones en algunos ensayos. El NRO b194 ya compiló,
pero no está medido en consola; primero completar ABBA b193/b194 y comparar
tiempos por fase, GPU, FPS y peores cuadros. Sólo entonces elegir funciones
con ahorro recuperable suficiente. Ninguna función aislada identificada hoy
garantiza equivalencia con los 30 FPS observados en Skyrim.

## Propuesta original del 19/12 · numeración reemplazada

Meta de 30 FPS a frecuencia de fábrica, con 33,3 ms disponibles por cuadro.
En b176, el dibujo en el hilo principal ocupó 52,88 de 82,79 ms en fijo y
38,33 de 69,64 ms en movimiento. Dentro de esos tiempos, las dos mitades
del mundo ocuparon 37,21 y 24,87 ms respectivamente. Ver el desglose al final.
No sumar tiempos anidados. No extrapolar las cifras de PC del PR #21 a Switch.

La numeración es tentativa. Sigue vigente la decisión del 16/12 de esperar
que phaseone integre el PR #21 en main. Mientras tanto se puede auditar el
código y estudiar las pasadas actuales. Los pasos de adaptación dependen de
que esa integración ocurra o de que el usuario cambie la decisión.

| Bloque propuesto | Trabajo | Qué comprobar |
|---|---|---|
| b183 | Auditar el PR #21 y el armado actual en `draw/drivers.rs` y `shader/batch.rs`. | Mapear la extracción de escena frente a `NV_NATIVE_DRAW`, los hooks, el orden de pasadas, las copias y las dependencias de wgpu-dk. Identificar trabajo compartible y estimar el ahorro por cuadro. |
| b184 | Evaluar extracción nativa de escena detrás de un interruptor. | Comparar comandos y datos de la escena con la ruta actual y conservar una salida segura si faltan recursos. |
| b185 | Evaluar preparar geometrías y materiales en el hilo de render. | Medir costo de copias, espera, sincronización, latencia y trabajo eliminado del principal. Revisar interiores y transiciones. |
| b186 | Revisar culling y reparto entre los tres núcleos. | Comparar tiempos de cada hilo, esperas y estabilidad con los intentos anteriores. |
| b187 | Revisar memoria, copias y llamadas emuladas que sigan siendo costosas. | Priorizar por ms recuperables según un perfil actualizado. |
| b188 | Revisar avances estables de phaseone, con seguimiento continuo. | Integrar main completo según las reglas y comprobar si ya contiene los arreglos del #70. |

Sin consola se puede revisar código, validar equivalencia y compilar en CI.
La decisión de activar un cambio depende de capturas y ABBA en hardware,
con calentamiento, relojes de fábrica y diagnósticos desactivados.

## Diagnóstico inicial de b173 a b175 · Codex · 19/12/2026

En la partida del usuario con b173, 183 de 311 tirones registraron al hilo 13
(`00c42da0`) en `ov_read` al muestrear quién tenía el bloqueo global. En cuatro
de seis ventanas con un máximo HID a Present de al menos 500 ms, el cuadro anterior
(1506, 4339, 6741 o 7663) acumuló entre 451 y 736 ms esperando ese bloqueo.
El bloqueo cambió de manos cientos de veces. La muestra no atribuye toda la espera
al audio. El pico de 1025 ms en HELIOS One (1222) sigue sin explicación.

1. Comparar b174 con la referencia b173 en la misma ruta, separando juego, menú y
   cargas. Repetir la transición por puerta sin capturas durante la medición.
2. En b175 se instrumentó `crates/engine-platform/src/vorbisfile.rs`. Distinguir
   decodificación directa por límite de cuatro trabajadores, caché, fin de flujo y
   espera de datos. Contar llamadas y tiempo por camino sin escribir por lectura.
   La b171 ya suelta el bloqueo en la espera de datos. Falta medir si se alcanza
   el límite y cuánto influye la competencia por volver a tomar el bloqueo.
3. Cruzar los resultados con `[pad173]` y `tirones.txt` antes de cambiar la
   sincronización. Mantener la meta de 30 FPS y comparar también los tirones.

Fuente local de Codex en `~/fnv/medidas/b173/partida0132/`, archivos
`cruzar.py`, `cruces.txt`, `latido.txt` y `tirones.txt`.

### Lectura de [ogg175]

Cada par indica cantidad y microsegundos acumulados por todos los hilos desde el
último latido. Las lecturas terminadas se separan en directo, limite (cuatro
trabajadores), sin_hilo (falló el arranque), cache, worker y fin (evento final o
error y lecturas posteriores). Se mide desde el último intento hasta copiar el PCM.
Las esperas se cuentan aparte por intento. espera incluye la consulta sin datos y la
espera del lote. retorno mide desde que hay datos hasta volver del helper del motor,
incluida la recuperación del bloqueo cuando se soltó. Es una cota superior.
Cruzar cada línea con el main de [pad173] anterior y el intervalo de tirones.txt.
Los totales concurrentes pueden superponerse. No sumarlos como tiempo del principal.

Meta: **30 FPS estables en la escena fija, a relojes de fábrica** (sin OC ni LSFG). Hay que llegar
a 33 ms por frame en **cada** hilo que esté en el camino del frame.

## Estado al 16/12 (rama `switch-b63`, bloques 63–78)

**Sesión 6b (16/12, bloques 70–86, ABBA):** quieto 66/78f/86 = 10,9 FPS (~92 ms): los bloques 79–85 no se
notan; prioridades 2b/2c sin efecto. Andando (`NVSW_RECORRIDO`): 12,7 / 13,0 FPS. Qué hacer cuando phaseone
termine el port a Rust y por qué los 30 FPS pasan por repartir núcleos: `PLAN-DESPUES-DE-PHASEONE.md`.

**Meta: 30 FPS estables sin OC (decisión del usuario, 16/12; no se baja a 20).** Lo medido marca lo que
falta: la lógica sola (backend nulo, bloque 2) corre a ~11,4 FPS en la escena fija y, aunque el dibujo saliera
entero del principal, la lógica sola da un techo de ~20 FPS. Para 30 hay que bajar también la lógica (lo que
traiga phaseone y funciones reescritas), además del dibujo. ~20 FPS es sólo un hito en el camino, no la meta;
OC y LSFG siguen siendo el último recurso.

**Medición nueva (recorrido).** La escena fija con viento no representa el juego (lo marcó el usuario): las
partículas del viento la hunden. Desde el 66 se mide con `RECORRIDO=1` (`scripts/medir.sh`: adelante 3 s, atrás
3 s y giro, durante los 180 s). Referencia en movimiento: **~16–17 FPS** (base 66: 15,9 / 16,9). Ruido de
±1–2 FPS entre corridas (300–430 dibujos según hacia dónde mira): hacen falta 4+ corridas para decidir ±1 FPS.

| Prueba (recorrido, dos corridas) | FPS | Lectura |
|---|---|---|
| Base 66 | 15,9 / 16,9 | referencia |
| Ini recortado A (`uGridsToLoad=3`, búfer 16) | 15,6 / 18,3 | no concluyente |
| `NV_WAIT_SPIN_US=50` (`wait_spin`, `available_parallelism`=1 en Horizon) | 13,6 / 17,4 | descartado |
| Solapamiento 67 (hilo de dibujo, camino 1) | 15,3 / 17,1 | igual a la base |

**Camino 1 (fase B: dibujo entero en el ayudante) — en pausa.** Bloques 63–67: el solapamiento es estable
(sin caídas desde el 66, estiramiento de imagen arreglado), pero tiene **parpadeo de luz** (el 67 lo redujo,
no lo sacó: ráfaga `parpadeo67`) y no supera a la base. El usuario decidió (16/12) dejarlo: los hilos los van a
resolver las próximas actualizaciones de nv-rs. El parpadeo se arregla después.

**Foco actual: el costo por dibujo en el principal, sin consola.**

- Escena fija: ~940 dibujos por frame, ~92 ms. El principal calcula el 96 % del tiempo (esperas ~3–7 %, casi todo
  el ritmo del GPU en `present`).
- **`NV_DRAW_ITEMS=1` (registros de dibujo): cerrado, no gana (revisado el 16/12 sin consola).** En las ventanas de
  la escena (≥900 dibujos, 18 por corrida) da **92,7 ms contra 92,0** de la base. El «+10 ms fijos / −10 µs por
  dibujo» del ajuste lineal salía de sólo 3 ventanas de 387–600 dibujos (la transición a la cámara automática), no
  de la escena. Y los «72 µs del camino común» del informe de `keep.rs` son la muestra `plain` (1 de cada N
  dibujos repetibles corrida sin repetir), con la caché fría: los dibujos en descanso, que también corren sin
  repetir, dan 31–38 µs. Repetir a 48 µs no le gana al camino común en caliente. No hace falta el perfil con
  registros que estaba pendiente.
- 68: SipHash fuera de tres mapas calientes (~0,5–0,8 %). Lo demás suelto ya es <1 % por función
  (`PLAN-CPU.md`).
- **Regla del usuario (16/12): ninguna mejora de FPS se descarta por chica.** Las de 0,5–2 % se hacen con
  interruptor y se miden en ABBA; sólo una medición que no gana o empeora las descarta.
- **78: prioridad de los hilos de dibujo (`NVSW_PRIORIDADES`), sin medir.** En Horizon sólo 0x3b se reparte por
  turnos; los hilos nuevos nacen en 0x3b, así que `nv-render`, `nv-wgpu-finish 0` y `nv-wgpu-submit` compiten
  con los del juego y el principal espera al render ~3 ms por frame. Con la variable (p. ej.
  `nv-render=2c,nv-wgpu-submit=2c`) cada hilo se la pone al arrancar; `log.txt` dice la del principal y cada
  cambio. Antecedente: masseffect subió su render a 0x2B (+1,8 FPS). En `sesion-6b.sh`: prio-2c y prio-2b en
  ABBA contra prio-base y una con recorrido. Mirar frames >50 ms y el audio con 0x2b.

**Lo que sigue sin consola:** reescrituras chicas del principal con el perfil a nivel de instrucción (79–83 hechas,
`PLAN-CPU.md`) y la lista de candidatos a nativo. phaseone (PR #21, render nativo) sigue en borrador: se revisa cada
tanto y se trae cuando esté en su main (`prs-phaseone` en `AGENTS.md`).

**Con la consola:** `scripts/sesion-6b.sh` con el NRO del 83 (`~/fnv/nro/b83`, incluye 76–83): 29 corridas, ~2,5 h,
deciden qué queda encendido de 70–78 y miden 79–83 juntos (ABBA 78/83/83/78).

## Dónde estamos (15/12, histórico)

Bloque 40, escena fija, 1280×720: **10,9 FPS, 92 ms por frame**, 940 draws. El principal está
ocupado ~94 % del tiempo. Los demás hilos del juego casi no trabajan: IA 2,5 %, render 4 %, audio 4 %.

El frame del principal, aproximado (perfiles inclusivos del 23, 32 y 37):

| Parte | % | ms |
|---|---|---|
| Armado del dibujo (`world_pass` y la cola: refracción, primera persona, `00875110`, interfaz) | ~36 | ~33 |
| Culling (`BSCullingProcess`, el recorrido de la escena) | ~28 | ~26 |
| Lógica (scripts, IA, física, escena, `run_main`) | ~36 | ~33 |

Cada draw cuesta ~48 µs en total. El perfil es plano: ninguna función pasa del 2 %.

## Lo que ya se probó y no sirve (no repetir)

| Prueba | Resultado |
|---|---|
| Hilo de dibujo tal como está | 7,4 → 8,0 FPS. El ayudante tarda 62 ms y el principal lo espera en `00b63a90` todos los frames |
| `NV_PAR_RENDER`, culling en paralelo (1 o 2 ayudantes) | 9,4–10,7 |
| `bMTRendering=1` (la segunda pasada de culling de la 360) | igual (bloque 7) |
| `NV_PAR_BONES`, `NV_PAR_TASKS`, `NVSW_NUCLEOS=12` | 9,5–10,9 |
| `NV_DRAW_ITEMS` (repetir draws quietos) | peor (bloque 11) |
| INI: hilos de Xbox (`bUseThreadedAI`, partículas, sangre), `bMultiThreadAudio` | 10,6–11,0 |
| INI liviano (refracción, sombra de copas, sombras de actores) | 10,9: en la escena no cuestan |
| PGO, LTO thin, orden de funciones, lectura sin tabla | 0 |
| `opt-level=s` en crates fríos, tabla fuera de línea (bloques 36–37) | +0,8 FPS en total |
| Saltear la espera de `00b63a90` | 8,4 y un pánico |
| Ayudante de dibujo en un núcleo propio (`NVSW_NUCLEO_DIBUJO=1 NVSW_NUCLEOS=2`, bloque 65) | 7,2 / 6,9 |
| `NV_RENDER_THREAD_FRAMES=2` (bloques 15 y 18) | igual: la espera en `present` es el GPU, no la cola |
| `NV_WAIT_SPIN_US=50` (recorrido, bloque 66) | 13,6 / 17,4 contra 15,9 / 16,9 |
| `NV_DRAW_ITEMS=1` sobre la base nueva (61, 62) | 10,9 / 10,4: −16 % por dibujo, +10 ms fijos (sin resolver) |

**Conclusión:** los ajustes sueltos ya no dan más. Hay que sacar el dibujo del principal y
solaparlo con la lógica.

## Cómo lo resolvieron otros

- **Ports de 360 (NoXblivion 25–34 FPS en Switch 1, Katamari)**: el motor de 360 ya tiene un hilo
  de envío de dibujo que corre un frame detrás de la lógica.
- **OpenMW/OSG** (modo `DrawThreadPerContext`) dibuja el frame N mientras el principal corre la
  lógica de N+1. Lo difícil es marcar o copiar lo que la lógica cambia mientras se dibuja.
- **Bethesda** desde Skyrim tiene los datos de render por duplicado.
- **Wine CSMT**, el modo de cola de materiales de Source (`mat_queue_mode 2`) y Mesa sólo sacan la
  capa de la API. Eso ya lo tenemos (el hilo de render) y no alcanza.

Nuestro camino es el de OSG y la 360: **un pipeline de 2 etapas, y después de 3**.

## Objetivo de arquitectura

```
núcleo 0 (principal):  lógica N+1 ─────────── culling N+1 │ lógica N+2 ...
núcleo 1 (ayudante):   dibujo N  (mundo + cola) ──────────│ dibujo N+1 ...
núcleo 2 (fase C):     culling N+1 mientras el principal hace la lógica N+2
```

Techo de cada etapa: el FPS es 1000 / max(ms de cada hilo).

---

## Fase E0, primero: la traba de la carga

Hay un bloqueo latente entre el principal y los hilos de carga. Ya apareció en los bloques 4
(`bMultiThreadAudio`), 30 y 40 (`NV_STAGE_TIME`): el principal espera la sección crítica
`011d5a9c` (cargador de modelos), su dueño (el hilo 13) espera el spinlock `20788460`, y el dueño
de ese (el hilo 14) espera `011c5cf0`, que tiene el principal.

Cualquier cambio de tiempos lo destapa, y el desfase de la fase B cambia todos los tiempos. Por
eso va antes:

- usar `NV_STAGE_TIME=1` como reproductor (2 de 2);
- identificar los tres candados en el código traducido;
- encontrar el orden de toma que viola el ciclo. Es una carrera del juego original o del port.

**Salida:** 3 cargas seguidas con `NV_STAGE_TIME=1` sin trabarse. De paso queda la herramienta de
medición por pasos funcionando.

## Fase A: abaratar el trabajo del ayudante (62 → ≤40 ms)

Hoy el ayudante gasta ~27 % en costo propio, que el principal no tiene. Sin esto el solapamiento no
compensa.

| # | Cambio | Ahorro esperado | Cómo |
|---|---|---|---|
| A1 | **Dibujo nativo en el ayudante** | −15 % del ayudante (~9 ms) | Hoy `native_draw` se apaga con el hilo de dibujo (`resources_on`, `section_pass`) porque sólo el principal abre secciones. El ayudante abre su propia sección de grabación. Sus paquetes entran al stream en el punto de unión, en orden y antes de lo que el principal emita después. Los recursos nativos (shaders, búferes) se crean igual que hoy. |
| A2 | **Paquete por tabla directa** | −8 % (~5 ms) | `OwnView::find` hace un hash y una cadena por lectura. Al cortar se arma una tabla directa de rangos por página, y se reusa la del frame anterior si no cambió. |
| A3 | **Menos copias y `malloc`** | −3–4 % | Búferes del corte reusados entre frames (sin `Vec` nuevos) y `memcpy` en bloques. |
| ✓ | Ventana alta sin tabla (bloque 39) | −4 % | Hecho: 68 → 62 ms. |

**Criterio de salida:** el trabajo medio en `draw.txt` ≤40 ms y el hilo de dibujo ≥ al principal
solo (≥10,9 FPS). **Si A1 no baja ≥6 ms, se revisa antes de seguir.**

## Fase B: un frame de desfase (el salto grande)

1. **El trabajo del ayudante pasa a ser todo el dibujo 3D del frame N**: mundo, cuenta de refracción
   (`00b63a90`), normales (`00874920`), primera persona (`00874c10`/`00874b50`) y el resto
   (`00875110`). La interfaz (`00875fd0`) queda en el principal al principio, porque lee el estado de
   los menús.
2. **La unión pasa al comienzo del culling del frame N+1** (antes de `00873200`), que es donde se
   vuelven a llenar los acumuladores. Entre el corte y la unión, el principal corre la interfaz de
   N y la lógica de N+1.
3. **El paquete cubre lo que la lógica de N+1 escribe y el dibujo de N lee**:
   - transformaciones de mundo;
   - propiedades de shader y materiales;
   - matrices de huesos y geometría dinámica (partículas, piel);
   - luces;
   - el estado de la cámara.

   Se arma así: el corte copia lo que cada objeto acumulado tiene de dibujo. Para eso se extiende
   la copia de estado propio que ya existe y se mide cuánto pesa.
4. **Liberaciones diferidas:** un objeto que la lógica de N+1 suelta mientras N lo dibuja va a una
   cuarentena hasta la unión. Se engancha `NiRefObject::DeleteThis` y el `free` del heap del juego.
5. **Comprobación:** `NV_DRAW_THREAD_CHECK` compara lo dibujado contra el camino de un solo hilo.
   Además, capturas de la escena fija y del Pip-Boy, menús y carga, para buscar parpadeos.

Se hace en pasos chicos: primero sólo la refracción y la primera persona al ayudante (unión en
`00875110`), después la unión al próximo frame.

**Esperado:** principal = lógica + culling + interfaz ≈ 33 + 26 + ~3 = **~60 ms → ~16–17 FPS**, y el
ayudante ≈40 ms, así que no limita.
**Criterio de salida:** ≥15 FPS y 20 minutos sin cuelgues ni objetos rotos.

### Resultado de los prototipos (bloques 42–43)

- Fase E0 cerrada (bloque 41): la traba de la carga se arregló.
- Mover la cola al ayudante sin ampliar el paquete no sirve:
  - con la cola entera, la carga se traba (el ayudante se queda con una sección crítica);
  - con sólo la parte 3D, el principal sigue de largo hasta la interfaz y el ayudante lee el estado
    de render del renderer (`+0x8b8`) ya cambiado (nulo).
- Paso siguiente de B: **medir la cobertura**. Hay que anotar qué lee el ayudante fuera de las
  copias del paquete (direcciones y funciones) mientras el principal corre la interfaz. Con esa
  lista se amplía el corte, y se repite hasta que la interfaz pueda correr en paralelo. Después,
  lo mismo con la lógica del frame siguiente.

## Fase C: el culling fuera del principal (pipeline de 3)

- El culling de N+1 corre en el núcleo 2 mientras el principal ya hace la lógica de N+2. La
  latencia sube a 2 frames (66 ms a 30 FPS), aceptable.
- El culling lee posiciones y escribe los acumuladores. Necesita la foto de la lógica de N+1, la
  misma que la fase B. Los acumuladores van en juego doble: uno se llena mientras el otro se dibuja.
- Alternativa más barata, si la foto sale cara: que el culling en paralelo (`NV_PAR_RENDER`) pague
  la pena. Hoy pierde por el reparto, y con el principal libre de dibujo hay que medirlo de nuevo.

**Esperado:** principal ≈ lógica 33 ms → **~25–28 FPS**, núcleo 2 ≈26 ms, ayudante ≈40 ms. El
ayudante pasa a ser el límite: hay que bajarlo a ≤33 ms (fase D).

## Fase D: lo que queda, función por función (de 25 a 30)

Con perfil por hilo en cada uno de los tres:

- **Principal (lógica):**
  - el despacho `typed` y `Engine::call` (~3–5 %);
  - `Store::load`;
  - la emulación x87 de los tests de planos;
  - los picos del candado del kernel (112 de 900 frames, hasta 0,56 s: son los tirones), buscando al
    dueño y achicando la sección.
- **Ayudante (dibujo):**
  - costo por draw: estados de render, `set_constants_one_pass`, texturas;
  - el filtro de repetidos;
  - reunir draws por material.
- **Núcleo 2 (culling):** `NiBound::WhichSide` y el recorrido sin marcos de pila, como `hook_cull` de
  fnvOunce.

**Criterio:** los tres hilos ≤33 ms en la escena fija → **30 FPS**.

## En paralelo

- Traer del port a Android los arreglos de cuelgue (`a5a24765`, `4f67b9e2`, `9f6c8bd2`) si aparecen.
- CI: el runner a veces se queda sin memoria (bloques 34, 38, 40). Si se repite, más swap; **no
  tocar `-j`**.

## Hitos

| Fase | FPS esperado | Riesgo |
|---|---|---|
| E0 | 10,9 (estabilidad) | medio: carrera difícil de reproducir sin el aid |
| A | ~11 (12 con el hilo de dibujo) | bajo |
| B | 15–17 | **alto**: cubrir todo lo que la lógica cambia y liberaciones diferidas |
| C | 22–28 | medio: acumuladores dobles |
| D | 30 | medio: es trabajo largo de reescritura, función por función |

Si después de B el principal no baja de ~60 ms, se replantea antes de C. Si los 30 no se alcanzan
a relojes de fábrica, el último recurso es OC de CPU (1785 MHz da ~+75 %) y no LSFG.

## Cómo se mide cada paso

- `medir.sh` ×2 en la escena fija (mediana de FPS, peor frame, rango).
- `draw.txt`: el trabajo del ayudante y las esperas del principal en cada unión.
- El perfilador por hilo (`PERFIL=1`, `hilos.py`, `top.py`). `NV_STAGE_TIME`, cuando E0 esté hecha.
- La consola sólo se usa con la pantalla de HOME libre.

## Candidato: el render nativo del PR #21 de phaseone (16/12)

Abierto como borrador (5omeOtherGuy). Sus tres commits de CPU ya están en la rama (157beb713, 24c0e5232,
7cb6280c3). Lo que falta es `NV_NATIVE_RENDERER=1`: `engine-typed/src/draw/extract.rs` reemplaza en el hilo
principal el armado por dibujo de Gamebryo (`set_world_view_constants`, luces, constantes de shader, setters de
`NiDX9RenderState`, `Chunk::push`) por una escena SoA por frame (`Cmd::NativeScene`). El hilo de render la prepara,
recorta en CPU y dibuja con `Device::execute_draw` (`d3d9-wgpu/src/device/native_scene.rs`); el nivel bindless de
`native_tier.rs` es aparte y opcional. En PC: Doc Mitchell 11,43 → 5,25 ms, Goodsprings 16,84 → 11,13. Aquí el costo
por dibujo del principal es ~62 µs × ~940 (≈58 de los 92 ms): es el mayor candidato. Riesgos: el PR mismo informa más
tirones en interiores y transiciones; se apaga solo si una fila de arreglos engancha el camino de dibujo; conflicto
en `d3d9-wgpu/src/lib.rs`; no probado contra `NV_NATIVE_DRAW`. **Decisión del usuario (16/12): no
se porta.** phaseone está armando el nv-rs que va a resolver buena parte de esto; se sigue su progreso y se trae
cuando esté en su main.

## b175 frente a b174 (19/12)

Medir el efecto conjunto de las conversiones nativas de phaseone. Mantener el mismo
entorno y los relojes de fábrica. Calentar la caché de cada versión antes de comparar.
En Goodsprings usar b174, b175, b175, b174 con 30 s quietos por corrida antes de la
cámara automática. Capturar fuera de la ventana. Registrar mediana de FPS, ms de lógica,
peor frame y dibujos para detectar diferencias de escena. Repetir en movimiento por
separado y comprobar animaciones y colisiones. Si el cambio queda dentro del ruido
de sesión (2–4 %), perfilar el principal antes de elegir otra rutina para pasar a Rust.

### Resultado ABBA del 19/12 · Goodsprings exterior

Misma escena, primera persona, 941 dibujos por cuadro. Cada fila resume cuatro
bloques completos de perf.txt de 120 cuadros, sin capturas durante esos 480 cuadros.
FPS y lógica son medianas de los cuatro promedios. El peor cuadro es el máximo.

| Orden | Versión | Cuadros de perf | FPS | Lógica (ms) | Peor (ms) |
|---|---|---|---:|---:|---:|
| A1 | b174 | 1325–1804 | 11,80 | 84,65 | 231,8 |
| B1 | b175 | 2045–2524 | 12,00 | 83,55 | 128,6 |
| B2 | b175 | 2045–2524 | 12,55 | 79,70 | 127,1 |
| A2 | b174 | 2045–2524 | 11,75 | 85,25 | 129,2 |

La media de las medianas subió unos 0,5 FPS (+4,2 %). B1 y B2 difieren en
0,55 FPS. No atribuir una ganancia estable a Havok. El cambio incluye también
Core, Gamebryo y la instrumentación. No se cambiaron los relojes, pero el límite
de log.txt impidió verificar las frecuencias. A1 tardó 127,7 s hasta el primer
frame del menú y las demás alrededor de 46 s. La carga se excluyó del cálculo.

En las dos sesiones completas de b175 hubo 30.097 lecturas desde trabajadores,
2.041 desde caché, 107 finales y ninguna directa por límite o por falta de hilo.
Los 365 intentos con espera sumaron 13,10 s entre hilos y 3,035 ms de retorno.
El cruce de los 50 latidos con tirones.txt dio seis tirones de menú y dos del
primer cuadro tras cargar. Ninguno mencionó ov_read. Sin giros en estas corridas
no se midió HID a Present. Repetir con voces en combate, giro y transición por
puerta antes de tocar la sincronización. Sigue pendiente el perfil en movimiento.

Evidencia local en `target/medidas/b175/` (a1, b1, b2, a2, resumen.py y cruce.py).
En B1 y B2 el cruce usa el tiempo de cada tirón y el final de ventana de pad173.

### b175 en combate y al cambiar de celda (19/12)

Mando virtual de sys-agent y guardados redirigidos a b175-prueba. Se cargó
Save1_Exterior con un comando, se equipó una pistola de 9 mm y se crearon
Powder Gangers y necrófagos en Goodsprings. El combate es artificial y las
capturas pueden alterar los tiempos. El modo invulnerable se usó para sobrevivir
en las corridas largas. El recuento de balas se hizo con ese modo apagado.

- **Giro en combate** (combate, main 2165). De los 1209 ms de HID a retorno de
  Present, 1146 pasaron antes de consultar el mando, 46 hasta enviar el cuadro
  y 17 hasta volver de Present. El mismo cuadro duró 1202,1 ms y esperó
  1127,4 ms por el bloqueo global. El muestreo encontró al hilo 9 en DirectShow
  +0x30. El bloqueo cambió de manos cuatro veces. No mide latencia de pantalla.
- **Puerta real** (campo). Se llegó a Solar Collection Tower con coc y se colocó
  al personaje frente al ascensor. El primer B dejó al jugador en la torre.
  El segundo activó la puerta a HELIOS One Observation Level. Sin capturas
  durante el cruce. El primer cuadro tras cargar (10086) duró 3466,1 ms y
  acumuló 3199,6 ms de espera por el bloqueo global. El muestreo también encontró
  DirectShow +0x30. En 10087 el giro tardó 2188 ms (2061/39/88). En la torre
  antes de la transición el máximo de giro de los cuadros 4200–9300 fue 102 ms,
  y en destino entre 10158 y 11100 fue 88 ms.
- **Sesiones completas**. En campo, 40 de 91 tirones mencionan ov_read. En combate,
  21 de 41. En ambas hubo un punto a partir del cual se dejó de leer desde
  trabajadores y se pasó a decodificar dentro de ov_read. En campo, el primer
  latido con sin_hilo terminó en main 1685. En combate, en 1459. El contador
  sin_hilo suma lecturas de archivos que fallaron al crear su hilo, no intentos
  de crear hilos. Ninguna de esas sesiones registró lecturas por el límite de
  cuatro trabajadores. En combate quedaban 1145 MiB de heap libre en main 1609.
- **Relojes**. En juego se registraron 1020 MHz de CPU y 460,8 MHz de GPU.
  La preparación de la partida usó el modo de carga del port.

#### Propuesta para b176

Registrar el error del sistema al crear los hilos de Vorbis y MP3, con recuento
de intentos y fallos por decodificador. Revisar el ciclo de vida de los recursos
de los hilos en Horizon. En vorbisfile.rs se suelta el JoinHandle tras el arranque.
En dshow.rs, si falla el arranque, Render llama directamente a decode_stream.
Medir ese camino antes de elegir un cambio de sincronización o un grupo fijo de
trabajadores. La muestra de DirectShow no identifica por sí sola el método ni
atribuye todo el tiempo de espera a una única llamada. Repetir con enemigos y
ascensor. Comparar frecuencia de tirones, tiempo de espera y giro hasta Present.

### b176 · resultado del cierre de hilos en consola (19/12)

Pruebas de estabilidad con la misma secuencia de mandos y enemigos en Goodsprings.
Cada sesión de combate duró unos 308 s desde el arranque. Los tirones abarcan
la sesión entera, incluida la carga. HID a Present mide el peor giro observado.
El número de lecturas sin_hilo cuenta llamadas, no hilos.

| Sesión | Tirones | Mencionan ov_read | Mencionan DirectShow | Lecturas sin_hilo | Peor giro |
|---|---:|---:|---:|---:|---:|
| b175 combate | 41 | 21 | 3 | 16.654 | 1209 ms |
| b176 combate | 17 | 0 | 0 | 0 | 252 ms |
| b176 combate2 | 12 | 0 | 0 | 0 | 185 ms |

En las dos corridas de b176 se registraron 144 y 168 entradas de hilo del
bloque 64. El límite anterior rondaba 95. Los picos de 1,16–1,30 s de DirectShow
no reaparecieron en esas dos sesiones. El número de dibujos difiere según la
acción de los enemigos y la orientación. No inferir una ganancia de FPS.

**Ascensor.** La corrida campo de b176 no llegó a cruzar. En ascensor se activó
la puerta antes de girar y se confirmó HELIOS One Observation Level tanto en
la captura como en tirones.txt. En el primer cuadro tras cargar, la espera por el
bloqueo global pasó de 3199,6 a 10,8 ms y la duración de 3466,1 a 178,9 ms.
El giro más lento durante el cruce pasó de 2188 a 1338 ms. Un cruce por versión.
El cuadro de autoguardado sigue siendo lento, 954,9 ms en b175 y 1018,4 ms en
b176 (4414). De estos últimos, 81,7 ms fueron lecturas en el principal.
No atribuir el resto a la SD sin medir la serialización y el trabajo del motor.
Mantener los guardados activos y redirigir NV_SAVE_OUT en las pruebas.

Registros y capturas locales en target/medidas/b176. El autoguardado y el costo
sostenido por cuadro requieren mediciones distintas.

### Perfil del hilo principal en movimiento · b176

Recorrido del bloque 76 con NVSW_RECORRIDO=180, NVSW_PERFIL_HOST=1,
NVSW_PERFIL_HILO=5 y NVSW_PERFIL_COMPLETO=4,5,6. Tres cortes a los 100, 160 y
220 segundos del perfilador. C menos A da 44.602 muestras propias del hilo 5 en
120 segundos, sin capturas intermedias. CPU 1020 MHz y GPU 460,8 MHz en juego.
El perfilador puede alterar los tiempos. Usar corridas sin perfilador para los FPS.

| Símbolo o módulo del hilo principal | Muestras propias | Porcentaje |
|---|---:|---:|
| engine_typed::shader | 7624 | 17,09 % |
| engine_core::engine | 5318 | 11,92 % |
| engine_typed::draw | 3623 | 8,12 % |
| engine_typed::dispatch | 2507 | 5,62 % |
| engine_typed::render | 2458 | 5,51 % |
| engine_typed::culling | 2355 | 5,28 % |
| engine_platform::dsound | 663 | 1,49 % |

La tabla usa el prefijo del símbolo del PC y no suma los descendientes. El hilo 6
de render tenía __syscall_cond_wait en cerca del 79 % de las muestras de pila.
En el principal los mayores costos propios por función identificada fueron vcall
(1,61 %), call (1,41 %), cursors_at (1,25 %) y compose_registers (1,17 %).
El 4,05 % de las muestras propias quedó sin símbolo. El archivo de pilas inclusivas
trunca las direcciones menos frecuentes. No sumar los porcentajes inclusivos.

**Candidato b177**. Medir el camino de preparación por dibujo en
engine-typed/src/shader/batch.rs, en particular render_standard y
standard_set_up_and_draw. Revisar las lecturas de geometría y las llamadas de
estado repetidas sin suponer que la geometría se conserva al volver de una
llamada virtual. Mantener los hooks y validar equivalencia antes del ABBA.
El cambio de audio resolvió los fallos observados de creación de trabajadores,
pero el costo sostenido del hilo principal sigue lejos de 33,3 ms.

Archivos locales en target/medidas/b176/perfil. Ejecutar analizar.py desde allí
con nvhost.elf apuntando al ELF de b176. Tras el recorrido se verificó el entorno
original, el juego cerrado y el mando virtual desconectado.

### b177 · protocolo

Comparar b176 y b177 en Goodsprings con la misma configuración. Ventanas de
480 cuadros con 941 dibujos en la escena fija, sin capturas intermedias y con
la cámara en primera persona. Repetir caminando con NVSW_RECORRIDO y separar
menú, carga y mundo. Revisar color, geometría, hilos descartados y tirones.
El efecto medido corresponde a la integración completa. La preparación de
render_standard sigue como candidata si no hay mejora fuera del ruido.

### Resultado b177 en consola, 19/12

Mediana de FPS y de lógica en ms por pasada. CPU 1020 MHz, GPU 460,8 MHz
y memoria 1331,2 MHz en las ocho lecturas del mundo. Se bajó el brillo durante
el control final. Datos locales en target/medidas/b177.

| Versión | Fija FPS | Fija ms | Recorrido FPS | Recorrido ms |
|---|---:|---:|---:|---:|
| b176 A1 | 11,95 | 83,75 | 14,2 | 70,40 |
| b177 B1 | 11,50 | 86,75 | 13,7 | 73,15 |
| b177 B2 | 11,45 | 87,30 | 13,8 | 72,45 |
| b176 A2 | 12,00 | 83,35 | 14,3 | 69,90 |

Promediando las dos medianas por versión, b177 pierde 4,2 % con 941
dibujos por cuadro y 3,5 % caminando. El recorrido es menos comparable
(671 a 700 dibujos de mediana). Peor cuadro caminando de B1/B2 de
135,8/121,3 ms frente a 213 ms en A2. Dos repeticiones no bastan para
atribuir una mejora de tirones. Sin errores ni falta de cupo en hilos176
al cierre y sin_hilo=0 en los 231 registros de audio.

Mantener b176 como control. Perfilar la preparación de render_standard
en ambas bases antes de cambiar código. La medición no aísla qué cambio
de la integración aumentó el tiempo de lógica.

### b178 · revisión de render_standard

Una pasada fija instrumentada por base, últimas ocho ventanas de cinco
segundos. Repetir con python3 switch/scripts/fases_dibujo.py y las rutas
de los dos NVSW_SETUP_LOG. Archivos locales en target/medidas/b178.

| Mediana µs por dibujo estándar | b176 | b177 |
|---|---:|---:|
| Constantes | 15,38 | 15,77 |
| Texturas | 7,05 | 7,06 |
| Pasadas especiales | 6,39 | 6,81 |
| Streams | 3,55 | 3,52 |
| Dibujo inmediato | 3,19 | 3,24 |

render_standard y standard_set_up_and_draw no cambiaron entre bases.
La etiqueta 00b7dab0 agrega todas las rutas del slot 0x7c, aunque el
desglose interno sólo mide geometry_constants_with. No atribuirle la
diferencia a la matriz ni al despacho sin separar los destinos. Los tiempos
incluyen instrumentación y no sustituyen el ABBA sin contadores.
b178 agrupa por dirección usando los mismos ticks del total de constantes.
Conservar la lectura posterior a texturas porque esa llamada puede modificar
la tabla. No comparar ticks crudos entre ventanas de distinta cantidad de dibujos.

Resultado b178 (972050d1e). Últimas ocho ventanas fijas, CPU 1020 MHz,
GPU 460,8 MHz. Sumar los ticks de cada destino y dividir por el total
del slot. Reproducir desde target/medidas/b178 con
`python3 targets.py fasesb178/fasesb178.txt`.

| Destino | Llamadas | % llamadas | % ticks del slot |
|---|---:|---:|---:|
| 00bbef90 Lighting 3.0 | 134399 | 49,67 | 53,48 |
| 00b7dab0 Shadow Light | 83488 | 30,85 | 33,46 |
| 00b89d80 | 22454 | 8,30 | 6,86 |
| Otros cuatro | 30242 | 11,18 | 6,20 |

Diferencia absoluta media por canal RGB de la captura final frente a
b176 inferior a 1 sobre 255. Sin errores de cierre ni falta de cupo.
b178 sólo mide. La SD volvió a b176 con lectura y hash comprobado.

Candidato b179. En shader_geometry_setups probar typed_call! con
crate::draw::FAMILY para 0x00bb_ef90 y draw::lighting30::setup_constants
(shader, state). La entrada existe en draw/mod.rs. Conservar la consulta
del destino después de GEOMETRY_A, el control typed_direct y la llamada
por dirección si hay hook. Mantener vcall para los demás destinos.
Los 504,9 ticks por llamada incluyen todo el trabajo de la función.
Sólo una fracción corresponde al despacho. Comparar contra la misma
base sin diagnóstico activo y contra b176 antes de cambiar la instalada.

### b179 · despacho directo de constantes Lighting 3.0

Mismo NRO dc6e784ba con NVSW_LIGHTING30_DIRECT en 0/1/1/0, confirmado
en log.txt. La ruta se comparte con la primera partición de render_skinned.
typed_call! comprueba la familia draw y los reemplazos antes de entrar
directamente. No se ensayó un hook personalizado. El cambio de opción
no mide por separado cuánto tiempo se pasó en el despacho.

Un recorrido previo de calentamiento excluido. Ventanas fijas de 480 cuadros,
941 dibujos por cuadro. Recorrido interno de 78 s en lanzamientos separados,
674–698 dibujos de mediana. Se descartó un intento B2 en HOME y se repitió.
CPU 1020, GPU 460,8 y memoria 1331,2 MHz. Sin NV_SETUP_TIME.

| Orden | Fija FPS | Lógica ms | Peor ms | Recorrido FPS | Lógica ms | Peor ms |
|---|---:|---:|---:|---:|---:|---:|
| A1 | 11,65 | 85,75 | 130,8 | 13,90 | 72,00 | 131,0 |
| B1 | 11,85 | 84,45 | 131,3 | 13,85 | 72,15 | 143,5 |
| B2 | 11,65 | 85,80 | 322,7 | 14,05 | 71,25 | 184,7 |
| A2 | 11,65 | 85,85 | 167,9 | 14,05 | 71,20 | 146,8 |

Promedio de medianas B frente a A de +0,86 % fijo y −0,18 % caminando.
El pico de B2 no se repitió. Sin errores de cierre ni falta de cupo y
226 registros sin_hilo=0. Diferencia absoluta media de cada canal RGB en
capturas fijas frente a A1 inferior a 1/255. Las capturas de recorrido
terminaron en posiciones distintas. No hay mejora fuera del ruido del 2–4 %.

Conservar b176. Para b180 medir por separado luces, matrices y mapas
en draw/lighting30.rs, constants_with. El desglose anterior de b178
sólo cubría Shadow Light en detalle. Buscar trabajo repetido antes de
cambiar otro despacho.

### b180 · desglose de Lighting 3.0

Diagnóstico del 19/12 con NV_SETUP_TIME=1 y NVSW_LIGHTING30_DIRECT=0.
Un calentamiento aparte y una corrida por escenario a 1020/460,8/1331,2 MHz.
En ~/fnv/medidas/b180 ejecutar `python3 resumen.py` para repetir el cálculo.
Ocho ventanas de cinco segundos por escenario. En fijo se tomaron las últimas
ocho. En movimiento se apartaron las tres últimas para excluir el final del
recorrido (frames presentados 1872–2852). NV_SETUP_TIME no marca frames,
así que la alineación con el recorrido es aproximada.

| Fase | Fija µs/llamada | Fija % | Recorrido µs/llamada | Recorrido % |
|---|---:|---:|---:|---:|
| Luces | 9,608 | 37,03 | 9,924 | 37,16 |
| Mapas de constantes | 6,146 | 23,69 | 6,314 | 23,64 |
| Inversa de modelo y transformación mundial | 5,614 | 21,64 | 5,773 | 21,62 |
| Material, color, emisión, glow, paralaje, alfa y niebla | 2,264 | 8,73 | 2,355 | 8,82 |
| Vista y matriz mundial | 0,935 | 3,60 | 0,967 | 3,62 |
| Posiciones y refracción | 0,783 | 3,02 | 0,735 | 2,75 |
| Total de las diez fases | 25,944 | 100 | 26,708 | 100 |

133.958 llamadas fijas y 104.479 en recorrido, con conteos iguales en las
diez fases. Los porcentajes se calculan sobre ticks de constants_with,
incluidas geometrías con esqueleto. Se deja fuera del intervalo la escritura
del contador. No extrapolar los porcentajes al frame ni usar esta corrida
instrumentada para decidir una mejora de FPS.

Las capturas fijas frente a A2 de b179 difieren en promedio menos de una
unidad por canal RGB sobre 255. El recorrido termina en otra posición.
Sin errores de cierre ni falta de cupo. 58 registros con sin_hilo=0.

Para b181 separar en light_set_up la preparación de luces y las transformaciones
direccionales y puntuales. Contar cuántas luces procesa cada rama antes
de especializar un caso. Las funciones de vectores ya usan typed_call! y
d3dx_direct. Conservar las dos normalizaciones de la ruta direccional hasta
probar equivalencia numérica y respetar los hooks. Mantener b176 instalada.

### b181 · protocolo y resultado en consola

El NRO y ELF de 074fc1ace están verificados en ~/fnv/nro/b181.
La primera conexión falló. Se retomó con el mismo binario. Guiones locales
en ~/fnv/medidas/b181. Exportar PYTHONPATH con la ruta absoluta a switch/scripts
y SYSAGENT_HOST con la IP vigente. Desde ese directorio, con la tarjeta
de NVRS seleccionada y la consola libre, ejecutar `python3 -u fases.py`.
Comprueba HOME y el entorno previo, aísla los guardados, descarta un
calentamiento, mide fijo y recorrido y restaura b176. Confirmar ambas rutas.

`python3 resumen.py` agrupa llamadas de light_set_up por cantidades realmente
transformadas de luces direccionales y puntuales. Misma selección de ocho
ventanas que b180. Validar contra Lights antes de interpretar resultados.
El modo ambiente 0xf puede salir antes de light_set_up. Si difieren los
totales, investigar ese camino. `python3 probar.py` cubre ocho casos sintéticos.

Los cinco tiempos corresponden a la preparación de cada luz, color y cabecera,
conversión de cantidades y entrada a la pila temporal, bucle direccional
y bucle puntual. Los intervalos incluyen su comprobación de entrada aun
con cero iteraciones. Usar el grupo sin transformaciones como referencia
si aparece. No asumir que se pueda quitar la segunda normalización.

#### Resultado b181 · Goodsprings, 19/12

Calentamiento aparte. Ocho ventanas de cinco segundos por escenario, misma
selección que b180. Los conteos coinciden con Lights en las 16 ventanas.
En fijo se contaron 130.190 llamadas y en movimiento 100.997. Todas hicieron
una transformación direccional y cero puntuales. Esto describe estas ventanas
y no permite eliminar otros casos. Los tiempos son de light_set_up.

| Intervalo | Fija µs/llamada | Fija % | Recorrido µs/llamada | Recorrido % |
|---|---:|---:|---:|---:|
| Preparar luces | 3,555 | 39,65 | 3,803 | 40,05 |
| Color y cabecera | 0,496 | 5,53 | 0,502 | 5,29 |
| Convertir cantidades y entrar a la pila | 0,647 | 7,21 | 0,687 | 7,23 |
| Bucle direccional | 4,201 | 46,86 | 4,424 | 46,59 |
| Comprobar entrada al bucle puntual | 0,067 | 0,74 | 0,079 | 0,84 |
| Total | 8,965 | 100 | 9,495 | 100 |

CPU 1020 MHz, GPU 460,8 MHz, memoria 1331,2 MHz. Sin errores de cierre
ni falta de cupo y 58 registros con sin_hilo=0. Diferencia absoluta media
por canal RGB inferior a 0,5 sobre 255 frente a b180 en fijo. Las capturas
del recorrido corresponden a posiciones distintas. Sin comparación de FPS
por tratarse de una corrida instrumentada.

Candidato b182. Evaluar una ruta nativa para el caso de una direccional
y cero puntuales que reduzca las copias temporales de vectores. Conservar
ambas normalizaciones, el orden de las operaciones, los hooks y la ruta
general. Comprobar equivalencia antes de medir ABBA sin instrumentación.

### Revisión de prioridades con b176 · 19/12

Se conservó el NRO instalado. NV_STAGE_TIME=1, CPU 1020 MHz, GPU 460,8 MHz,
memoria 1331,2 MHz. Una corrida por escenario. Promedios de etapas.txt
ponderados por cuadros, dos últimas ventanas en fijo y tres en movimiento.
Reproducir con python3 resumen.py en ~/fnv/medidas/b176-etapas/.
El registro del recorrido marca el inicio pero no alcanzó a registrar el
fin antes del cierre. Los contadores de Present y de main son distintos.
Esta medición instrumentada sirve para priorizar, no para declarar una
ganancia de FPS.

| Hilo principal en ms/cuadro | Fija (739 cuadros) | Recorrido (1325 cuadros) |
|---|---:|---:|
| Total entre entradas de OnIdle | 82,79 | 69,64 |
| Dibujo completo st_r | 52,88 | 38,33 |
| Dentro de st_r, antes del corte | 12,52 | 10,82 |
| Dentro de st_r, del corte al fin del dibujo del mundo | 37,21 | 24,87 |
| Dentro de st_r, resto y cierre del pase | 3,17 | 2,64 |
| Fuera de st_r | 29,91 | 31,31 |

El dibujo del mundo se reparte entre 00b6ba20 (18,47/14,36 ms) y
00b6b930 (18,76/10,51 ms). Los tiempos se solapan con los de la tabla.
El tramo direccional completo en b181 costaba unos 13,7 ms por segundo
de escena fija (130.190 × 4,201 µs en unos 40 s). A 11–12 FPS eso
equivale a unos 1,2 ms por cuadro en otra base y con instrumentación.
La copia XY sólo abarca una fracción. Su prueba aislada comparó 4096
entradas con memoria y llamadas simuladas. No se probó en consola.

Para el próximo bloque de render revisar en draw/drivers.rs y shader/batch.rs el trabajo repetido
entre pasadas de una misma geometría. Identificar qué preparación se puede
compartir sin cambiar el orden, los hooks, los datos mutables o las imágenes.
Comparar el costo evitado con el de validar y mantener los datos. Evitar
repetir NV_DRAW_ITEMS o el ayudante antiguo sin resolver sus costos medidos.
La meta es 33,3 ms para todo el cuadro. Aun eliminando el tramo de 37,21 ms
quedarían 45,58 ms en fijo a igualdad de los demás costos.

### b182 · integración experimental de Havok

Se asignó b182 a la actualización de phaseone solicitada. No cambia el
presupuesto de render ni la prioridad del dibujo del mundo. Comparar b181
y b182 en ABBA con calentamiento, escena fija y recorrido separados.
Comprobar además apoyo de los pies en pendientes, colisiones y animaciones
al cambiar de superficie. La compilación en CI no verifica estos casos.
Guiones locales en ~/fnv/medidas/b182/. Sin mediciones ni acceso a la SD
durante este bloque. Conservar b176 como referencia instalada.

### 20/12 · b181 frente a b182 en Switch

ABBA con calentamiento por binario y arranques independientes. En fijo se
toman los últimos cuatro bloques de 120 cuadros con al menos 900 dibujos
por cuadro. En el recorrido de 78 s se usan los primeros tres bloques
completos dentro del movimiento. CPU a 1020 MHz y GPU a 460,8 MHz.

| Versión | FPS fijo | FPS recorrido | Espera de present en fijo (ms) | Espera en recorrido (ms) |
|---|---|---|---|---|
| b181 | 7,5 / 7,5 | 7,0 / 7,0 | 38,05 / 38,25 | 54,3 / 55,1 |
| b182 | 7,5 / 7,5 | 6,8 / 7,0 | 39,55 / 37,4 | 54,5 / 58,4 |

En las ocho pruebas no hubo errores ni agotamiento de cupos al recuperar
hilos. La imagen fija es consistente. Los recorridos terminan en posiciones
distintas. No se detecta una mejora clara de FPS. Queda probar apoyo de
pies en pendientes, colisiones y cambios de superficie del #70.

La propia b181 ya registra sombras solares e iluminación nueva antes de
cambiar a b182. Conserva 940,2 dibujos por cuadro en fijo pero espera unos
38 ms al presentar. Evitar comparar los FPS directamente con el 19/12.
Datos y guiones en `~/fnv/medidas/b182-20dic/`.

### 20/12 · comparación de b183, b184 y b185

Se ejecutó A–B–C–C–B–A, con calentamiento por binario y el mismo método
de b181/b182. Cada letra incluye la escena fija y un recorrido por separado.
Se comprobó en cada registro la versión y la presencia de sombras solares.

| Versión | FPS fijo | FPS recorrido | Espera de present en fijo (ms) | Espera en recorrido (ms) |
|---|---|---|---|---|
| b183 · main | 7,5 / 7,5 | 7,0 / 7,0 | 38,5 / 39,3 | 55,3 / 52,2 |
| b184 · PR hasta #92 | 7,5 / 7,5 | 7,0 / 7,0 | 39,9 / 38,9 | 55,7 / 56,9 |
| b185 · retiro de caché | 7,45 / 7,5 | 7,0 / 6,9 | 38,7 / 39,05 | 57,8 / 52,8 |

Las doce pruebas completaron sin errores ni faltas de cupo en el registro
de hilos. En fijo se conservaron 940,2 dibujos por cuadro. Frente a la
primera captura final fija, la máxima diferencia media por canal fue 0,58
en escala 0–255. El brillo de pantalla se ajustó durante la carga del primer
recorrido. La escena se reconoció antes del movimiento y se completaron
los tres bloques con los mismos relojes. El recorrido varía entre pasadas.

La cadena de PR no mejora perceptiblemente los FPS en este ensayo. Se
conserva b185 como base experimental por la actualización y la limpieza.
Las pruebas de exteriores no cubren la estabilidad general de los PR.
Guiones y resultados en `~/fnv/medidas/b183-185-20dic/`.

### Diagnóstico b186 · mismo NRO b185 · 20/12

ABBA en fijo con calentamiento por condición. A conserva los ajustes del
launcher y B añade únicamente `NV_SUN_SHADOWS=0` al entorno de la prueba.
Los cuatro registros confirman iluminación nueva. Sólo A registra mapas
de sombras. Sin instrumentación de etapas ni perfiles en el ABBA.

| Condición | FPS | Lógica (ms) | Espera de present (ms) | Dibujos por cuadro |
|---|---|---|---|---|
| A1 | 7,55 | 133,05 | 38,80 | 940,2 |
| B1 | 11,85 | 84,25 | 0 | 941,0 |
| B2 | 11,80 | 84,75 | 0 | 941,0 |
| A2 | 7,50 | 133,35 | 36,65 | 940,2 |

La diferencia media entre las medianas de lógica es de 48,7 ms por cuadro.
La espera al presentar cae en 37,7 ms y ya está incluida en ese tiempo.
El costo de las sombras explica gran parte de la caída en esta escena.
Apagarlas cambia la imagen y todavía deja el cuadro muy por encima de
33,3 ms. Se restauró la configuración original.

**Corrección de método.** `NV_STAGE_TIME=1` activa el modo de prueba en
`crates/host/src/fixes.rs` e ignora las claves del launcher en Fallout.ini.
Se descartaron ambos perfiles con esa variable. Para reproducir usar sólo
`NVSW_PERFIL_HOST=1`, `NVSW_PERFIL_COMPLETO=4,5,6` y `NVSW_PERFIL_HILO=5`.
Comprobar en el log que se leyó la configuración del launcher y que los
efectos activos coinciden con la condición buscada.

Se recuperó el perfil sin sombras entre los segundos 100 y 220 del muestreo
(45.258 muestras por hilo). En el hilo 5, shader, draw y render suman un
35,82 % de muestras propias. Culling ocupa 4,99 %. En el hilo 6,
condvarWaitTimeout aparece en el 76 % de pilas. El hilo 4 espera durante
toda la ventana. Son tiempos de muestreo, no medidas de ocupación por núcleo.
El perfil con sombras queda postergado. Revisar preparación repetida en
shader y draw y cuánto trabajo admite
el hilo de render antes de cambiar la distribución entre núcleos.

Al cerrar el perfil sin sombras se perdió el control por TCP 6000. FTP
permitió verificar el entorno original y retirar comandos.txt. Antes de
reanudar, confirmar HOME, estado del juego, mando y hashes según AGENTS.md.
Datos en `~/fnv/medidas/b186-20dic/`. El log de perfilbf incluye sesiones
anteriores. Leer desde la última marca de build. Retirar de la secuencia
los directorios incompletos antes de repetir y conservarlos aparte.

### b187 · main de Phase y juego base · 20/12

Se recuperó el control antes de medir. Se confirmó HOME libre y b176 en
ambas rutas. ABBA frente a b185 con calentamiento por binario y sesiones
separadas. En ambos se usó `NV_SUN_SHADOWS=0` temporal, sin tocar el INI.
El log confirma ajustes del launcher y cero informes de sombras solares.
CPU 1020 MHz y GPU 460,8 MHz. Se mantienen los cuatro bloques de fijo y
tres de recorrido de b182.

| Versión | FPS fijo | Lógica fija (ms) | FPS recorrido | Dibujos por cuadro en recorrido |
|---|---|---|---|---|
| b185 | 11,7 / 11,5 | 85,5 / 86,9 | 14,1 / 13,0 | 667,4 / 738,5 |
| b187 | 11,65 / 11,9 | 85,7 / 84,3 | 13,1 / 13,1 | 735,9 / 745,6 |

En fijo se mantienen 941 dibujos por cuadro y una diferencia media máxima
por canal de 0,83 sobre 255 respecto de la primera referencia. Las dos
mediciones de b187 se solapan con la variación del control. El recorrido
con 14,1 FPS tuvo menos dibujos. No inferir una regresión de ese dato.
Sin errores ni agotamiento de cupos de hilos en las ocho mediciones.

Se descartó un intento del segundo recorrido de b187 por falta de confirmación
del título tras el recorrido. El latido marcó fin en el cuadro 3029 y siguió
hasta 3542. Sin informe nuevo de Atmosphère. El guion anterior confundía
fallo de consulta con ausencia del título. Se registró el estado, se agregó
reintento para pérdida de conexión y se repitió la pasada completa. No hay
evidencia suficiente para clasificarlo como cierre del juego. Datos locales
en `~/fnv/medidas/b187-20dic/`.

### Revisión de funciones del hilo principal

Muestreo sin sombras de b185. Los porcentajes son propios salvo donde se
indica. Los ms son techos aproximados aplicando el porcentaje a 84,5 ms
en fijo, no una previsión de ganancia. Verificar de nuevo tras actualizar
Phase. Los porcentajes de funciones que llaman a otras se superponen.

| Ruta | Perfil | Qué probar y qué conservar |
|---|---|---|
| `shader/accumulator.rs::model_directions<f32>` | 1,52 % · 1,28 ms | b188 prueba seis lecturas en vez de dieciocho. Preservar datos capturados, orden aritmético y trazas. |
| `render/stage.rs::texture_data_values` | 1,20 % · 1,01 ms | Medir cuántas veces se vuelve a pedir SLOT_D3D_TEXTURE. La rama de recarga llama a código virtual y puede cambiar los datos. Limitar cualquier simplificación a getters directos estables. |
| `dispatch/math.rs::compose_registers` | 1,09 % · 0,92 ms | Ya calcula en registros desde b21. Revisar las lecturas de nueve palabras contiguas sin alterar solapamientos, precisión ni pasos del motor. |
| `culling/visible.rs::read_children_ahead` | 0,97 % · 0,82 ms | Comparar límites de anticipación por tamaño de nodo. Medir el recorrido completo porque quitar lecturas puede aumentar los fallos de caché posteriores. |
| `render/stream.rs::prepare_streams`, `render/draw.rs::draw_packed` | 0,89 % y 0,97 % | Contar repeticiones de declaración y buffers entre pasadas de una geometría. Invalidar al cambiar partición o tras una llamada externa. |
| `shader/state.rs::apply_stage_states` | 0,66 % · 0,56 ms | Estudiar saltar bancos vacíos de los ocho estados. Respetar prioridad B sobre A y mutaciones de los setters. |

La oportunidad de mayor alcance sigue en `shader/batch.rs::render_pass`
(44,94 % **inclusivo** en el muestreo) y `render_group` (26,29 % inclusivo).
Medir el trabajo repetido dentro de `standard_set_up_and_draw` por geometría,
material y pasada. No sumar ambos porcentajes ni suponer que el costo de
las llamadas hijas se ahorra reescribiendo el bucle. Los despachos genéricos
`Engine::call` y `vcall` también incluyen a sus hijos. Conservar hooks y
orden de estados en los caminos nativos.

### b188 · prueba de model_directions · 20/12

Experimento `d1433665b` en b188-native. Se descartó una variante que
alteraba la carga útil de algunos NaN. La prueba final mantiene la función
original de reserva. Comparación aislada de los productos escalares f32
con memoria simulada, 65.536 casos, incluidas entradas no finitas. Coinciden
los bits de las seis escrituras. En el ELF AArch64 hay 18 sitios de llamada
a own_lookup en el original y 6 en la ruta rápida integrada en
set_world_transform. Son sitios de llamada, no una medida del tiempo ahorrado.

ABBA sin sombras solares y con el mismo método del bloque anterior.

| Versión | FPS fijo | Lógica fija (ms) | FPS recorrido | Dibujos por cuadro en recorrido |
|---|---|---|---|---|
| b187 | 11,70 / 11,75 | 85,40 / 84,90 | 13,0 / 13,6 | 741,6 / 691,4 |
| b188 | 11,65 / 11,75 | 85,60 / 84,95 | 13,7 / 13,6 | 672,6 / 701,8 |

En fijo ambas dibujaron 941 veces por cuadro. Las medianas de lógica
promediaron 85,15 ms en b187 y 85,275 ms en b188. Máxima diferencia media
por canal 0,96 en escala 0–255. Sin errores ni agotamiento de cupos en
las ocho sesiones. En movimiento el recorrido más rápido dibujó menos.
**No adoptar b188.** Continuar en b187. Primero contar configuraciones
repetidas entre pasadas en render_group y standard_set_up_and_draw.
Se verificó b176 en ambas rutas al terminar. Datos en
`~/fnv/medidas/b188-20dic/`, incluido `test.rs` para la prueba aislada.

### b189 · repetición dentro de un cuadro · 20/12

Sobre b187 se instrumentó `render_standard`. Con `NV_SETUP_TIME=1` y
`NVSW_SETUP_LOG` se genera una línea `reuse` cada cinco segundos.
Las cinco columnas de `calls` y `ns` cuentan, en orden, todos los dibujos
estándar medidos, geometría vista antes, misma geometría con el mismo shader
y buffer, coincidencia adicional del tipo de pasada y coincidencia de la
terna con el dibujo estándar anterior. Las categorías se solapan. El tiempo
abarca la preparación y el dibujo tras añadir la geometría al grupo, incluidos
los contadores de fases. Excluye la clasificación de repeticiones. El hilo
que inicia cada cuadro en 0086e650 descarta ahí sus conjuntos de direcciones.
El informe conserva los conjuntos si corta a mitad de cuadro. Agregar varias
ventanas completas para estimar el costo por cuadro.

Coincidir en dirección no garantiza iguales datos, orden, iluminación ni
materiales. No omitir dibujos por estas claves. Pendiente medir en consola
la escena fija y el recorrido sin sombras solares. Los contadores se apagan
para comparar FPS.

### b190 · constantes pequeñas antes del paquete · 20/12

Se revisaron los ocho archivos de REPOS V2 y la base renut Ultimate.
En [queued.cpp de renut](https://github.com/ChanseyIsTheBest/renut_nx_ultimate_base/blob/main/app/src/renut_engine/gpu/backend/queued.cpp)
se señalan grupos de cuatro registros y se envían diferencias en bloques
de 64 bytes. Los archivos FNV-NX ultimate y F3NX también usan deltas.
[VkDraw.cpp de Viblivion](https://github.com/new-coke/viblivion/blob/main/src/RHI/Vulkan/VkDraw.cpp)
decide por etapa cuándo actualizar las constantes. Su ruta Vulkan y la de
deko3d de renut tienen interfaces diferentes a NVRS-NX. En los archivos
NVRS-NX y nv-rs-phase el grabador ya tenía `skip_repeats`. Los enfoques de
NoXblivion (plan de backend), fnvOunce (Switch 2) y MultithreadedPhysicsNV
(paso de Havok) quedan fuera de este cambio. Consultado también el
[render nativo de nfsmw-nx](https://github.com/StevensND/nfsmw-nx/blob/main/docs/native-renderer.md).

Aplicación propia en `d3d9-stream/src/native.rs`. Comparar de uno a cuatro
registros float de vértices o píxeles antes de extender el paquete. Una
máscara señala qué registros son conocidos. Si alguno es desconocido o
cambia un solo bit se emite el conjunto completo en su posición original.
Se mantiene el camino general cuando se piden repeticiones, al cruzar
palabras de la máscara, en registros enteros o booleanos y en otros tamaños.

Ensayo sintético optimizado en PC. Diez repeticiones por caso alternando
el orden, un millón de operaciones por repetición. Medianas en ms.

| Proporción aproximada repetida | Anterior | b190 |
|---|---:|---:|
| 0 % | 29,07 | 13,82 |
| 50 % | 28,19 | 12,04 |
| 87,5 % | 25,54 | 10,62 |

La prueba aislada no permite estimar los cuadros por segundo en consola.
Pendiente ABBA b189/b190 sin instrumentación y con NV_SUN_SHADOWS=0
temporal. Comparar imagen, tiempos de lógica, FPS, picos y carga de dibujo.

### Skyrim para Switch · referencia local del 20/12

Se encontró un solo Skyrim.ini junto al main.npdm de la actualización
1.1.404.0. Se leyeron sin modificarlos. Según los campos META y ACI0
([formato NPDM](https://switchbrew.org/wiki/NPDM)), el hilo principal
inicia en el núcleo 0 con prioridad 44 y pila de 1 MiB. El intervalo de
prioridades es 28–59 y los núcleos permitidos son 0–2. SystemResourceSize
es 8 MiB, no es el presupuesto de memoria del juego. El forwarder de renut
Ultimate permite 0–3. El registro de b187 da 0x7 para el proceso y los
hilos nuevos. El NPDM de Skyrim no aporta un núcleo extra.

El INI configura 1600×900, escala de bajo consumo de 0,8 por eje (1280×720),
resolución dinámica con umbral de bajada de 33 ms, FXAA, sin TAA, reflejos
de pantalla ni iluminación volumétrica. Declara 36 celdas exteriores de
búfer, distancias de malla 4096/3072 y carga en memoria el archivo de
animaciones. No copiar valores entre motores. FNV ya usa distancias bajas
y reducir resolución no quita preparación de geometrías del hilo principal.

La pista útil fue `bCullingJobEnablePlaneOptimization=1`. En el port,
`culling/process.rs::do_culling` ya desactiva planos para los descendientes.
Por separado, `culling/compact.rs::mode` y `engine-core/src/real_threads.rs`
sólo habilitan la copia compacta y su seguimiento de memoria con `on` o
`check`. El entorno histórico con `1` es el control apagado en esta base.
El próximo ensayo requiere comprobar recorridos cubiertos y diferencias
en `check` antes del ABBA off/on con el mismo NRO. Una escena que cae
siempre en el recorrido normal no permite evaluar la copia.

### b189 · resultados de Freebuff verificados el 20/12

Tanda local freebuff-b189-zEbvm2Vb. Se confirmó el parche en ambos logs,
sin sombras solares, CPU 1020 MHz y GPU 460,8 MHz. Ocho ventanas por
escenario. En recorrido la selección temporal es aproximada. El movimiento
se completó de 1705 a 2639. Sin errores de hilos ni falta de cupo al cierre.

| Métrica por cuadro | Fijo (427 cuadros) | Recorrido (516 cuadros) |
|---|---:|---:|
| Dibujos estándar | 920,23 | 668,02 |
| Preparación y dibujo tras agregar al grupo | 37,482 ms | 27,170 ms |
| Constantes, estimación ponderada | 15,39 ms | 11,00 ms |
| Texturas, estimación ponderada | 6,32 ms | 4,56 ms |
| Geometría, shader y buffer repetidos | 128,01 / 5,422 ms | 103,58 / 4,512 ms |
| Además mismo tipo de pasada | 33,50 / 1,276 ms | 33,49 / 1,267 ms |
| Terna consecutiva | 2,50 / 0,125 ms | 3,14 / 0,153 ms |

Se recalcularon las sumas de reuse de los archivos b189f y b189m. Las
fases usan microsegundos por dibujo de cada ventana multiplicados por
su cantidad de dibujos y divididos por el total de cuadros. Los grupos
se solapan. Descartar por ahora una caché limitada al dibujo anterior.
Priorizar la medición de b190. La escritura del paquete sólo ocupa parte
del tiempo de constantes. No atribuirle los 15,39 ms ni proyectar FPS.

### Skyrim en portátil · medición de GPT Astra, 20/12/2026

Switch Mariko sin cargador, Atmosphère 1.12.3, nx-autodev 0.9.0 por
el puerto 6000. Una ejecución. Durante el arranque apareció el rótulo
SaltyNX. Tomar los datos como referencia de esta instalación. Frecuencias
en MHz que informa `swkit perf` cada segundo, redondeadas.

| Etapa | CPU | GPU | Memoria |
|---|---:|---:|---:|
| Antes del arranque | 1020 | 307 | 1331 |
| Inicio del título, 18 muestras | 1785 | 76 | 1331 |
| Desde los 20,35 s del registro de arranque | 1020 | 384 | 1331 |
| Menú, Continuar y primer interior | 1020 | 384 | 1331 |

Al confirmar la última partida seguía la carga a los 36 s y ya se veía
el interior a los 47 s. Intervalo aproximado entre capturas, con telemetría.
Las 95 muestras del registro iniciado al confirmar dieron el mismo perfil.
No se observó el cambio de frecuencia del arranque durante esa carga.

En NVRS-NX, `crates/nvswitch/src/bin/nvhost.rs` ya pide FastLoad durante
las cargas y el menú principal. b189 en juego usó 1020/460,8/1331,2.
Conservar esa base para comparar b190 y b191. Si se investiga FastLoad,
separar arranque y carga de partida, y medir tiempo hasta el primer cuadro
jugable. La frecuencia no mide ocupación, FPS, resolución interna ni reparto
de hilos. Para priorizar trabajo de CPU siguen valiendo los tiempos por fase
de NVRS-NX.

Tras soltar el mando virtual, las primeras 135 muestras consecutivas
mantuvieron 1020/384/1331 MHz. Una captura alrededor del segundo 135
confirmó exterior nocturno en Carrera Blanca, con tejados y montañas en
vista. SoC a 37,9 °C y batería al 47 %. El tramo incluye la transición
desde el interior. No se cronometró por separado la salida.

**Status Monitor 1.4.1+r5 y SaltyNX 2.1.5.** El usuario activó el panel
y se pudo leer por captura de nx-autodev. En dos vistas nocturnas del
exterior se vieron 30 FPS con GPU a 384 MHz y cargas de GPU del 66 % y
88,4 %. En la segunda, el panel completo indicó 30,0 FPS, CPU por núcleo
53,94 / 48,73 / 45,31 / 36,69 % y 2349,1 de 3285,0 MB de aplicación.
El uso por núcleo incluye el sistema. El panel enumera 1280×720 y 1600×900
sin identificar la resolución interna de cada cuadro. Son lecturas puntuales.
Para NVRS-NX comparar el mismo panel con perf.txt y tiempos por fase,
separar capturas de las ventanas de rendimiento y comprobar si el contador
de FPS funciona con el backend del port.

**Serie de cinco minutos con Status Monitor.** Las 300 muestras a 1 Hz
dieron 1020/384/1331 MHz, SoC de 39,2 a 41,0 °C. En 15 capturas separadas
unos 20 s, incluidas cargas, el campo FPS indicó 30,0 en 14 y 30,5 en
la última. PFPS varió entre 26 y 31. La carga de GPU fue de 31,4 a 83,0 %
y la RAM de aplicación de 2256,6 a 2500,8 MB. Estos extremos corresponden
a las capturas y no permiten estimar tirones entre muestras.

### Status Monitor en NVRS-NX · b176 · GPT Astra · 20/12/2026

En el menú de la tarjeta B se ven los núcleos, GPU, RAM y frecuencias.
No apareció el bloque Game de SaltyNX que sí tenía Skyrim. Los 30 FPS
de la esquina superior derecha son del port. Con FastLoad activo, el
objetivo de CPU/GPU era 1785/76,8 MHz. Separar este estado de la partida.

El panel mostró 3281/3285 MB de aplicación (99 %). Para estimar el margen
real consultar el bloque 115 de log.txt, que descuenta la reserva sin usar
mediante mallinfo desde b168. En el frame 1032 registró 1216 MiB libres
y 1811 MiB en uso de 3027 MiB. No comparar el porcentaje de aplicación
directamente con el de Skyrim. Usar el panel para diagnosticar y repetir
sin panel las mediciones de rendimiento.

### b176 · partida manual y retraso del mando · GPT Astra · 20/12/2026

Primera toma interrumpida a los 35 s. Reinicio completo con Status Monitor
y sombras solares activas. 300 muestras de nx-autodev a 1 Hz con CPU/GPU/EMC
1020/460/1331 MHz redondeados y SoC 40,1–40,6 °C. En 15 capturas cada
20 s se leyó el contador del port. Excluyendo 3 cargas y 2 de Pip-Boy,
10 lecturas de juego y diálogo dieron 6–19 FPS (mediana 13). GPU
62,9–98,5 %. Son instantáneas de un recorrido libre. No comparar con ABBA.

El usuario sigue percibiendo retraso. En el registro pad173 los máximos
de giro del stick derecho van de detección HID a retorno de presentación
del cuadro asociado. Ejemplos en ms de esta sesión, con el frame de main.

| Frame | HID a lectura | Lectura a envío | Envío a retorno | Total |
|---|---:|---:|---:|---:|
| 4038 | 613 | 63 | 722 | 1398 |
| 4098 | 191 | 89 | 4087 | 4367 |
| 6008 | 128 | 68 | 295 | 491 |
| 6625 | 403 | 125 | 26 | 554 |

Separar los picos de la transición cercana a 4098. En 4117 main quedó
quieto y el contador de presentaciones siguió avanzando. No se midió
el tiempo hasta que el píxel cambió en la pantalla. Las capturas pueden
interferir. Repetir con giros en exterior estable sin capturas ni panel
durante la ventana, separar cargas y medir ambos lados del envío antes
de cambiar la frecuencia de lectura o la cola de render.

### Video de Fallout en interior · 21/12/2026

Revisé el clip de Switch de las 00:50:22 (28,25 s, 20 FPS de captura),
no el clip de boxeo ni el recorrido anterior de las 00:49:29. Es una
habitación interior; el jugador dispara y luego mueve la vista. El usuario
observa que al comenzar el disparo el giro responde con retardo y pasos
casi robóticos, aunque el contador de FPS cambia poco; al girar de nuevo,
la respuesta se acerca a la normal. El overlay incluye FPS y máximo de
tiempo de cuadro, pero el video no registra el instante físico del botón
ni cuándo cambió el píxel. Por eso confirma el síntoma y el contexto, no
una medida de latencia ni que los FPS sean estables cuadro a cuadro.

Priorizar el cruce de HID, lectura del stick, lógica, envío y retorno de
presentación alrededor de ese disparo. Comparar el estado quieto, el primer
giro con retraso y la recuperación, sin Status Monitor ni capturas adicionales
durante la ventana. Mantener separadas la latencia de entrada y la tasa de
cuadros; un promedio de FPS parecido no descarta colas o cuadros irregulares.

### ABBA b189/b190 · GPT Astra · 20/12/2026

Carpeta local `~/fnv/medidas/swkit-b190-7bgG86UP`. Tarjeta B, sin
Status Monitor, perfilador ni sombras solares, NV_NATIVE_DRAW=1. Misma
partida, dos pasadas fijas y dos recorridos por versión. Calentamientos
excluidos. Tras un corte de transferencia se verificó b176 antes de
reintentar. Se conservaron A1 fijo y recorrido al corregir el cierre por
HOME. b190 preparó 1363 shaders en el primer inicio. El calentamiento
interrumpido y reanudado tampoco se cuenta.

| Orden | Versión | FPS fijo | FPS recorrido | Dibujos/cuadro recorrido | Máx. HID a retorno (ms) |
|---|---|---:|---:|---:|---:|
| A1 | b189 | 11,80 | 13,6 | 701,4 | 139 |
| B1 | b190 | 11,80 | 13,5 | 724,6 | 156 |
| B2 | b190 | 11,80 | 14,2 | 672,9 | 165 |
| A2 | b189 | 11,75 | 13,1 | 747,6 | 150 |

Cada FPS es la mediana de cuatro ventanas fijas o tres en marcha. Fijo
con 941 dibujos/cuadro en las cuatro pasadas. El promedio de medianas
en movimiento subió de 13,35 a 13,85 con menos dibujos (724,5 a 698,75).
Sin ganancia concluyente. Para los giros se tomaron las ventanas pad173
con swaps y perf dentro del recorrido. No incluyen el tiempo de pantalla.
No se demuestra una mejora de latencia. Sin errores de hilos ni falta de
cupo. Se restauraron entorno y b176 en ambas rutas por lectura completa.

### ABBA b190/b191 · Freebuff · 20/12/2026

La serie ABBA completa, en la misma sesión y a 1020/460,8 MHz, está en
`~/fnv/medidas/freebuff-swkit-b191-jYJKv1QW`. Sin Status Monitor ni sombras
solares; 0 errores o falta de cupo y 941 dibujos por cuadro en fijo en las
cuatro pasadas.

| Build | FPS fijo (media de dos medianas) | FPS recorrido (media de dos medianas) | Peor cuadro fijo / recorrido |
|---|---:|---:|---:|
| b190 | 12,13 | 13,95 | 132,3 / 174,7 ms |
| b191 | 11,90 | 13,55 | 188,2 / 193,9 ms |

b191 queda 1,9 % por debajo en fijo y 2,9 % en recorrido; no hay ganancia
que justifique reemplazar b176. Las capturas fijas difieren poco (máximo
1,14 por canal RGB); las finales de recorrido representan posiciones distintas.
No hubo fallos de carga ni cierres. Esta tanda no probó colisiones, pendientes
ni animaciones, así que no valida las correcciones de Havok. En movimiento,
los giros registrados se entregaron con swap y sin pérdidas o aplazamientos;
el máximo HID→retorno varió mucho entre pasadas (210, 219, 154 y 172 ms en
orden A1, B1, B2, A2). Recalculado con `giros_abba.py` sobre todas las
ventanas con perf dentro del recorrido y swaps. Los 105 y 94 ms anteriores
de A1 y B1 corresponden a ventanas previas a los picos de main 1064 y 932.
De los 219 ms de B1, 175 transcurrieron entre envío y retorno.
No mide cuándo cambió el píxel y no demuestra menor
latencia con b191. Freebuff verificó y restauró b176 en ambas rutas.

### b192 · cobertura del culling compacto · GPT Astra

Conservar la configuración original y reemplazar la clave una sola vez
por `NV_CULL_COMPACT=check` en el entorno temporal. Confirmar en log.txt
`[cull192] modo efectivo Check`. Tomar dos o más líneas de latido.txt
en el exterior tras el calentamiento. Los valores son acumulados por
proceso. Exigir que `walks` aumente y que `stale`, `extra`, `missing` y
`undecided` permanezcan en cero. Sin incremento, revisar la cobertura del
frustum y de los procesos de visibilidad. Ante discrepancias conservar
el log y detener la evaluación. El modo check sigue el camino real y
duplica trabajo de diagnóstico. Excluirlo de cualquier comparación de FPS.
Sólo después de validar, comparar off/on con el mismo NRO en ABBA,
con capturas, dibujos por cuadro y tiempos de mando. Restaurar el entorno
original incluso si contenía 1. No cambiar la opción en la referencia b176.

### b193 · NiStream · GPT Astra

Reservar esta versión para la sincronización con Phase. Se conserva
la prioridad del juego base y del retraso del mando. Para aislar el
cambio de NiStream, comparar b192 y b193 con culling apagado, misma
partida y cachés calientes. Medir carga hasta el primer cuadro jugable,
tirones al cruzar celdas, errores de lectura y geometría ausente.
No atribuir al culling cambios simultáneos de NiStream. Las pruebas de
consola corresponden a Freebuff cuando haya binarios disponibles.

### b194 · sincronización completa de Phase · 21/12/2026

Integré todos los 69 commits que faltaban hasta `phaseone/main` en
`7ce9e2e63`, incluyendo el PR #104 ya fusionado: 96 funciones en pathing,
terreno distante, main e interfaz, con sus llamadas tipadas. La base también
contiene conversiones nuevas del sistema XControls. Se resolvió el único
conflicto en `render/passes.rs` a favor de Phase; su versión desplaza un
fast path local viejo y el test que dependía de él. No se incorporó código
de PRs abiertos o borradores, incluido #105 y #103. No hay medición de Switch.

CI de b193 y b194 terminó correctamente. Los artefactos y sumas están
preparados en `~/fnv/nro/b193/` y `~/fnv/nro/b194/`.
El NRO b194 tiene SHA-256
`5f5b6a70aeb9cb1059fcf13a94e846207c62418b40fef67fddb52979ab4ef021`.
No se instaló ni publicó. Sigue la comparación ABBA de Freebuff.

### b198 · trabajo por dibujo y reparto de hilos · 21/12

b197 incorpora más llamadas nativas en main y process. El intervalo de Phase
`7ce9e2e63..bf261ed7d` no modificó `engine-core/src/draw_thread.rs`.
El [PR #21](https://github.com/phase-1ne/nv-rs/pull/21) seguía en borrador.
Ya hay un hilo que consume los comandos de render. El coste de prepararlos
en el hilo del juego sigue siendo la pregunta central.

**Primer experimento.** b198 (`fc92c9726`) mide una parte de la carga de
constantes. En la ruta directa de vértices y píxeles, para 1–4 registros
float, `Mem::span` verifica una vez las dos páginas. Si están disponibles
se leen 4, 8, 12 o 16 palabras con tamaño fijo. Se mantienen el orden de
llamadas y el descarte de repeticiones de b190. Con páginas observadas,
sin mapa completo o en otros formatos se conserva la ruta anterior. El
objetivo es evitar comprobar ambos extremos y repetir la consulta en
`Mem::read`. El coste total de constantes de b189 incluye muchos otros pasos.

1. Con la consola disponible y el cierre resuelto, validar b198 primero con
   `NV_NATIVE_DRAW=1` y `NVSW_CONST_SPAN=check` en el entorno temporal.
   Verificar en `latido.txt` que aumente `[const198] checked` durante el
   juego y que `different` siga en cero. Son totales acumulados por grupo.
   `fallback` cuenta grupos pequeños que no obtuvieron un span.
   En check se envían las palabras de referencia. La comparación lee dos
   veces, por lo que un cambio concurrente también exige investigar.
2. Si hay cobertura y coincide, comparar **el mismo NRO b198** en orden
   off/on/on/off, con `NVSW_CONST_SPAN=off` y `NVSW_CONST_SPAN=on`.
   Ausente o 1 significa apagado. Usar un protocolo por modo separado.
   El guion ABBA actual compara versiones y no implementa esta secuencia.
   Excluir calentamiento y diagnóstico. Revisar imagen, dibujos, FPS,
   tiempos de main, peores cuadros y giros. Mantener apagado sin mejora.

**Hilos.** El [modelo de Microsoft](https://learn.microsoft.com/en-us/windows/win32/dxtecharts/coding-for-multiple-cores)
describe tres núcleos y seis hilos de hardware de Xbox 360. No se confirmó
la asignación exacta de New Vegas. En b191 la máscara del proceso fue 0x7.
La primera opción a evaluar es repartir la preparación de dibujos.
El perfil histórico del bloque 8 cambia la prioridad de la propuesta
de separar más visibilidad. Medir primero los tiempos de preparación y de
espera en b198 antes de decidir si se justifica un ayudante.

**Validación de b198 en consola · Claude · 21/12 15:44–16:05.** El usuario
liberó la consola. Usé el guion ABBA de Codex (`6b8580084`) para una sola
pasada en movimiento sobre el entorno base, con `NV_NATIVE_DRAW=1`,
`NV_SUN_SHADOWS=0`, `NVSW_RECORRIDO=78`, Save1_Exterior aislado y
`NVSW_CONST_SPAN=check`. El log confirmó `[const198] modo efectivo Check`
y build 198. Al cerrar, `latido.txt` dio `checked=3751974 fallback=0
different=0` y no hubo errores de hilos. El recorrido terminó (frames
1862–2899). No hubo creaciones lentas de pipelines porque la caché estaba
caliente. **La lectura por span coincide palabra por palabra con la de
referencia.** Queda habilitada la comparación off/on/on/off del mismo NRO.
Los FPS de esta pasada no cuentan porque `check` duplica la lectura.
Datos en `~/fnv/medidas/claude-b198-check-1543`.

En el cierre, HOME respondió. El kit informó `screen=home` con el diálogo
«¿Quieres cerrar el programa suspendido?» ya abierto y Cerrar seleccionado.
El control «B sin foco» de ese guion detuvo la secuencia antes de X. Con
la captura confirmé el diálogo y envié A. Después restauré el entorno base,
retiré `comandos.txt` y devolví b197 a la ruta B, que era lo que tenía
el usuario. La ruta principal sigue con b176. Antes de automatizar la tanda
off/on, el cierre tiene que aceptar ese diálogo verificado.

**Comparación off/on/on/off de b198 · Claude · 21/12 16:02–16:55.** Mismo
NRO b198 y misma sesión, con el guion de Codex más el cierre que acepta el
diálogo verificado. Sin calentamiento, porque la caché estaba caliente desde
la pasada `check`. Tarjeta B, sin sombras solares, 1020/460,8 MHz, 0 errores
de hilos. Datos en `~/fnv/medidas/claude-b198-abba-1602`.

| Pasada | Modo | FPS fijo | Lógica fijo (ms) | Peor fijo (ms) | FPS recorrido | Lógica recorrido (ms) | Dibujos recorrido |
|---|---|---:|---:|---:|---:|---:|---:|
| A1 | off | 11,4 | 87,60 | 133,6 | 13,6 | 73,7 | 654,2 |
| B1 | on | 11,4 | 87,70 | 285,3 | 13,5 | 74,2 | 664,1 |
| B2 | on | 11,6 | 86,25 | 135,1 | 13,4 | 74,7 | 681,0 |
| A2 | off | 11,4 | 87,70 | 139,6 | 13,1 | 76,2 | 696,6 |

En fijo hubo 941 dibujos por cuadro en las cuatro pasadas. Las capturas
finales difieren menos de 1 por canal, así que la imagen es la misma. En
recorrido las posiciones finales difieren, como es habitual. Promedios con
`on`: fijo 11,5 contra 11,4 FPS y lógica −0,7 ms; recorrido 13,45 contra
13,35. Los giros no cambiaron: máximos de 132–158 ms, sin aplazados ni
pérdidas. El pico de 285 ms de B1 es un caso aislado. **La mejora es menor
que la variación entre pasadas.** `NVSW_CONST_SPAN` queda apagado por
defecto. La ruta está validada y puede servir de base para leer más grupos
con un solo span, pero por sí sola no justifica activarla.

### Resultado de b199 en consola · prueba manual del usuario · 21/12

Datos en `~/Escritorio/Pruebas-NV/2026-12-21_18-17-44_911374_build-199-zonas-wasteland-cerca-de-el`.
Exterior cerca de El Dorado, 1020/460,8 MHz, un solo arranque, sin la pasada
de reinicio. Hubo 171 creaciones lentas (≥50 ms) que sumaron 113,8 s. La
mediana fue de 520 ms y 91 pasaron los 500 ms. Peor caso: 1987 ms en
`nv-wgpu-lighting`. 165 fueron en `nv-render`.

| Parte | Tiempo | Porcentaje |
|---|---:|---:|
| `sd_escribe` | 78,5 s | 68,9 % |
| `sd_lee` | 32,7 s | 28,7 % |
| candados | 1,0 s | 0,9 % |
| naga + UAM + espera de UAM + objeto + resto | 1,7 s | 1,5 % |

**El cuello no es UAM, es la SD.** Los DKSH estaban todos en la SD
(`dksh=0/1/0`): no se compiló nada. Cada creación lenta falló la caché
previa (`previa=…/0/1`), pasó por naga (0,2 ms), leyó el DKSH (mediana de
153 ms) y escribió el archivo `pre-` nuevo (mediana de 365 ms, máximo
1075 ms).

Dos causas:
1. La clave de la caché previa incluye el texto de `shaders.rs`
   (`TRADUCTOR`, en `shader_cache.rs`). b199 tocó `shaders.rs` y eso
   invalidó toda la caché previa. Cualquier cambio de diagnóstico en ese
   archivo vuelve a generar todos los `pre-`.
2. `shader_cache_b/` es una sola carpeta FAT con **3805 archivos (28 MiB)**,
   muchos de UAM y claves viejas: hay seis prefijos `pre-` y cinco `uam-`.
   En FAT, abrir o crear un archivo recorre la carpeta entera, y con nombres
   largos cada archivo ocupa varias entradas. Por eso una lectura de unos KB
   tarda 150 ms y una escritura más de 300 ms.

**Plan de b200, en orden de impacto:**
1. Escribir la caché en un hilo aparte, en cola y fuera del render. Elimina
   el 69 % sin cambiar qué se guarda.
2. Sacar el texto de `shaders.rs` de la clave previa y reemplazarlo por un
   número de versión explícito (`PRE_FORMAT`) que se sube a mano cuando
   cambia el GLSL generado.
3. Repartir los archivos en subcarpetas por los dos primeros dígitos de la
   clave (256 carpetas). La PC las crea en `consola.sh preparar`, porque el
   NRO no crea carpetas.
4. Limpiar los prefijos huérfanos de la SD de la consola, sólo con el OK
   del usuario: hoy son la mayoría de los archivos.

Validación: misma zona, primera pasada y pasada después de reiniciar,
comparando el `[pipe199]` total, `sd_lee` y `sd_escribe`.

### b200 en consola · Claude · 21/12 19:38–20:50

Hubo tres arranques con `Save1_Exterior`, cada uno con una pasada fija y
otra de recorrido, a 1020/460,8 MHz. Datos en
`~/fnv/medidas/claude-b200-cache-1948`. Un intento previo
(`claude-b200-cache-1938`) con la caché previa vacía escribió las 244 etapas
del arranque en segundo plano, con 244/244 escritas y 0 fallidas, y
`sd_escribe` de 0,0 ms en el render. Ese arranque tardó tanto (51,6 s de
creaciones lentas, todo lectura) que la carga quedó programada a los 203 s y
el guion se rindió antes de ver la escena.

| Pasada | Previa | Lentos | Total | `sd_lee` | ≥500 ms | Peor | Mediana | FPS fijo / recorrido |
|---|---|---:|---:|---:|---:|---:|---:|---|
| warm1f | on | 163 | 22,8 s | 22,6 s | 0 | 308 ms | 137 ms | 11,3 |
| warm1m | on | 176 | 24,6 s | 24,5 s | 0 | 346 ms | 137 ms | 12,9 |
| p2f | on | 163 | 23,2 s | 23,1 s | 0 | 462 ms | 138 ms | 11,2 |
| p2m | on | 174 | 24,8 s | 24,7 s | 0 | 364 ms | 137 ms | 12,8 |
| n1f | **off** | 98 | **8,7 s** | 8,4 s | 0 | 275 ms | 78 ms | 11,0 |
| n1m | **off** | 97 | **8,6 s** | 8,3 s | 0 | 201 ms | 79 ms | 12,6 |

- **Escrituras fuera del render: funciona.** No hubo ninguna creación de
  500 ms o más; en la prueba manual de b199 fueron 91 de 171, con un peor
  caso de 1987 ms. Todo lo que queda es lectura de la SD.
- **Con la caché previa apagada, el tiempo de creaciones lentas cae a un
  tercio** (8,6 contra 24 s) y la mediana a 78 ms. naga cuesta menos de 1 ms
  por etapa; leer un `pre-` cuesta 137 ms y un `uam-`, 78 ms. Explicación
  probable: en FAT los archivos nuevos quedan al final de la carpeta, que
  tiene 3800 entradas, así que se encuentran último. Los `pre-` de b200
  son los más nuevos.
- Los FPS no cambian: 11,0–11,3 en fijo y 12,6–12,9 en recorrido, dentro de
  la variación habitual.

Con el OK del usuario se limpió la caché y `NVSW_SHADER_PREVIA=0` quedó en el
`entorno.txt` de la consola, que comparten b176 y b200. Resultado abajo.

### Caché limpia, código nativo y perfil de b200 · Claude · 21/12 22:00–23:00

**Caché limpia.** `shader_cache_b/` pasó de 4060 a 283 archivos, todos
`uam-2c497e2d6f0913b9-*`, el prefijo de b176 y b200. Copia completa en la SD
externa, `fnv-shader-cache-respaldo-2026-12-21/`. En fijo quedaron 68–73
creaciones lentas y 6,0–6,2 s (dos pasadas), contra 98 y 8,7 s antes. La
mediana sigue en ~75 ms, contra 78. **La cantidad de archivos no era la
causa principal**, así que las subcarpetas (punto 3) prometen poco. Conviene
probar la lectura anticipada en la carga o un solo archivo.

La referencia `~/fnv/medidas/b190-20dic/entorno.txt` se igualó a la consola.
El original está al lado como `entorno.txt.antes-previa0`.

**Código nativo.** Mismo NRO b200, escena fija, `NV_TYPED` off/all/all/off.
`on` no es un valor válido. Datos en `~/fnv/medidas/claude-b200-typed-2216`.

| Pasada | `NV_TYPED` | FPS | Lógica (ms) |
|---|---|---:|---:|
| A1 | off | 6,4 | 155,8 |
| B1 | all | 11,15 | 89,9 |
| B2 | all | 11,4 | 87,7 |
| A2 | off | 6,55 | 152,3 |

Con el código nativo hay un 74 % más de FPS y unos 65 ms menos por cuadro.
No se midió el recorrido.

**No usar `NV_PROFILE` (`perfil.txt`) para elegir qué optimizar.** Con un
diagnóstico encendido, `typed_direct` manda las llamadas nativas por
dirección: baja a 4 FPS y desactiva rutas rápidas como `compose_registers`.
Sus ~578 000 llamadas por cuadro no representan una corrida normal.

**Perfil del host.** Escena fija, 170 s entre cortes, 64 526 muestras del
hilo 5, 10,9 FPS con el perfilador. Datos y guiones de análisis en la
carpeta `claude-b200-host-*` más reciente de `~/fnv/medidas`. Tiempo propio:

| Tipo de código en el hilo principal | Porcentaje |
|---|---:|
| `engine_typed` (nativo); de eso, `shader` 21,1, `draw` 8,8 y `render` 6,8 | 61,6 % |
| Funciones de `Engine`, que incluyen cuerpos nativos dentro de `with_stack` | 10,9 % |
| `engine_platform` y `d3d9_stream` | 7,6 % |
| Aritmética x87 (`x87_dot3_store32`, 2,4 %) | 4,1 % |
| Esperas y señales de candados | ~3,1 % |
| Funciones todavía traducidas | **0,76 %** |

- `shader::batch::render_pass` ocupa el 46,0 % **inclusivo**, contra 44,9 %
  en b185. `call`, `vcall`, `call_next` y `typed_overridden_listed` suman
  un 3,4 % propio.
- **#69 y #103 no pueden mejorar esta escena:** sus funciones suman 0,07 %.
  Combate y zonas con muchos NPC no se midieron.
- El hilo 6 (render) aparece esperando en el 81 % de las muestras.

La primera corrida con el perfilador se trabó antes de abrir deko3d, con 0
cuadros en 260 s. La segunda funcionó. Sospecha, sin confirmar: el
perfilador pausa hilos mientras el host crea otros. Conviene encenderlo
después del primer cuadro.

### Estudio del retraso del mando para b201–b202 · Claude · 21/12

**El juego mueve al jugador con la lectura del mando del cuadro anterior.**
En `Main::OnIdle` (`engine-fallout-misc/.../main.rs`, alrededor de la línea
2768) primero se llama a `Main::OnIdle_UpdatePlayer` (`0086f940`) y recién
después a `Main::OnIdle_PollControls` (`0086f390`, que llama a
`Controls::Poll` y a `XInputGetState`). `frame-model/src/input.rs` ya lo
registra como `Poll::Previous`. Es el orden original. En PC a 60 FPS cuesta
16 ms; acá, a 11–13 FPS, cuesta un cuadro entero de lógica, unos 75–90 ms.

Cadena actual: el hilo `nv-pad` lee HID cada 10 ms y publica en `MANDO`. El
cuadro N lo consulta en el paso 33 (`pad173` «lectura»). El jugador lo usa
recién en el paso 14 del cuadro N+1 y la imagen sale al final de N+1. Por eso
`hid_swap` de `pad173`, unos 130–160 ms en la tanda del 21/12, mide hasta la
presentación del cuadro N, que todavía no muestra el giro. El retraso
visible real es aproximadamente eso más un cuadro: unos 210–240 ms.

**Propuesta para b202.** Antes de `0086f940`, refrescar sólo los cuatro ejes
de los sticks del estado actual del mando del juego (`011f35a8`, bytes
+8..+16) con el último valor de `MANDO`. No se tocan botones, gatillos,
`dwPacketNumber` ni la copia anterior (`011f35b8`). Así no cambian los
flancos de pulsado y soltado, y `PULSADOS`, `SOLTADOS` y `VISTO` del bloque
169 siguen consumiéndose sólo en `Controls::Poll`. No sirve llamar al thunk
de `XInputGetState` para esto, porque `mando_actual()` consume esas marcas y
se perderían pulsaciones. Hace falta una lectura propia de sólo sticks en
`horizon_window.rs`. Debe ir detrás de una variable para hacer ABBA, por
ejemplo `NVSW_STICK_FRESCO`, y con su marca en `pad173`, por ejemplo
`fresco=`. El paso 33 vuelve a escribir todo el estado, así que la interfaz
y los menús siguen viendo lo mismo que hoy. Ganancia esperada: alrededor de
un cuadro de lógica en el giro y en el movimiento. No cambia la cantidad de
cuadros por segundo, así que el escalonado propio de 11 FPS sigue.

Falta decidir dónde enganchar la llamada sin hacer divergir el `main.rs` de
Phase. Opciones: un punto de extensión del host antes de `0086f940`, o un
parche chico marcado como propio del port. También falta revisar quién más
lee los sticks entre los pasos 14 y 33 (el modo libre de cámara `009466d0` y
V.A.T.S.).

**b201 (sólo medición, sin cambio de comportamiento):** agregar a `pad173`
la marca del paso 14 (el jugador consume) para medir directamente
`hid → consumo → presentación del cuadro siguiente`. Sirve para confirmar
este cálculo antes de cambiar nada.

### b201 · sticks frescos y retraso visible · Claude · 21/12

Junta b201 y b202 del plan en una build. No se tocó `main.rs` ni
`engine-typed`: entre el comienzo de `main_frame` y `0086f940` nada lee los
sticks, así que alcanza con refrescarlos desde el host.

- **Condiciones para refrescar:** `NVSW_STICK_FRESCO=1`, mando conectado,
  fuera de menús (`011dea2b`) y sticks iguales a los que recibió la última
  lectura de `Controls::Poll`. Si el juego o JIP los borraron o cambiaron
  (V.A.T.S., controles desactivados), no se tocan. Límite conocido: con el
  stick en reposo en esa lectura no se distingue «borrado» de «quieto», y
  un movimiento podría verse durante un cuadro.
- **La interfaz** consulta el mando en otra dirección en cada cuadro. No
  cuenta como lectura del juego.
- **Medidas `jug_*` en `[pad173]`**, con la opción apagada o encendida:
  `jug_edad_med` y `jug_edad_max` (ms entre la muestra de HID y su uso),
  `jug_suma`/`jug_swaps` (retraso medio de los giros hasta el cuadro que los
  muestra), `jug_max` y `jug_tramos`. Con el recorrido automático los sticks
  cambian de golpe y la medida es exacta. En un giro continuo a mano, el
  retraso con la opción apagada puede quedar subestimado; ahí conviene
  comparar la edad.
- **Pruebas en PC:** 5 de `pad_timing` y 98 de `xinput`. Las de
  `engine-platform` no compilan en PC sin un reemplazo temporal de
  `sound_out::audout`; el problema es anterior a b201.

Validación: ABBA off/on del mismo NRO, fijo y recorrido, y una prueba a mano
con disparos, menús, Pip-Boy y V.A.T.S.

### Revisión del hilo principal con el perfil de b200 · Claude · 21/12

Escena fija, sobre ~88 ms por cuadro. Los inclusivos se superponen.

| Bloque | Tiempo |
|---|---:|
| Dibujo del mundo, primera mitad / segunda mitad (inclusivo) | 18,4 / 16,8 ms |
| de eso, grupo con transparencia `draw_alpha_group` (inclusivo) | 17,1 ms |
| Actualización del grafo de escena, `update_downward` (inclusivo, recursivo) | ~9 ms |
| Scripts del juego con xNVSE, `call_restoring` (inclusivo) | 5,9 ms |
| Audio, `bs_audio_manager_update` (inclusivo) | 3,3 ms |
| Estados, texturas y constantes (propio, se superponen) | 5–6,5 ms cada uno |
| Candados y señales (propio) | 4,7 ms |
| Aritmética x87 (propio) | 3,7 ms |
| `malloc`/`free` (propio) | 0,4 ms |

El principal trabaja el 97,5 % de las muestras. Los demás hilos juntos
suman menos de medio núcleo: 16 % el de render, 8,5 % el de audio y menos
del 5 % cada uno de los otros. No hay una función dominante: la mayor es
`x87_dot3_store32`, con 2,4 %.

**Límite del perfilador:** guarda 24 niveles y el 90 % de las pilas de espera
llega al tope. Los inclusivos de funciones altas, como las dos mitades del
mundo, son mínimos. Los de funciones recursivas pueden contarse dos veces si
se suman sus sitios de llamada. `render_pass` (40,5 ms) está cerca de las
hojas y es confiable.

**b202 en preparación** (rama `local/switch-phase-b202`, sobre b201, sin
CI). `x87_matrix3_product_store32` revisa los operandos y el modo de
precisión una vez por matriz y no en cada una de las nueve entradas. La usa
`product_bits`, o sea `multiply` y `compose_registers`. 420 000 productos
idénticos bit a bit en los siete modos probados. En PC y aislado, 42 contra
97 ns en 24 bits. Techo en consola: ~1–1,5 ms por cuadro, a confirmar.

### Presupuesto para 30 FPS · Claude · 21/12

30 FPS son 33,3 ms por cuadro en **cada** etapa: hilo principal, hilo que
dibuje y GPU. Ajuste lineal de lógica contra dibujos por cuadro, sin tramos
con pipelines nuevos ni picos de más de 250 ms:

| Datos | Costo fijo | Por dibujo | R² |
|---|---:|---:|---:|
| Partida del usuario en b199, 57 tramos | 20 ms | 84 µs | 0,68 |
| Partida del usuario en b197, 21 tramos | 28 ms | 57 µs | 0,78 |
| Mediciones b198/b200, 146 tramos | 35 ms | 58 µs | 0,97 |

En la partida de b199, los tramos de 100–250 dibujos dan 29,2 FPS (con el
límite de 30), los de 250–400 dan 20,6, los de 400–550 dan 17,0 y los de más
de 550, 14,6. **Hoy se llega a 30 con hasta ~200 dibujos por cuadro.**

De los ~58 µs por dibujo de la escena fija, `render_pass` explica 43. Dentro
de `standard_set_up_and_draw` (33,8 ms): constantes 14,4 (8,9 por
`GEOMETRY_B` virtual, sobre todo `lighting30`, y 5,5 de
`setup_geometry_constants`), texturas 5,9, `geometry_pass` 5,3, streams 3,1
y emisión 2,2.

Estimación, no medida. Supone 25–30 ms fijos y 58–70 µs por dibujo, de los
que 43 son de `render_pass`:

| Etapa | 500 dibujos | 940 dibujos |
|---|---:|---:|
| Hoy | ~16 FPS | ~11,4 FPS |
| 1. `render_pass` un 30 % más barato | ~18–19 | ~13 |
| 2. Dibujo en otro núcleo, con un cuadro de desfase | ~26–28 | ~18–20 |
| 3. Visibilidad también fuera del principal | 30 | ~28–30 |

La etapa 2 agrega un cuadro de retraso al mando, el mismo que b201 intenta
quitar. Sólo sirve si el hilo auxiliar no tarda el doble como en 63–67.
Hoy ese hilo apaga el dibujo nativo (`resources_on`), así que el primer
paso es habilitarlo ahí (fase A1).

**GPU, corregido el 22/12.** Los 25 ms del bloque 164 (`gpu-1217`) eran por
**envío**, no por cuadro. Al aire libre hay dos envíos por cuadro. Ver
«GPU por zona en b207».

**Orden de trabajo**
1. Consola: b201 (mando) y tiempos de GPU en la escena fija y en campo abierto.
2. b202: matrices y perfilador con 64 niveles que sume por fase del cuadro.
3. Constantes de `lighting30` y `setup_geometry_constants`: son 14,4 ms.
   Contrastar con `draw/extract.rs` del #21 (borrador, con conflictos,
   sin commits desde el 12/12).
4. Prueba de distancia: `fLODFadeOutMult*` y `uGridsToLoad`, para saber
   cuántos dibujos ahorra cada ajuste y cómo se ve. Decide el usuario.
5. Dibujo nativo en el hilo auxiliar y recién después el desfase de un cuadro.

### b202 · la capa del hilo de dibujo, fuera de la build · Claude · 21/12

Se atribuyó cada muestra propia del hilo principal (perfil de b200) a su línea
de código, con las funciones expandidas. En ms sobre 88:

| Capa | Tiempo |
|---|---:|
| Lógica en sí | 37,1 |
| Memoria del juego (`Mem`), incluye la lectura real | 25,7 |
| Accesos por la capa del hilo de dibujo (`own_at`, `packet`), incluye la lectura real | 7,4 |
| `typed_direct` y `typed_slice_step` | 5,5 |
| x87 | 4,9 |
| Esperas y señales | 2,8 |
| Otros atómicos | 2,4 |
| `call`/`vcall` | 2,2 |

**Las luces y matrices no pesan por sus cuentas.** En `model_directions`, por
ejemplo, 0,48 de 1,36 ms eran la consulta atómica «¿hay un paquete
abierto?», repetida en cada lectura. Esa consulta y las que la acompañan
(`held`, `active`, `served`, `viewing`, `detach`) suman **~4,8 ms por
cuadro** en todo el hilo, y en la Switch siempre responden que no.

- `draw_thread::PACKETS` es falso en la build de consola y el compilador
  elimina la capa. `NVSW_CAPA_DIBUJO=1` **al compilar** la vuelve a incluir;
  hace falta para el hilo de dibujo (etapa 2 del presupuesto).
- Sin la capa, `NV_DRAW_THREAD`, `NV_DRAW_ITEMS` y `NV_DRAW_DETACH` quedan
  apagadas aunque se pidan. El launcher informa el motivo de la primera.
- En PC no cambia nada.
- También incluye la multiplicación de matrices y el perfilador con 64
  niveles.
- Pendiente para otra build: `typed_slice_step` (1,7 ms) y la prueba de
  `typed_direct` (3,4 ms).

Techo esperado: 5–6 ms por cuadro. Validación: ABBA b201/b202, fijo y
recorrido, comparando imagen y dibujos por cuadro.

### b203 · la ventana de memoria se lee una vez por función · Claude · 21/12

Clasificando cada muestra del hilo principal por la instrucción ARM en la que
paró (perfil de b200, sobre 88 ms):

| Instrucción | Tiempo |
|---|---:|
| Acceso real a la memoria del juego | 15,2 ms |
| Guardar y recuperar registros (`stp`/`ldp`) | 11,9 ms |
| Leer `Space::base` y `Space::unchecked` | **11,4 ms** |
| Otras cargas del host | 16,9 ms |
| Enteros, saltos, flotantes y resto | 32,6 ms |

`base` y `unchecked` no cambian después de `host::reserve`, y todas las
vistas de los hilos usan los mismos valores. El compilador no lo sabe y los
relee en casi cada acceso y después de cada llamada. `Space::window` los lee
con un `asm!` marcado `pure, nomem`, que puede reutilizar. En una función de
prueba compilada para Cortex-A57 con llamadas intermedias, quedan una sola
lectura de cada uno.

- Sólo en Horizon. La comprobación de límites sigue igual, así que las
  direcciones inválidas se detectan como antes.
- **Riesgo de rendimiento:** ocupa dos registros más por función y eso puede
  sumar `stp`/`ldp`. Los 11,4 ms son un techo; parte de esa espera pasará a
  la lectura real. Decide el ABBA b202/b203.
- **No reasignar `base` ni `unchecked` en marcha.** Rompería la suposición.
- 116 pruebas de memoria pasan en PC, donde ese código no se usa.

### b204 · una sola pregunta por llamada nativa · Claude · 21/12

En el perfil de b200, `typed_direct` y `typed_slice_step` tenían 5,6 ms de
muestras propias. `typed_direct` hacía dos cargas y dos pruebas:
¿la familia va directo?, ¿alguna de sus funciones está reemplazada?
Ahora `State::plain` guarda la respuesta combinada y se recalcula en
`settle` cada vez que cambia una de las dos máscaras.

- En la consola sólo 9 familias tienen reemplazos: 5, 9 (`dispatch`),
  11 (`scripts`), 12 (`script_lines`), 32, 42, 44, 49 y 56. Siguen el camino
  anterior completo. `leaf`, `culling`, `render`, `setup`, `shader`, `draw` y
  `scene` no tienen ninguno y pasan con una carga y una prueba.
- `typed_slice_step` (1,7 ms) queda igual: hace falta para
  `bSteppedThreads`, que es una opción del panel.
- **Agregar un sitio que cambie `direct` u `overridden_fams` obliga a llamar
  a `settle`.**
- Techo aproximado: 1–2,5 ms por cuadro.
- 156 pruebas de `typed` pasan. Fallan dos, y fallan igual sin este cambio:
  `families_after_a_setup_that_applied_one_go_on_through_apply_families` y
  `families_past_31_go_on_off_and_direct_as_the_others_do`. Esperan el
  comportamiento anterior al bloque 32.

**Medición propuesta:** un solo ABBA b201/b204, que junta b202, b203 y b204.
Si la suma no rinde o cambia la imagen, comparar b202 y b203 por separado.

### b205 · estados de textura ya puestos · Claude · 21/12

Los estados de dibujo suman 8,8 ms propios en el perfil de b200 (10,7 con la
capa `direct_*` del dispositivo). Los filtros de repetidos ya existían, pero
al final del camino. Al enlazar una textura, `apply_states` recorría hasta 13
estados. Por cada uno leía dos veces la tabla virtual, llamaba al setter,
consultaba `keep::building` y convertía slot → estado → slot antes de
comparar.

- `quiet_target` comprueba una vez por textura que el setter es el nativo y
  que nadie lo observa. Los estados que ya tienen el valor se saltean sin
  llamada. Si alguno difiere, sigue el camino anterior.
- `keep::building` es constante (`false`) sin la capa de b202. Se consultaba
  en 21 sitios.
- `nvse/context.rs` y `host/phys_blend.rs` usan `AddrMap` en vez de SipHash
  (~0,35 ms). 691 pruebas de `nvse` pasan.
- Techo aproximado: 1,5–2 ms por cuadro. El camino corto no corre en
  compilaciones de depuración, así que las pruebas diferenciales no lo cubren.
  Hay que comparar la imagen en consola.

**Pendiente, con más riesgo:** `renderer_data` toma una sección crítica en
cada enlace de textura (~0,8 ms). Evitarla exige garantizar que ningún hilo
de carga publique datos a medio armar.

### Cómo sacar el dibujo del principal · Claude · 21/12

**Comparación con Skyrim** (mediciones de GPT Astra del 20/12, misma
consola, 1020 MHz):

| | Skyrim, exterior | NVRS-NX b200, escena fija |
|---|---:|---:|
| FPS | 30 | 10,9 (con el perfilador) |
| Núcleos ocupados, de 3 | 1,48, incluye el sistema | hasta 1,65, sólo el juego |
| CPU por cuadro, sumando núcleos | ~49 ms | hasta ~150 ms |
| Reparto | 54 / 49 / 45 % | un hilo al 97,5 % |
| GPU | 384 MHz, 66–88 % | 460,8 MHz, 80–90 % según el overlay |

Una lectura puntual de Skyrim contra un perfil: sirve como orden de magnitud.
**Repartir no alcanza.** 150 ms perfectamente divididos en tres núcleos dan
~50 ms, unos 20 FPS. Hace falta hacer cerca de un tercio del trabajo actual
y además repartirlo.

**Camino A: el hilo de dibujo que ya existe (`NV_DRAW_THREAD`).** Para usar
dibujo nativo ahí faltan tres piezas:
1. `Objects::native` guarda una sola `Section` con un solo `Recorder`, y
   `open` se niega con un corte abierto (`cut_open_in`). Harían falta dos, con
   sus paquetes en el lugar correcto del stream.
2. Las cuentas de referencias se actualizan en cada llamada. Con dos hilos
   hay que diferirlas hasta la unión.
3. Los recursos nativos se apagan con el hilo encendido (`resources_on`), y
   los bloqueos de búferes del lado del dibujo sólo existen para el modelo.

Además conserva sus costos: copiar el mundo en cada corte, la capa que b202
quita y un cuadro de retraso si se solapa con la lógica.

**Camino B: extracción del PR #21 (`draw/extract.rs`).** La primera vez se
dibuja por el camino normal y el hilo de render guarda una plantilla. Después
el principal comprueba si algo cambió y manda transformación, límites e
identificador; el hilo de render calcula las constantes y dibuja.
- No agrega un cuadro de retraso ni necesita copiar el mundo. Lo que no
  reconoce sigue por el camino normal, en orden.
- Usa el hilo de render, que está ocupado como mucho el 16 %.
- **Cubre sólo parte.** Exige `ShadowLightShader`, sin esqueleto, sin
  controladores y con un solo tramo. En nuestra escena sus constantes son
  6,1 ms; las de `lighting30`, que no cubre, 6,8 ms.
- No es bit a bit: tolera un 0,1 % en la luz del sol o la reescala. El PR
  informa FLIP medio ≤ 0,0007.
- Es un borrador del 12/12 sobre una base del 8/12. Contra b205 tiene
  conflictos en 7 archivos, entre ellos `batch.rs`, `passes.rs` y `device.rs`.
- Falta comprobar si la captura de plantillas funciona con
  `NV_NATIVE_DRAW=1`, que es nuestra configuración, y cuánta memoria usa.

**Recomendación:** el camino B, primero como está y después extendido a
`lighting30`. Techo aproximado: 15 ms con la cobertura actual y 25–30 ms con
las dos familias, si comprobar un dibujo cuesta mucho menos que prepararlo.
Requiere la decisión del usuario: el 19/12 se acordó esperar a que Phase
integre el #21, y la regla del proyecto es no integrar PR abiertos.

### Ajustes de Skyrim en Switch contra sus preajustes de PC · Claude · 21/12

Se comparó el `Skyrim.ini` de Switch con los preajustes de la edición de PC
instalada, y nuestro INI con los de Fallout: New Vegas.

- **Skyrim en Switch ronda el preajuste bajo.** Coinciden con él la grilla
  grande (5), las sombras (3000, 1024, un foco), la luz volumétrica, TAA y
  reflejos de pantalla. Va por debajo en oclusión ambiental (apagada) y por
  encima en pasto (3500 contra 1000) y en la segunda distancia de malla
  (3072 contra 1600).
- **Baja el detalle de los modelos con la distancia** (4096/3072). En PC alto
  y ultra no lo hace. Es menos geometría, no necesariamente menos dibujos.
- **Resolución dinámica** con umbral de 33 ms y 1280×720 en portátil. Es lo
  más aplicable a NVRS-NX si se confirma que la GPU limita.
- El INI no tiene claves que repartan el trabajo entre hilos. Sólo aparece
  `bCullingJobEnablePlaneOptimization`, ya revisada.

**NVRS-NX ya usa el preajuste bajo de Fallout** en todas sus claves, salvo
`iMaxAnisotropy` (2 contra 1), `iTexMipMapSkip` (0 contra 1, prohibido
cambiarlo) e `iMultiSample` (0 contra 1). No queda margen gratis en el INI:
la prueba de distancia del presupuesto sólo puede bajar del mínimo de PC, con
objetos que aparecen más cerca. Pierde prioridad.

### Decisión del usuario · 21/12 · primero medir

La rama experimental con la extracción del PR #21 queda **anotada y sin
empezar**. Orden acordado:

1. b201: mando (`NVSW_STICK_FRESCO` 0/1/1/0) y tiempos de GPU.
2. ABBA b201/b205, fijo y recorrido, comparando también la imagen. Si algo
   falla, separar con b202, b203 y b204.
3. Con esos resultados decidir entre la rama del #21 y la resolución
   dinámica.

No sumar más recortes al hilo principal hasta tener el resultado del punto 2.

### Ruta de medición por zonas · b206 y b207 · Claude · 22/12

**Qué había.** `NVSW_RECORRIDO` (bloque 76) mueve los sticks desde el juego:
3 s adelante, 3 s atrás y un giro, durante 78 s. Avanza por tiempo, así que
cada corrida termina en otra posición, conoce una sola zona y el informe usa
tres ventanas de 120 cuadros. Los promedios esconden los tirones.

**Qué agrega.** Con `NVSW_RUTA=1`, nvhost lee `ruta.txt` de la SD y encadena
órdenes de consola con tramos medidos cuadro por cuadro (`ruta.rs`):
- Teletransporta, fija ángulo, hora y clima. La misma vista en cada corrida.
- Por tramo escribe `[ruta207]` con FPS, percentiles 50/95/99, peor cuadro,
  cuadros de más de 100 ms, dibujos y posición final. El detalle queda en
  `ruta.csv`, que se escribe recién al terminar.
- El mando físico no llega al juego durante la ruta. Un menú o una carga en
  medio de un tramo, una orden que no compila o 240 s de espera la cortan.
- `switch/scripts/rutas/zonas.txt`: escena de siempre, Goodsprings, HELIOS,
  Novac, salón, El Dorado, y una caminata de ida y vuelta para la carga de
  celdas. `combate.txt`: 6 y 12 enemigos; no repite exacto, es para perfilar.
- Guion e informe en `~/fnv/medidas/guiones-claude/ruta.py` e
  `informe_ruta.py`. El informe avisa si la diferencia queda dentro del ruido,
  si cambió la cantidad de dibujos o si terminó en otra posición.

**Builds.** b206 es b201 más la ruta y b207 es b205 más la ruta: reemplazan
al par b201/b205 en el ABBA. Primero una pasada con `--fotos` para revisar que
cada vista sirva; las capturas afectan la medida y no van en el ABBA.

**Probada en consola el 22/12** (seis reconocimientos con fotos):
- **`set timescale to 0` cierra el juego** en el siguiente `coc` o `moveto`:
  `write to unmapped memory at 00000004` en el hilo principal. Pasa igual en
  b206, sin los recortes. No aparece en una partida normal. Sin investigar.
- La partida de prueba muestra carteles de una sola vez al alejarse: revisar
  el personaje y viaje rápido. La ruta los acepta con `boton b`, que es la
  posición de la A de Xbox.
- El Dorado Dry Lake tiene enemigos que atacan: no sirve para comparar. Lo
  reemplaza el puesto 188.
- Un kit que venía de reposo informó `focus: none` con HOME a la vista; los
  guiones lo aceptan sólo si la imagen es HOME.

### Resultado de los recortes b202–b205 en consola · Claude · 22/12

b206 (b201 + ruta) contra b207 (b205 + ruta), dos pasadas de cada una por
`rutas/zonas.txt`, sin capturas, 1020/460,8 MHz, sin sombras solares.
Datos en `~/fnv/medidas/claude-abba-b206-b207-final`.

| Tramo | Versión | Pasadas | FPS | Típico (ms) | 95 % (ms) | 99 % (ms) | Peor (ms) | >100 ms | Dibujos | Cambio |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| base-quieto | b206 | 2 | 11.20 (11.2–11.2) | 88.2 | 93.4 | 101.8 | 195 | 4 | 941 |  |
| base-quieto | b207 | 2 | 13.57 (13.6–13.6) | 72.8 | 77.8 | 88.2 | 182 | 2 | 941 | +21.2 % |
| novac-quieto | b206 | 2 | 13.32 (13.2–13.4) | 71.0 | 84.8 | 113.7 | 570 | 5 | 666 |  |
| novac-quieto | b207 | 2 | 15.60 (15.6–15.6) | 60.5 | 70.7 | 102.6 | 529 | 4 | 667 | +17.1 % |
| novac-giro | b206 | 2 | 12.20 (11.9–12.5) | 70.5 | 100.2 | 479.9 | 838 | 7 | 662 |  |
| novac-giro | b207 | 2 | 14.52 (14.5–14.5) | 60.3 | 82.0 | 170.9 | 716 | 7 | 657 | +19.1 % |
| helios-quieto | b206 | 2 | 12.98 (12.8–13.1) | 71.6 | 84.5 | 110.3 | 933 | 6 | 1055 |  |
| helios-quieto | b207 | 2 | 16.32 (16.2–16.5) | 57.9 | 64.3 | 89.8 | 852 | 2 | 1049 | +25.7 % |
| helios-giro | b206 | 2 | 17.30 (17.3–17.3) | 55.5 | 73.0 | 76.9 | 186 | 1 | 558 |  |
| helios-giro | b207 | 2 | 20.18 (20.1–20.2) | 47.0 | 59.9 | 84.6 | 254 | 2 | 555 | +16.6 % |
| 188-quieto | b206 | 2 | 17.05 (16.9–17.2) | 58.0 | 61.8 | 68.8 | 242 | 1 | 500 |  |
| 188-quieto | b207 | 2 | 20.01 (19.9–20.1) | 49.4 | 53.2 | 62.7 | 186 | 2 | 500 | +17.3 % |
| 188-ida | b206 | 2 | 15.53 (15.4–15.7) | 59.2 | 77.6 | 205.8 | 428 | 11 | 450 |  |
| 188-ida | b207 | 2 | 18.12 (17.8–18.4) | 49.9 | 67.2 | 179.2 | 701 | 10 | 451 | +16.6 % · otra posición |
| 188-vuelta | b206 | 2 | 13.70 (13.5–13.9) | 71.9 | 83.8 | 103.3 | 143 | 4 | 610 |  |
| 188-vuelta | b207 | 2 | 15.98 (15.9–16.0) | 61.9 | 70.5 | 103.7 | 319 | 6 | 612 | +16.6 % · otra posición |
| salon-quieto | b206 | 2 | 9.89 (9.8–10.0) | 101.0 | 104.0 | 106.7 | 212 | 119 | 1734 |  |
| salon-quieto | b207 | 2 | 13.14 (13.1–13.2) | 75.4 | 79.0 | 80.2 | 266 | 2 | 1738 | +32.9 % |
| goodsprings-quieto | b206 | 2 | 12.36 (12.3–12.4) | 80.0 | 85.4 | 108.0 | 186 | 3 | 799 |  |
| goodsprings-quieto | b207 | 2 | 14.95 (14.9–15.0) | 66.3 | 70.9 | 75.5 | 199 | 1 | 799 | +21.0 % |
| goodsprings-giro | b206 | 2 | 14.16 (14.1–14.2) | 71.7 | 83.9 | 87.0 | 90 | 0 | 642 |  |
| goodsprings-giro | b207 | 2 | 16.41 (16.4–16.5) | 62.0 | 70.3 | 74.6 | 118 | 1 | 645 | +16.0 % |

**Media +20 % de FPS, entre +16 % y +33 %. El cuadro típico baja 12,3 ms.**
Todas las diferencias superan el ruido entre pasadas. La mejora crece con los
dibujos: el salón, con 1738, gana 25,6 ms. En `188-ida` y `188-vuelta` la
posición final difiere en decenas de unidades por el largo de los cuadros.
El peor cuadro de cada tramo no mejora: son cargas y picos aparte.

Orden real: b206, b207, (b207 cortada), b207, b206. La pasada cortada se cerró
al pasar del salón a Goodsprings.

**Cierre sin resolver, anterior a estos cambios.** `_purecall` en el hilo 14
(tareas de carga), dentro de `CreateClone` de un modelo: `00b4e3f0` →
`00c659d0` → `00c8f400` → `00c8f5a0`. Llega como `LoadLibraryA("USER32.DLL")
is not provided`, que es el intento de mostrar el error. El mismo camino
aparece en `perfil62` (16/12). Parece una carrera entre clonar un cuerpo de
Havok y destruirlo. Puede cortar una partida al cambiar de zona.

### GPU por zona en b207 · Claude · 22/12

`NV_B_GPU_TIEMPOS=1`, 1280x720, 460,8 MHz, sin sombras solares, una pasada
por `rutas/zonas.txt` (`~/fnv/medidas/claude-gpu-b207-0345`). Medir no cambió
los FPS, salvo en el salón (12,2 contra 13,1).

La línea `[wgpu-dk] gpu:` da ms por **envío**. La copia final a pantalla
aparece 0,5 veces por envío al aire libre, o sea dos envíos por cuadro, y una
vez en el salón. Por cuadro:

| Lugar | GPU por cuadro | Cuadro típico | FPS que permite la GPU |
|---|---:|---:|---:|
| Escena de siempre | 48,6 ms | 72,4 ms | 21 |
| Salón | 41,8 ms | 77,8 ms | 24 |
| HELIOS One | 38,0 ms | 57,6 ms | 26 |
| Goodsprings | 38,1 ms | 67,5 ms | 26 |
| 188 | 32,7 ms | 49,6 ms | 31 |
| Novac | 32,5 ms | 59,1 ms | 31 |

- **Hoy manda el hilo principal**: el cuadro dura más que la GPU en todos.
- **Pero la GPU tampoco entra en 33,3 ms** en cuatro de los seis lugares.
  Aunque el principal fuera gratis, no habría 30 FPS a 720p. Hacen falta las
  dos cosas: sacar trabajo del principal y bajar la GPU.
- El 79–92 % se va en las pasadas de color con profundidad a 1280x720.
- El overlay (80–90 % a 11 FPS) sigue sin coincidir: 48,6 ms sobre 88 son un
  55 %. Puede contar esperas; no está comprobado.

**A 960x540** (`NVSW_RES=960x540`, `~/fnv/medidas/claude-gpu-540-b207-0406`), misma ruta:

| Lugar | GPU 720p | GPU 540p | FPS 720p | FPS 540p |
|---|---:|---:|---:|---:|
| Escena de siempre | 48,6 ms | 34,6 ms | 13,66 | 13,71 |
| Salón | 41,8 ms | 26,8 ms | 12,15 | 12,92 |
| HELIOS One | 38,0 ms | 27,4 ms | 16,40 | 16,32 |
| Goodsprings | 38,1 ms | 27,6 ms | 14,69 | 14,94 |
| 188 | 32,7 ms | 23,2 ms | 19,83 | 20,20 |
| Novac | 32,5 ms | 24,6 ms | 15,92 | 16,10 |

Bajar la resolución ahorra 24–36 % de GPU y **hoy casi no cambia los FPS**,
porque manda el hilo principal. La resolución dinámica no es el próximo paso:
hará falta cuando el principal baje de ~45 ms.

### Fases del cuadro en b207 · Claude · 22/12

Perfil del host con 64 niveles, escena de siempre, 170 s, 13,2 FPS (~76 ms)
con el perfilador (`~/fnv/medidas/claude-b207-host-0357`). Es la primera vista por
fases: con 24 niveles las pilas llegaban cortadas. Tiempos inclusivos.

| Fase | Tiempo |
|---|---:|
| Dibujo y espera (`0086ff70`) | 43,8 ms |
| · mundo, primera mitad (`world_draw_first`) | 15,9 ms |
| · mundo, segunda mitad, casi todo transparencias | 14,7 ms |
| · recorrido de visibilidad (`bs_process_scene`) | 6,2 ms |
| Scripts y cola de escena después de la IA (`008705d0`) | 13,4 ms |
| · scripts del juego y xNVSE | 6,7 ms |
| Tareas no aptas durante el dibujo (`0086f6a0`) | 9,6 ms |
| · animación de actores (`0096c970`), en serie | 6,9 ms |
| `0086f940` y anteriores | 4,9 ms |

`render_pass` suma 31,5 ms dentro del dibujo.

### Animación y visibilidad repartidas, otra vez · b207 · Claude · 22/12

Las pruebas de `NV_PAR_BONES` y `NV_PAR_RENDER` eran de los bloques 17–39,
antes de destrabar la GPU en el 164. Se repitieron en b207 con
`rutas/quieto.txt` y dos ayudantes (`~/fnv/medidas/claude-reparto-b207-*`):

| Opción | Resultado |
|---|---|
| `NV_PAR_BONES=on` | entre −3,3 % y +0,5 % en seis lugares, una pasada |
| `NV_PAR_RENDER=1` | 1,0 FPS; la ruta se corta en el primer viaje |
| las dos | 1,3 FPS; igual |

**Siguen sin servir, ahora sin la GPU de por medio.** El techo era de 6–7 ms
cada una. El derrumbe de `NV_PAR_RENDER` no está explicado: `Split::work` y
`Split::wait` (`culling/par.rs`) esperan girando con `yield_now`, que en la
consola es `svcSleepThread(-1)`, con hilos de prioridad 0x3b en los tres
núcleos. Es la primera sospecha, sin comprobar. Cualquier plan con otro núcleo
debería dormir en una señal y no girar.

### Mando con sticks frescos · b207 · Claude · 22/12

`rutas/mando.txt`, 24 giros por pasada, orden apagado, encendido, encendido,
apagado (`~/fnv/medidas/claude-mando-b207-0502`):

| | Apagado | `NVSW_STICK_FRESCO=1` |
|---|---:|---:|
| Edad del stick al usarlo | 68–71 ms | 5 ms |
| Retraso hasta el cuadro que lo muestra | 156–173 ms | 125–130 ms |
| FPS quieto | 13,55 | 13,68 |

**Son ~36 ms menos (−22 %), sin costo medible.** En la caminata los FPS dan
−1 a −2 %, pero el recorrido termina en otra posición y con 5–9 % más
dibujos. Falta la prueba a mano (menús, Pip-Boy, V.A.T.S., disparos) antes
de encenderla por defecto.

### b208 · asignaciones y turnos por llamada · Claude · 22/12

Sale del perfil por línea de b207. Fuera del dibujo es plano: 1658 sitios
distintos se reparten las lecturas de memoria del juego (~13 ms).

- `DIRECT_CALLS_STEP` es falso en la consola. Cada llamada directa preguntaba
  si los hilos van por turnos: 2,6 ms propios en 727 sitios. Con
  `bSteppedThreads=1` los turnos terminan sólo en las llamadas por dirección
  y de plataforma, o sea más tarde; **no se probó ese modo**.
  `NVSW_TURNOS_DIRECTOS=1` al compilar vuelve a lo anterior.
- `skin_bound` copiaba 52 bytes por un `Vec` en cada malla con esqueleto:
  ~0,7 ms con el candado del asignador.
- `update_voices_together` armaba un `Vec` por sonido y cuadro: ~0,35 ms.

Techo: ~3,5 ms por cuadro (~4–5 %). Pruebas en PC: 156 de `typed` y 69 de
`dsound` pasan; las 2 y 1 que fallan, fallan igual sin el cambio.
`engine-typed` sólo se compila en CI.

### Variables de render y referencia fnv_decomp

| Lugar | Opción | Alcance |
|---|---|---|
| `Fallout-switch.ini`, sección `[Display]` | `bMTRendering=0` o `1` | 0 conserva la ruta de PC. 1 habilita las tareas de render del motor y el segundo lote para la visibilidad del mundo. Se decide al crear el acumulador, requiere reiniciar. Las plantillas del port no fuerzan este valor. |
| `Fallout-switch.ini`, sección `[General]` | `iNumHWThreads` | Las plantillas actuales indican 3. Afecta el reparto de tareas del juego. La máscara de núcleos disponibles la concede el proceso. |
| `entorno.txt` | `NVSW_CONST_SPAN=off`, `check` u `on` | Experimento b198 en la escritura nativa de constantes. Requiere la ruta de dibujo nativo. Independiente de bMTRendering. |
| `entorno.txt` | `NV_SETUP_TIME=1` | Diagnóstico del coste por dibujo. Separar estas capturas de las mediciones de FPS. |

**Decisión sobre bMTRendering.** En el bloque 6, la activación sin preparar
el segundo lote provocó dos cierres al cargar. En el bloque 7 se corrigió
la creación del acumulador en `engine-fallout-misc/src/units/fallout_misc/main.rs`.
La prueba dio 10,9 FPS frente a unos 11 FPS de referencia. En el bloque 8
el segundo hilo estuvo esperando alrededor del 97 % del tiempo.
Son resultados históricos. Mantener el INI del usuario y evitar repetir
el ensayo sin cambios de código o indicios de un cuello de botella distinto.
La opción es independiente del hilo de dibujo de nv-rs (`NV_DRAW_THREAD`).

**Mapa de funciones.** Se contrastó el árbol local de
[fnv_decomp 091be58](https://github.com/momusdigital/fnv_decomp/tree/091be58e3187654bc499bb8827dd26da43e92f06)
por dirección de la versión de PC. Las tres funciones tienen implementación
en Rust. Usar el C++ para revisar dependencias y orden de operaciones.

| Dirección | Referencia de fnv_decomp | Ruta en engine-typed/src y propuesta |
|---|---|---|
| `00b98e80` | [BSBatchRenderer::RenderPassImmediately_Standard](https://github.com/momusdigital/fnv_decomp/blob/091be58e3187654bc499bb8827dd26da43e92f06/src/bsshader/bsbatchrenderer.cpp#L1487) | `shader/batch.rs::render_standard`. Separar los datos inmutables por geometría del estado de mezcla, alfa y orden de las pasadas. |
| `00bbef90` | [Lighting30Shader::SetupGeometryConstants](https://github.com/momusdigital/fnv_decomp/blob/091be58e3187654bc499bb8827dd26da43e92f06/src/bsshader/lighting30shader.cpp#L5972) | `draw/lighting30.rs::constants_with`. Primera candidata. Medir cuánto cuesta calcular la inversa del modelo y preparar las luces antes de la escritura de constantes. |
| `00e83db0` | [NiD3DShaderConstantMap::SetDefinedConstant](https://github.com/momusdigital/fnv_decomp/blob/091be58e3187654bc499bb8827dd26da43e92f06/src/gamebryo2.2/corelibs/niconsolerenderer/nid3dshaderconstantmap.cpp#L4234) | `draw/defined.rs::defined_constant_now`. Contar inversiones y transposiciones repetidas por cámara y pasada. Validar por ID, desplazamiento y bytes de la matriz antes de compartir resultados. |

Probar primero un lote de cálculos puros con entradas copiadas del mismo
cuadro. Comparar contra la ruta serial antes de enviar a la GPU. Mantener
en el hilo dueño las llamadas virtuales modificadas, escrituras de estado
y emisión en orden. Medir el coste de copia, trabajo, espera y reunión
del lote junto con los picos de `pad173`. No sumar un cuadro de cola.

**Referencia externa.** [FNV-NX](https://github.com/CypherNoodle/FNV-NX/tree/5670d771eb68ce59c3bf583e7cff967e9b1d79b6)
recompila la edición Xbox 360 con ReXGlue. En su
[perfil de Switch](https://github.com/CypherNoodle/FNV-NX/blob/5670d771eb68ce59c3bf583e7cff967e9b1d79b6/dist/switch/fnv-nx/fnv.toml#L87-L121)
se solicitan cuatro núcleos y prioridad para el mezclador. Eso depende
del proceso y del audio de esa edición. En sus
[mediciones](https://github.com/CypherNoodle/FNV-NX/blob/5670d771eb68ce59c3bf583e7cff967e9b1d79b6/docs/fnv-v1.2-validation.md)
reducen conflictos de caché y cuentan plazos de audio incumplidos.
En nuestro Device ya existe `last_pipeline` más un mapa con tope de 4096.
Antes de cambiarlo, medir aciertos consecutivos, búsquedas, creaciones y
vaciados al alcanzar el tope. Distinguir FPS de origen de imágenes generadas.
No se importaron código, perfiles ni archivos de juego.

### Prueba manual de b197 y prioridades de render

GPT Astra · 21/12. Descarga local de las 12:26 en `~/Escritorio/Pruebas-NV/`.
El usuario informó tirones en combate y variaciones de respuesta al girar
en una partida que incluyó Primm y Nipton. Confirmó que SaltyNX funcionó.
El INI descargado indica `bSaltyNX=1`. Falta la comparación controlada con
b196. Esta sesión incluye menús y cargas. Los 79 registros de `pad173`
extraídos de `latido.txt` coinciden con el último arranque de `log.txt`.
Hay arranques anteriores en `tirones.txt`. Cruzar cuadro, tiempo y escena.

**Pausa larga al crear pipelines.** En Solar Collection Tower, el cuadro
principal 3682 a 301,7 s tardó 4477,5 ms. `Present` esperó 4300,2 ms.
El hilo de render registró 4276,0 ms en dos pipelines. `perf.txt` lo
incluye en la ventana que acaba en 5524, con peor cuadro de 4479,3 ms.
Las dos primeras creaciones en `present 5488` quedaron identificadas.

| VS | PS | Tiempo al primer uso |
|---|---|---:|
| `9fd5157875b6e335` | `a9bb29ee654ba19c` | 2059,1 ms |
| `61766ceb8cd11428` | `e8b662324d5d94db` | 2218,5 ms |

Son identificadores de shader. El estado también forma parte de la clave.
Entre envíos 7200 y 7800 el contador de compilaciones UAM subió de 0 a 2
y acumuló 2,0 s. El resto del tiempo requiere desglose. En el cuadro
2153 hubo otra pausa de 1687,7 ms con 10 pipelines en 1366,5 ms.
El cuadro 2125 duró 2634,7 ms sin causa identificada en los contadores.

**Siguiente paso para tirones.** Revisar `Device` en
`crates/d3d9-wgpu/src/device.rs` al fallar la búsqueda y llamar a
`make_pipeline`. Comprobar si esos estados llegaron a `Listed` y `prepare`.
En `crates/wgpu-dk/src/pipelines.rs` y `shader_cache.rs` ya existen
`etapa`, `previa` y `get_or_compile`. `NVSW_SHADER_PREVIA` está activa por
defecto. Medir sólo en creaciones lentas el coste de lectura, conversión,
compilación, espera de candado, escritura y creación final. Comparar la
primera visita con una repetición tras reiniciar sin borrar la caché.
Evitar atribuir los 4,28 s completos a UAM. Primero comprobar qué se
reutiliza antes de cambiar la precarga o el reparto de hilos.

**Respuesta al girar.** Hubo 416 cambios, 388 correlaciones con swap,
un aplazado y cero pérdidas del anillo. La métrica agrupa cambios antes
del envío. En 37 intervalos con swap la mediana de los máximos fue 136 ms.
En 28 predominó el tramo HID a lectura, en 4 la lectura a envío y en 5
el envío a swap. El máximo de 4471 ms en 3682 se descompone en 61, 69 y
4341 ms. El siguiente máximo fue 199 ms. Son picos internos por intervalo
y no representan la latencia típica ni incluyen la pantalla. Para estudiar
el retraso habitual comparar las consultas en `horizon_window.rs` con el
tiempo del hilo principal a distintas tasas de cuadros, separando pausas
de creación de pipelines, menús y cargas. Conservar el orden de entrega.

**Herramienta de escritorio.** Abrir «Bajar datos NV» al cerrar cada build.
El lector local usa nx-autodev 0.9.0 en HOME libre y guarda los originales
y diferencias por prefijo verificado. La primera descarga puede contener
histórico. En las siguientes, revisar `ventanas.tsv`, `giros.tsv` y, si hubo
creaciones registradas, `pipelines.tsv`. Estos dos últimos se agregaron
después de las 12:26. Se verificaron en una copia temporal. Los archivos
de la prueba original se conservan intactos.

### b199 · desglose de pipelines lentos · Claude · 21/12

Revisé el log de b197. En el cuadro 3682, el informe de d3d9-wgpu atribuye
los 4281 ms a «pipelines 4279» y 0 a módulos. El tiempo transcurre dentro de
`wgpu-dk/src/pipelines.rs::crear`. En la misma ventana UAM compiló dos
programas en 2,0 s. En otro arranque del mismo archivo, 11 programas
compilados sumaron 27,0 s y tres pipelines al primer uso tardaron entre
1218 y 1369 ms. Las creaciones habituales al primer uso tardan 2–4 ms.

`switch/deko3d/uam-renut/dkp_uam.cpp` compila con un único candado porque UAM
no es reentrante. Una creación al primer uso puede esperar a otra que se
esté compilando en otro hilo. Hasta b198 esa espera no se medía.

**Qué agrega b199.** Cada creación de pipeline lleva un desglose por
referencia, sin `thread_local`. Si tarda al menos `NVSW_PIPE_LENTO_MS`
(50 por omisión, `off` lo apaga), deja en `log.txt` una línea con este formato.

```
[pipe199] n=1 gráfico ok total=… hilo=… previa=m/s/n dksh=m/s/u sd_lee=… naga=… uam_espera=… uam=… sd_escribe=… candados=… objeto=… resto=…
```

- `previa` y `dksh` cuentan las etapas resueltas en memoria, desde la SD o
  por naga o UAM.
- `uam_espera` mide el turno de UAM. Rust lo toma antes del candado del
  puente, que deja de tener contención. No cambia el orden de compilación.
- `candados` suma las esperas de `STATS`, `MEMORIA` y `HECHOS`. `STATS`
  sigue tomado durante cada escritura en la SD, como antes.
- `objeto` mide `dkp_pipeline`. `resto` es lo no medido.
- La línea de `[wgpu-dk] N pipelines creados` agrega los lentos y sus segundos.

No cambia shaders, caché, imagen ni configuración. «Bajar datos NV» genera
`pipelines199.tsv` y resume el peor caso con sus tres componentes mayores.

**Validación.** Partir de la caché de shaders tal como está, sin borrarla.
Repetir Solar Collection Tower o una zona sin visitar. Después reiniciar
y volver al mismo lugar. Separar primera visita y repetición. Si domina
`uam_espera`, revisar qué hilo compila en ese momento (`prepare_listed`,
trabajadores de módulos). Si domina `uam`, evaluar la precarga durante
las cargas (b200). Si `sd_lee` o `sd_escribe` superan decenas de ms, mirar
la SD y el candado de `STATS`. No usar esta build para comparar FPS.

### b210 — rama experimental con la extracción del PR #21 · Claude · 22/12

El usuario aprobó la rama el 22/12. Es `local/switch-phase-b210-pr21`, sobre b209. Apagada por defecto:
`NV_NATIVE_RENDERER=1` la enciende y `NV_NATIVE_RENDERER_STATS=1` agrega el detalle. Escribe en
`escena.txt` cada 300 cuadros. **Sin medir ni ver en consola.**

**Entra sólo la extracción** (`draw/extract.rs`, `d3d9-stream/scene.rs`, `device/native_scene.rs`). Quedan
afuera el nivel bindless, el grafo de render, la caché LRU de pipelines, el recorte por hardware y las
optimizaciones de CPU del PR: están siempre activas, chocan con las nuestras y ensuciarían la medición.

**Qué se cambió respecto del PR, y por qué:**

| PR #21 | b210 |
|---|---|
| Comando `Cmd::NativeScene` en el flujo D3D9 | Entrada `Scene` dentro de los paquetes de la sección nativa. Con `NV_NATIVE_DRAW=1` el PR contaría cero dibujos por captura y descartaría todas las plantillas |
| Todo recurso destruido borra todas las plantillas | Sólo las que nombran ese recurso. Cargar celdas destruye recursos seguido |
| Plantilla faltante en el hilo de render: el dibujo se pierde | El hilo de render avisa y el principal la captura otra vez en el cuadro siguiente |
| La captura mira sólo las constantes que envía ese dibujo | La captura vuelve a empezar la pasada: la niebla y la hora sólo las envía el primer dibujo |
| Hasta 32.768 plantillas | 8.192 en Horizon, por memoria |

No corre con `NV_DRAW_THREAD` ni `NV_DRAW_ITEMS`. Cubre `ShadowLightShader` sin esqueleto ni
controladores. `lighting30` sería el paso siguiente si ésta sirve.

**Cómo medir:** mismo NRO, variable apagada/encendida/encendida/apagada. Primero la imagen (niebla, luces,
objetos que falten o parpadeen), después los FPS. En `escena.txt` mirar cuántos dibujos van por plantilla y
cuántas capturas hay por cuadro: si hay muchas quieto, no va a rendir.

### b210 · extracción del PR #21 apagada/encendida · medido 22/12

`~/fnv/medidas/claude-pr21-b210-1720` (b210, ON, ON con `NV_NATIVE_RENDERER_STATS=1`, b210). Una pasada encendida
sin estadísticas: **+8 a +16 % al aire libre** (base 14,33→16,50; Novac 17,00→19,62; HELIOS 17,50→20,25; 188
20,93→24,17; Goodsprings 15,60→18,12), **salón −27 %** (13,63→9,93, 62 cuadros de más de 100 ms). **Imagen:** `~/fnv/medidas/claude-fotos-pr21-1807` (ruta quieta, 30 capturas por versión): en las 15
posiciones quietas, diferencia media 0–4 sobre 255 y a la vista iguales (base, Novac, HELIOS, Goodsprings). Las
diferencias grandes caen en pantallas de carga que aparecen en momentos distintos.

`escena.txt`: afuera 1–8 capturas por cuadro y 1–2 ms de extracción; en el salón **75 capturas por cuadro por
luz** («luz 22500» cada 300 cuadros), 8,7–13,8 ms. Las luces que titilan cambian la firma de luces en cada cuadro
y cada recaptura cuesta más que el dibujo común.

**b217** (b210 + arreglo): un dibujo cuya plantilla rompe la luz tres veces en 60 cuadros va por el camino común
durante 300 cuadros. Sin medir.


### El salón, resuelto, y b222 · medido 23/12

**Causa.** El pozo de memoria de comandos guardaba 128 bloques de 64 KiB (`DKP_CHUNK_POOL`). Con ~1900 dibujos por
cuadro hacen falta más: lo que no entraba se creaba y destruía dentro de cada envío. Corrige lo anotado en b210 y b217: ni la extracción ni
las recapturas de luces eran la causa. Salón, b217, `ruta-salon.txt`, una pasada por fila:

| Tope | Sin extracción | Con extracción |
|---|---:|---:|
| 128 (con cronómetro de GPU) | 11,0 | 9,1 |
| 512 (con cronómetro) | 12,4 | 17,5 |
| 512 (sin cronómetro) | 12,35 | 17,25 |

La GPU usa 48,8 ms por cuadro en el salón en todos los casos. `NVSW_LATENCIA=2` (tres imágenes) no ayuda: 10,1 y 8,6 con el tope en 128.
El `entorno.txt` de la SD fija 128 y manda sobre la build: hay que cambiarlo ahí.

**b222** (sobre b217, sin medir). Tres ideas tomadas de otros ports, código propio:

- `NVSW_OPACOS` (encendida; `0` la apaga): los dibujos sin prueba de alfa usan un shader de píxeles sin ella. Antes todos llevaban un
  `discard`, que limita el descarte temprano de lo tapado. La primera sesión compila variantes nuevas: descartarla.
- `NVSW_PREVIA_Z=1` (apagada): profundidad de los opacos antes de cada tanda de pasadas (`wgpu-dk/src/previa.rs`). `2` admite además los que
  sólo escriben RGB. Cada 600 tandas el log dice cuántos dibujos fueron.
- `NVSW_COLA_KB=1024` (sin poner: 64 KiB, lo de deko3d): memoria propia de la cola.

### Recorrido compacto de visibilidad (`NV_CULL_COMPACT`): descartado · medido 23/12

`check` en b220, base y salón con la cámara quieta: 9659 recorridos, sin objetos viejos, de más, faltantes ni sin decidir. Pero `on` es
más lento en todos los tramos. b220 con `DKP_CHUNK_POOL=512`, ABBA por `zonas.txt`, dos pasadas por lado: de −18,3 % (188-vuelta, con
dibujos y posición distintos) a −26,6 % (helios-quieto); base 14,23 → 11,32 FPS, salón 13,85 → 11,16. Queda apagado. La causa no se perfiló.

### Franjas en el salón con la extracción, y b223 · 23/12

Con b222, extracción y `NVSW_OPACOS` encendidos, el piso y las paredes del salón muestran franjas blancas (capas que se pelean por la
profundidad). Las capturas viejas de b210 en el salón sólo mostraban una pared oscura y no lo vieron.

**Causa probable, por código:** `native_scene::mat4_mul_transpose` sumaba todas las filas en orden, y `D3DXMatrixMultiplyTranspose`
(`engine-platform/d3dx.rs::multiply`) suma las filas 0 y 3 de a pares. Cambiaba el último bit de 2108 de 32.000 valores de prueba. Una
pared con una pasada por la extracción y otra por el camino común (`Lighting30`, o la regla de luces de b217) queda con dos profundidades.
b223 usa el mismo orden y lo fija con un test. **Falta confirmarlo en la consola**, y descartar que `NVSW_OPACOS` tenga parte.

b222, una sola corrida con shaders sin compilar (no comparable en FPS): GPU 47,3–48,2 ms en el salón contra 48,8 de b217.

### Decisiones del usuario · 23/12 · b218 y opciones de INI

- **El arreglo de b219 entra en la b218**: las opciones del menú del juego (brillo, sonido, HUD, controles) dejan de perderse en cada
  arranque. Viene con las opciones de imagen del launcher en el menú rápido. Sus dos tests pasan (corridos sueltos); falta ver en la
  consola que sobrevivan a un reinicio.
- **Volver a probar opciones de INI para el hilo principal.** Las pruebas viejas son del bloque 17 al 66: escena fija, 10–17 FPS y otro
  código. En b224, `NVSW_INI=Sección:clave:valor;…` en `entorno.txt` las cambia sólo en las copias que lee el juego; las `-switch.ini`
  no se tocan.

Ya probadas sin efecto entonces: `bUseThreadedAI`, partículas, sangre y caras en hilos, `bMTRendering`, refracción y sombras de actores.
`bMultiThreadAudio=1` dio algo menos. `uGridsToLoad=3` quedó dentro del ruido y no se repite con partidas del usuario: bajar la grilla puede
dañar una partida.

### Partida del usuario con b222 y b225 · 23/12

`~/fnv/medidas/usuario-1223-0835` (b222, `NVSW_OPACOS` encendida, extracción apagada, tope 128) y un video de 30 s al aire libre: sin fallas
de imagen a la vista. 17–20 FPS caminando y mínimos de 11–13 con tirones de 0,5 a 2,9 s, casi todos por hacer pipelines en el hilo de
render. Parte es de estrenar variantes en la primera sesión de b222.

**Hallazgo:** de los 13,4 s que costaron 99 pipelines, **9,0 fueron `sd_lee`** y 3,8 UAM. Son ~50 ms por programa, esté o no en la SD: la
carpeta `shader_cache_b` tiene miles de archivos y la FAT la recorre en cada apertura. b200 había sacado la escritura del cuadro; faltaba
la lectura.

**b225** (`wgpu-dk/src/paquete.rs`): los programas van en `paquete-<UAM>.bin`, con el índice en memoria. La carpeta se lista una vez al
arrancar. Los sueltos se leen una última vez y se copian al paquete; no se borran. `NVSW_SHADER_PAQUETE=0` vuelve a lo anterior. Sin medir.

## 23/12: tirones, franjas del salón y b226

**Fotos del salón (b222, `claude-b222-fotos-0836`).** Con `NVSW_OPACOS` sola la imagen es la de siempre; con la extracción sola
(`NV_NATIVE_RENDERER=1`) hay franjas **y** paredes, estantes y un cartel con luz de más. La culpa es de la extracción. El orden de sumas
de b223 puede explicar las franjas, no el brillo: **la extracción sigue apagada** hasta encontrarlo.

**Los 12 peores tirones de la sesión del usuario** (61, 22,8 s en total): 8 por pipelines hechos en el dibujo que los pide (hasta
1,5 s uno solo), 3 por un candado (`011d5a9c`) que tiene el hilo que carga celdas mientras lee de la SD, 1 por el cambio de celda.
Con `NVSW_OPACOS` los módulos que se preparan al crear cada shader son los comunes, así que cada variante opaca se compila en su primer
dibujo: 10 tests de `d3d9-wgpu` que cuentan módulos fallan desde b222 y pasan con `NVSW_OPACOS=0`.

b226 trae, todo apagado salvo lo dicho:
- `NVSW_PIPELINE_FONDO=1`: un pipeline que le falta a la escena se hace en otro hilo; mientras tanto el dibujo usa el común (si sólo falta
  la variante opaca: misma imagen) o se saltea. Los que dibujan texturas propias, pantalla completa o menús esperan como antes.
- `pipelines.txt` y `casters.txt` sólo agregan sus líneas nuevas (siempre). Antes se reescribía la lista entera y se renombraba.
- La plantilla sigue también la oscuridad forzada (`+0x6c`) y el color de emisión del material (siempre, con la extracción).
- `NVSW_ESCENA_COMPROBAR=N`: uno de cada N dibujos por plantilla va por el camino normal y se anota qué constante, textura o estado difiere.
- `NV_NATIVE_RENDERER_STATS=2`: qué constantes manda `Lighting30` y cuántas cambian de un cuadro a otro, para llevarlo a plantillas
  (246 dibujos y 11 ms por cuadro al aire libre).

**Phase y los otros forks (23/12).** `main` en `a1d13428d`: nada de rendimiento desde ayer. Ramas `cell-hitch-*` de bipboop/slaterain:
`NV_GRID_STEPS` (las celdas del borde de a dos por cuadro) ya está en el árbol, apagada y sin medir en la consola; `NV_BORDER_HAVOK` (lo
de Havok del borde, al paso de física) y `NV_CELL_AHEAD_PRIORITY` no están.

**b227: índice de los archivos sueltos de `Data` (`NVSW_INDICE_SD=1`, apagado, sin medir).** El candado `011d5a9c` de los tirones de carga
es el de las caras: `QueuedHead::Run` (`0043ecb0`) lo tiene mientras arma una cabeza entera, con sus lecturas, y el principal lo espera en
el mapa de modelos (hasta 0,6 s; en el peor caso quien lo tenía estaba en `GetFileAttributesA`). El juego pregunta si cada archivo está
suelto antes de leerlo del BSA: 3.894 preguntas a la SD en esa sesión. El índice lista cada carpeta una vez y contesta el resto de memoria;
la línea «bloque 106» dice cuántas contestó y los ms que tardó la SD, encendido o no. Achicar el candado en sí (que el mapa tenga uno
propio) queda para después: `find_model` también descarta datos que la cabeza en armado puede estar usando.

**Medido (b222, extracción encendida, tope 512, `claude-b222-series-0855`, una corrida cada uno):** sin `NVSW_OPACOS` 16,14 FPS en la base y
17,54 en el salón, GPU 48,5 ms; con ella 16,04 y 17,33, GPU 47,2 ms. No rinde y suma unos 200 pipelines: apagada por defecto desde b228.

**Pasada previa de profundidad (b222): `NVSW_PREVIA_Z=1` no adelantó ningún dibujo** («600 tandas de 1.0 pasadas y 0.0 dibujos», 40 veces),
así que sus 17,63 FPS en el salón no la miden: es el ruido entre corridas. El `=1` pide que el pipeline escriba el alfa, y
`state::write_mask` lo quita cuando el destino no tiene; es la causa probable, sin comprobar. `=2` (sólo RGB) y `NVSW_COLA_KB=1024`
quedaron sin medir: se cortó la red de la consola.

**`NV_CELL_AHEAD_PRIORITY` (slaterain `6b0aa3fb0`, rama sin integrar; en b228 por decisión del usuario, apagado, sin medir).** Con `NV_CELL_ENTRY_WAIT`, las celdas
adelantadas se cargan con prioridad 3, detrás de las referencias lejanas; si al siguiente corrimiento de la grilla siguen en cola, el
juego las cancela y las carga en el principal. El interruptor les pone un tope (1 a 3) para que lleguen antes. Un solo archivo del motor
(`cell_entry_wait.rs`, igual en nuestro árbol) y apagado por defecto. `NV_BORDER_HAVOK` (`9cc998932`) toca 11 archivos, incluidos
guardar y cargar: después. Traer este segundo lo decide el usuario.

**Salón con la extracción, b223 (`claude-b223-fotos-0959`): sin franjas ni brillo de más.** En dos vistas iguales la luz media de la
imagen es la misma que sin extracción (20,2/16,2/14,2 y 15,3/11,7/9,4; con b222 23,2/18,6/16,2 y 16,5/13,0/11,0). Las dos fallas eran la
misma causa: el orden de la suma de la matriz de posición, que daba otra profundidad que la del camino común. No hizo falta el
comprobador (`NVSW_ESCENA_COMPROBAR`). Falta mirar otros lugares antes de encenderla por defecto.

**Las dos ideas que faltaban (b222, `claude-b222-resto-1007`, una corrida cada una).** `NVSW_PREVIA_Z=2`: 27,4 dibujos adelantados por
tanda, GPU 43,6 ms por envío contra 47,2 (−3,6 ms); 16,31 FPS en la base y 17,74 en el salón. `NVSW_COLA_KB=1024`: 16,25 y 17,54, GPU
47,3. Contra 16,04–16,14 y 17,33–17,54 de referencia, los FPS están dentro del ruido: en el salón manda el hilo principal (57 ms). La
pasada previa queda como candidata para cuando mande la GPU, sin fotos todavía; la cola no aporta.

**Cierre `_purecall` al clonar un cuerpo (b229).** Volvió a los 82 s de la tercera corrida, la de referencia. `00ec60fa` es `_purecall`; en
`00c8f5a0` sólo la inercia del motion se pide por virtual (`+0x14`, en `00ca8f50` y `00c8cfd0`), y la tabla abstracta `010c59f4` queda
puesta mientras otro hilo destruye el motion o le cambia el tipo. El candado de clonado (`0126813c`) no cubre a ese otro hilo. b229 espera
hasta 20 ms y, si no vuelve, deja la inercia por defecto; la línea «bloque 229» dice cuál de los dos casos fue. Es una hipótesis hasta ver
esa línea en la consola.

**b220 contra b221 (ABBA, `zonas.txt`, tope 512, `claude-b220-b221-*` del 23/12): b221 gana en los once tramos**, de +3,2 a +8,6 %
(base 14,19 → 15,02; Novac 16,83 → 17,98; Helios 17,73 → 18,56; 188 20,62 → 22,39; salón 13,80 → 14,31; Goodsprings 15,72 → 16,23).
Las dos pasadas de cada uno difieren en 0,6 FPS o menos. Entra en la propuesta de b218.

**Menú rápido y shaders en un archivo, en la consola (b228/b229, 23/12).** Las 21 filas se ven y la lista sigue al cursor: «Efectos de
pantalla» (Bloom de fábrica), profundidad de campo, desenfoque radial, calcomanías, refracción y ondas del agua, AA de transparencias.
Falta comprobar que un cambio se guarde. Con el paquete de shaders el host está listo a los 44,7 s (b223, sin él, 52,4; la primera vez,
que lo arma, 59,1), una corrida cada uno. Ruta nueva para los tirones: `switch/scripts/rutas/celdas.txt` (188, volando a velocidad 300,
40 s al norte y 40 s al oeste); base b229: 21,58 y 19,56 FPS, 6 y 23 cuadros de más de 100 ms.

**Tirones al cruzar celdas (b229, `rutas/celdas.txt`, tope 512 y extracción, una corrida cada uno; `claude-b229-tirones3-1200`).**

| | norte FPS | p99 | oeste FPS | p99 | >100 ms (n+o) |
|---|---:|---:|---:|---:|---:|
| base (dos corridas) | 22,7 y 22,1 | 87 y 86 | 19,9 y 20,0 | 208 y 192 | 43 y 29 |
| `NV_CELL_AHEAD_PRIORITY=1` | 22,2 | 85 | 20,0 | 167 | 37 |
| `NVSW_INDICE_SD=1` | 23,1 | 70 | 20,2 | 147 | 30 |
| `NVSW_PIPELINE_FONDO=1` | 22,3 | 82 | 19,6 | 182 | 36 |
| las tres | 22,8 | 75 | 20,2 | 127 | 31 |
| `NVSW_PREVIA_Z=2` | 22,8 | 82 | 19,8 | 199 | 41 (no adelantó ningún dibujo en esta ruta) |

El índice contesta 3.971 de 4.000 preguntas y la SD pasa de 15,0 s a 0,2 s en total (en varios hilos): el único efecto claro. El resto está
dentro de lo que varía la base. `NV_GRID_STEPS` por variable convierte la corrida en prueba (`play_run_taken_as_test`) y no lee los
ajustes del panel: no comparable; tampoco bajó los cuadros largos.

**Los tirones que quedan ahí no son de celdas:** los envíos lentos duran 51,7, 102 y 151 ms, múltiplos de 3 refrescos. La GPU usa 28 ms por
envío, así que no es carga: con dos imágenes en la cadena la cola espera a que la pantalla suelte una. Hipótesis a medir con
`NVSW_LATENCIA=2` (tres imágenes); lo de la línea «no ayuda» se midió con el tope de 128 memorias, que mandaba.

**Tres imágenes (`NVSW_LATENCIA=2`), medido en b229 con tope 512, extracción e índice: confirma la hipótesis.** Celdas, ABBA
(`claude-b229-imagenes-1236`): oeste 20,19 y 20,09 → 22,91 y 23,14 FPS, cuadros de más de 100 ms 35 y 18 → 8 y 7; norte 23,08 y 22,75 →
23,01 y 23,53. Salón, una corrida cada uno (`claude-b229-imagenes-salon-1300`): salon-90 19,92 → 27,21 (46 → 2), salon-180 19,89 → 20,57,
las otras dos vistas en 29,7. Envíos de 50, 100 o 150 ms: 84, 93 y 110 por corrida con dos imágenes; 1, 0 y 0 con tres. Costo: hasta un
cuadro más entre el mando y la pantalla (lo que buscaba el bloque 166); lo tiene que juzgar el usuario jugando.

**Partida del usuario en b229 (23/12, tope 512, extracción, índice y tres imágenes).** El mando se siente bien con tres imágenes; el menú
rápido funciona. Quedan pocos tirones en exteriores. Lo lento ahora es el hilo principal, no la GPU:

| Lugar | FPS (ventanas de 120 cuadros) | Dibujos | Esperas |
|---|---:|---:|---|
| Casino Vikki and Vance | 14,2 · 15,0 · 15,1 · 15,6; una de 9,6 | 445–1.072 | GPU 0; principal espera 0,1–3 ms (8 en la de 9,6) |
| Calle de Primm | 17–18 | 515–545 | GPU 0; principal 0–3 ms |
| Pelea con hormigas de fuego | 8,4–10,5 | 800–1.057 | principal 0–16 ms |

Captura del casino: un núcleo al 99 %, GPU al 70 %. Falta el perfil del hilo principal ahí. En el casino hay además tirones de 200 a 580 ms
con el hilo de render ocupado 190–680 ms, y sólo 2–3 pipelines nuevas de ~10 ms cada una: el resto no tiene causa en el registro. En
exteriores, dos pipelines nuevas costaron 1.834 y 475 ms.

### El casino Vikki and Vance y el registro en la SD · 23/12, b229

Ruta `rutas/casino-cruce.txt` (tope 512, extracción, índice, tres imágenes), `claude-b229-casino-cruce-1354`, una pasada normal y una con
`NVSW_PERFIL_HOST`: 14,9 y 14,5 FPS cruzando el casino, 15 y 18 cuadros de más de 100 ms, el peor de 1.619 y 1.418 ms en el mismo lugar.
Quieto, `ruta casino.txt`: 16,6 FPS donde guardó el usuario (1.284 dibujos) y de 21 a 27,7 en las otras cuatro vistas (182 a 536).

**Causa de los tirones.** En las ventanas lentas el hilo de render pasa el 59 % en `d3d9_wgpu::say`: cada línea abría, escribía y cerraba
`log.txt` y `aviso.txt` (7 MB, una copia). En el cuadro de 1.619 ms hubo 17 pipelines nuevas, 511 ms en total, y 17 líneas: ~60 ms por línea
la diferencia. **b230** las encola y las escribe un hilo aparte. `NVSW_LOG_DIRECTO=1` vuelve a lo de antes, para comparar.

**Hilo principal cruzando el casino** (inclusivo, escalado a 60 ms por cuadro): dibujar el mundo 27; scripts y tareas después de la IA 9,4;
animación 6,7; jugador 6,3; audio 4,7; esperas 5,1. Los renglones se solapan. Ninguna función propia pasa de 1,1 ms: está repartido.

## Opciones del INI y dibujo del casino (23/12, b229; b231 y b232 en compilación)

**Opciones del INI**, una pasada cada una entre dos referencias, con pool 512, extracción, índice de la SD y
tres imágenes. FPS en movimiento:

| Opción | Casino (cruce) | Exteriores (norte / oeste) | Decisión |
|---|---|---|---|
| referencias | 15,92 y 15,40 | 23,45 / 23,59 y 24,40 / 24,06 | |
| `iNumHavokThreads=2` | 15,51 | — | no mejora: fuera |
| `bTaskletActorSceneGraphUpdates=1` | 16,59 | — | promete (+6 %): repetir |
| LOD de objetos y personajes 1,5 | — | 23,97 / 23,58 | dentro de la variación; queda como opción del menú |
| `fSplitDistanceMult=0.5` | — | 24,11 / 24,52 | dentro de la variación: fuera |

**b231:** el menú rápido aplica en vivo distancias, calcomanías y animaciones en tareas: al guardar con A,
el valor se escribe en el hilo del juego, si en la dirección está la opción de ese nombre. El pasto sigue
pidiendo reinicio. `NV_NATIVE_RENDERER_STATS` cuenta qué propiedad cambió y por qué un dibujo va por el
camino de siempre.

**Costo del dibujo en el casino**, ajustado sobre cuatro informes de `ShadowLight` (estimación): 2 µs por
plantilla, 66 por el camino de siempre y 93 por captura. En la última ventana, por cuadro: 201, 127 y 37.

**b232, luces que titilan:** en la pasada `0x116` (unos 42 dibujos lentos por cuadro) el color de las luces
cambió en 9.136 de 12.625 envíos, y las otras constantes informadas del píxel casi nunca. Tres cambios
en 60 cuadros dejaban el dibujo 300 cuadros en el camino lento. Ahora los colores viajan en la tanda como
constantes de ese dibujo; la posición y el radio siguen pidiendo otra captura. Quedan afuera `0x154`–`0x177`
y `0x244`–`0x24b`, que usan el color para algo más. Cota estimada: unos 4 ms de los 60 del cuadro. Falta
verificar en la consola con `NVSW_ESCENA_COMPROBAR` y comparar contra `NVSW_LUCES_PLANTILLA=0`.
`0x0d0`, `0x132`, `0x0ab` y `0x0e9` cambian también de posición relativa: no las alcanza.

## Capas de traducción y matemática (23/12, b233)

Perfil del hilo principal en el casino (b229, por 60 ms de cuadro, tiempo propio salvo aviso): esperas y
candados 9,2; atómicos y TLS 2,8; llamadas del motor 2,4; x87 1,7; D3DX 1,2; `Mem` 1,3; RTTI 0,9;
DirectSound 0,9; copias y malloc 1,6; tablas hash 0,7. El dibujo del mundo, 27.

- **Producto de transformaciones** (`compose_registers`, 1,97 ms inclusive): `x87_transform_product_store32`
  hace las trece palabras de a cuatro con NEON. Compilado para cortex-a57 son 289 instrucciones contra 610.
  Los tests de la PC prueban el algoritmo, no las instrucciones de la consola: eso lo compara
  `NVSW_MATRICES_COMPROBAR=1` al arrancar.
- **`dynamic_cast`** (1,43 ms inclusive): la respuesta de la búsqueda con herencia múltiple se recuerda (1024
  lugares, sin candado). Con herencia virtual no, porque depende del objeto.
- `NVSW_ATAJOS_233=0` apaga las dos cosas para medir. **Falta medir en la consola.**
- **`end_main_frame`** (1,24 ms) no son mensajes de Windows: es el turno que el juego le pasa al bucle de
  `nvhost` y la espera a que vuelva. El registro ahora da el promedio por parte («bloque 233: pase entre
  cuadros»), con `NVSW_TIRONES` puesto.
- `cursors_at` (0,89 inclusive) sin tocar: el bucle por período es corto y no se ve qué ahorrar sin medir más.

b230 (registro en su propio hilo), casino cruzado / quieto: viejo 15,89/16,95 y 15,89/17,83; nuevo 14,14/17,30 y
16,12/17,90; nuevo con `bTaskletActorSceneGraphUpdates` 16,30/18,14. Los tirones de ~300 ms en que el juego espera
al hilo de dibujo: dos por pasada con el registro viejo, ninguno en las tres del nuevo. Los FPS, iguales. Sin
explicar: diez segundos lentos (85–98 s) en la segunda pasada.

Otros ports: de renut sólo sirve su compilador de shaders (ya usado), el resto es de la Xbox 360. Su PGO con LTO
bajó el hilo principal de Katamari de 9,81 a 5,18 ms. F3NX deja el hilo principal solo en el núcleo 0, el dibujo en
el 1 y Havok, carga y audio en el 2.

## Reflejos del casino (23/12, b234, sin medir)

Con `NV_NATIVE_RENDERER_STATS=2` (b229, cruce), entre 24 y 35 capturas por cuadro salían de «propiedad», sin
límite de repetición y a unos 93 µs cada una (estimado). Dos causas en el código, las dos en `0x244`–`0x24b`:

- La plantilla se comparaba con la distancia exacta a la cámara (+0x34), que cambia a cada paso. El dibujo sólo
  usa el desvanecido que sale de ella (`00b66c40`), 1 hasta la distancia cercana y 0 desde la lejana. Ahora se
  compara ese valor.
- Cualquier cambio de una luz puntual cercana descartaba la plantilla. `0x248` no manda ninguna constante de las
  luces: sólo `c8`, `c14`, `c15`, `c16` de vértices y `c1`, `c27` de píxeles. Si la captura mandó sólo constantes de
  esa lista, las luces puntuales no cuentan. Quedan afuera las propiedades que usan la luminancia de la primera luz.

En el informe, `c1` (donde entra el desvanecido) cambió en 338 de 3.094 envíos de `0x248`. Cota estimada, si las
capturas por «propiedad» son casi todas de estas pasadas: 2 a 3 ms de los 60. **Es una deducción**: qué campo
cambia lo dicen las estadísticas desde la b231. `NVSW_REFLEJOS_PLANTILLA=0` vuelve a lo anterior;
`NVSW_ESCENA_COMPROBAR=N` compara la imagen.

El otro grupo sin plantilla (`vt=010bb230`, unos 30 dibujos por cuadro, 1,4 ms) está en la sección siguiente.

## Carteles, neones y pantallas (23/12, b235, sin medir)

`010bb230` es `BSShaderNoLighting`, no `Lighting30` (`010ba0f8`), como decía acá antes. Iba siempre por el camino
común porque la extracción sólo aceptaba las funciones de `ShadowLightShader`. Con la b235 usa plantillas en las
pasadas `0x42`–`0x51`. Lo que hizo falta:

- Tres constantes que cambian con la cámara y el hilo de dibujo no rehacía: `c8` (mundo menos el origen de la
  cámara), `c36` (mundo por vista, sólo `0x4a`–`0x51`) y `c41` (dirección de la cámara). La vista y la dirección
  viajan con cada cuadro.
- Una firma propia. Esta propiedad mide 0x80 bytes, y la firma común lee texturas en +0xa8, fuera de ella. Entran
  el color y la escala del material, HDR, textura, bordes, `falloff` y la niebla.
- La niebla ya no se rehace en este shader: sus filas no coinciden con las comunes. Si cambia, se captura de nuevo.

Siguen por el camino común: partículas (`0x52`–`0x57`), `0x2dc`–`0x2ef`, piel, controladores, texturas que se
desplazan y plantilla de recorte (*stencil*). Un color que cambia en cada cuadro termina en «luz inestable», como
antes. Cota: de 1,4 ms a unos 0,1. `NVSW_CARTELES_PLANTILLA=0` lo apaga; `NVSW_ESCENA_COMPROBAR=N` compara cada constante.

## Un solo candado para pedir memoria (23/12, b236, sin medir)

`malloc` de newlib tiene un candado para todo el proceso. Perfil del casino (b229, por 60 ms de cuadro, inclusivo de
`rmutexLock`): hilo principal 2,23 ms, render 1,46 y el hilo 14 del perfil 1,51. En el principal piden sobre todo
`resort_lights`, `blend_values`, la extracción y `set_voice_state`. Ya estaba anotado como pendiente (~1 ms).

`crates/nvswitch/src/bloques.rs`: cada hilo guarda los bloques de hasta 2.040 bytes que suelta (tope 512 KiB) y los
vuelve a dar; lo que sobra pasa por lotes a un depósito común, porque lo que pide el principal lo suele soltar el de
render. Los bloques siguen siendo de `malloc`, del tamaño que newlib daría igual. Nunca espera: si el depósito está
ocupado va a `malloc`. No alcanza a lo que piden deko3d y libnx desde C. Cota: 2 ms del hilo principal.

Probado en la PC con ocho hilos cruzándose bloques; **falta la consola**. `NVSW_BLOQUES=0` lo apaga. Con
`NVSW_TIRONES`, la línea «bloque 236» cuenta cuántos pedidos chicos siguen yendo a `malloc`.

En el mismo perfil, `switch_mode` (3,7 ms) es la espera al hilo de render, congelado por el registro en la SD: la
b230 lo sacó, así que no es un blanco. El audio (4,7 ms) en su propio hilo ya se probó y no sirvió.

## Tirones cuando aparece un personaje, y builds que mueren (23/12)

**Personajes.** En las mediciones b220–b230 (sin contar `b222-ideas-0428`), de 45 tirones en que el principal espera más
de 80 ms en `0086e650`, 41 son del cuadro en que termina de cargar un `QueuedCharacter` (`01016cec`) y entran 19
cuerpos de Havok. El tirón dura unos 200 ms; el principal espera 150–210 a los hilos de tareas de la IA, que piden
unos 13.400 bloques del juego. Se repite en el mismo punto de la ruta de celdas. Sospecha sin confirmar:
`init_animation`, que arma todas las secuencias del personaje. El perfil de b216 no pasa por ese punto. Se mira con
`guiones-claude/perfil-personajes.sh BUILD` (hilos 5, 20, 21, 30 y 31).

**CI.** `engine-typed` llega a 32 GB entre RAM y swap en una máquina de 16; 11 de 14 fallas revisadas son «lost
communication». Aplicado en `switch-b174` (`d60374aa4`): `--memory=13g --memory-swap=40g` en el `docker run`, para que el
agente de GitHub conserve memoria. A comprobar desde la b237: las builds b233 a b236 arrancaron antes.

El «PÁNICO» del arranque en todos los registros es la prueba de desenrollado de la etapa 1, a propósito.

## Cola de obstáculos, `fmod` y el comprobador (23/12, b237, sin medir)

**Perfil de la b230 en la ruta de celdas (`claude-b230-personajes-1658`).** El tirón al aparecer un personaje salió dos veces (243 y 211 ms,
el principal esperando 188 y 160 en `0086e650`). `init_animation` **no** es la causa: corre en el hilo de clonado de fondo (el 21), no en los
de IA. Tampoco lo es `tes_running_cell_tests` (es de un comando de depuración). La causa sigue sin saberse: `perfil-tiron.sh` toma muestras de
los hilos 31 y 32 sólo en ventanas de menos de 17 FPS.

Dos costos seguidos en `sequence_2` (hilo 31):
- **`fill_obstacle_from_node`, ~1,3 ms por cuadro.** `006c45e0` revisa entera su cola en cada vuelta y deja adentro lo que todavía no sirve
  como obstáculo, así que vuelve a recorrer su árbol cada vez. b237 (`obstacle_wait.rs`) lo saltea 1, 2, 4 y 8 vueltas; lo nuevo se mira
  siempre. Diferencia con el original: un objeto rechazado que pase a servir se agrega hasta 8 vueltas después. `NVSW_COLA_OBSTACULOS=0` lo
  apaga; con `NVSW_TIRONES` sale `[obstaculos]` con cuántos hay en la cola (también apagado, para comparar).
- **`ci_fmod`, ~0,24 ms.** Armaba una lista en memoria por llamada. Con operandos y resto normales va directo (`NVSW_FMOD_DIRECTO=0`).

Son techos en ese hilo; el principal no siempre lo espera.

**Comprobador de plantillas.** Primera corrida en la consola (b235, casino, 40.000 dibujos): matrices iguales en 120.507; 121 filas distintas,
sin texturas ni modelos entre las 60 mayores. Mezclaba valores que el dibujo no usa. b237 deja afuera la mezcla y la prueba de alfa apagadas en
los dos, y marca `(no puesto)` lo que el dibujo normal no escribió. A mirar: `AmbientColor` 0,16 contra 15,16 en `0x248`/`0x24a`,
`EmittanceColor` en `0x0c9` y el orden de las luces.

**CI:** la primera build con el límite de memoria terminó en 28 min. b234 y b236 se cayeron por el runner sin él y se relanzaron.

## b235 en el casino, y la causa del tirón de los personajes (23/12)

**Casino (`claude-b235-dibujo-1710`, cruce, una pasada por variante salvo la completa):** b230 15,9 y 16,1 FPS; b235 20,1 y 19,9. Sin carteles
19,5; sin atajos de la b233 18,6; sin carteles, reflejos ni luces 17,4. La b230 no está intercalada con la b235. Falta decidir si las
diferencias del comprobador se ven.

**Tirón al aparecer un personaje: es su camino, recalculado en el momento (`claude-b235-personajes-1737`).** Muestras de `sequence_2` sólo en
ventanas de menos de 17 FPS: `update_actors` → `actor_mover::update` → `rebuild_handler` (`009dd2d0`) → `check_path_from` (`006d5420`) →
suavizador (`smoother_pov`). De las 145 muestras de `rebuild_handler` en toda la ruta, 134 caen ahí, unos 370 ms; el principal esperó 178 y
172 ms en `0086e650`. En la b230 hay casi las mismas (144). Pasa cuando el personaje cambia de nivel de proceso.
`bBackgroundPathing=1` ya está puesto, pero esta comprobación no pasa por esa cola: se hace en el hilo de IA y el principal la espera.
Salidas a estudiar, sin elegir: pedirla por la cola de fondo como un camino nuevo, o abaratar el suavizador (`connect_range`,
`triple_check_segment`). En esa ruta quedan otros tirones con otra causa: 372 ms durmiendo, 276 ms por el candado de `004538e0`.

**b238 (`NVSW_CAMINO_FONDO=1`, apagado, sin medir):** en `rebuild_detailed_handler`, en vez de comprobar y suavizar el camino viejo en el
momento, se borra el manejador, se pone el origen del pedido donde está el personaje (`006e29f0`) y se arranca como cualquier destino nuevo
(`009db090`), que lo encola en el hilo del `PathManager`. El personaje queda quieto hasta que llega. Sólo pedidos de tipo 0 y con el jugador
despierto. Con `NVSW_TIRONES` sale una línea `[camino]` por personaje, también apagado. A mirar: que `take_path` no vuelva a suavizar (pasa si
el camino llega sin su segunda lista), que nadie quede parado y que `PathManager` no se atrase. `perfil-tiron.sh` sirve para comparar.

## Lo que una plantilla no seguía (b239, 23/12)

La primera pasada de la b237 en el casino, con el comprobador que ya no cuenta los registros que el dibujo normal
no puso (`NVSW_ESCENA_COMPROBAR=20`, 136.000 dibujos), dejó diferencias de verdad en los dibujos por plantilla:

- **Luces de un objeto que se mueve** (`LightData`, `PSLightPosition`): el juego pasa cada luz al espacio del objeto en
  cada dibujo (`geometry::lights_now`). La plantilla las dejaba como en la captura, así que un sombrero o un arma
  (sin piel propia) quedaban iluminados desde donde estaban antes de girar.
- **Matriz de los reflejos** (`ObjToCubeSpace`, pasadas 0x244 a 0x24b): es la del mundo menos la cámara; cambia
  también con un objeto quieto, al moverse la cámara.
- **Centro del objeto** (`BoundWorldCenter`): también es menos la cámara.
- **Desvanecido por distancia**: va en la cuarta palabra de las luces direccionales y, en las pasadas 0x154 a 0x177,
  en los colores.
- **`Toggles`**: el verde (hay niebla) y el azul (brillo del material) no estaban en la firma.

No son errores: `EmittanceColor` en 0x0c3 a 0x0d6 y el `AmbientColor` de un reflejo sin luz direccional. El dibujo
normal tampoco los calcula ahí; sube lo que dejó el dibujo anterior.

La b239 sigue los tres primeros sin volver a capturar (`draw/moved.rs`, `bound_vs_reg`, `DYN_WORLD_3_ROWS`) y suma
los otros a la firma. `NVSW_PLANTILLA_SIGUE=0` la deja como antes. Falta medirla: hasta entonces los FPS de la b234 y
la b235 en el casino son provisorios. Con `[escena]`, `objetos movidos` cuenta los dibujos que rehacen sus luces.

## b238 afuera, traba al arrancar y Skyrim otra vez (23/12, noche)

**b238, ruta de celdas** (`~/fnv/medidas/claude-b238-camino-1954`, norte / oeste): apagado 26,49 / 26,90; `NVSW_CAMINO_FONDO=1`
27,20 / 27,50; apagado 26,77 / 26,63. Falta la cuarta pasada. b229 daba 23,5–24,5 en la misma ruta. Los pedidos salen «de fondo» y el tramo
oeste tuvo 2 cuadros de más de 100 ms en vez de 4; el peor sigue en ~256 ms. Una sola pasada encendida: falta repetir.

**Traba al arrancar.** 2 de 5 arranques de la b238 quedaron en negro sin presentar un cuadro (`claude-b238-camino-1937`, copia en
`traba-arranque-b238-1938`, y la pasada 4 de `…-1954`). `start.txt` termina en «8o.2 hilo de main creado» y se crean 4 hilos después de armar el
mando, contra 8 o 9 en los arranques buenos: es antes de abrir deko3d. No es nueva: `perfil_host` anota lo mismo en una corrida de b200, así
que no la trajeron b236 ni b238. Causa sin encontrar. `ruta.py` corta a los 120 s sin cuadros. El «PÁNICO» del principio del registro es
la prueba de desenrollado y sale siempre.

**Skyrim** (portátil, 1020/384 MHz, exterior de noche sin gente, `~/fnv/medidas/skyrim-1223`, 16 lecturas quieto y 16 girando la cámara): 30,0 FPS en
31 de 32 lecturas (29,7 la otra). Núcleos 0/1/2, con el sistema incluido: 45/41/41 % quieto y hasta 58/52/52 % girando, o sea ~42 y ~54 ms de CPU por
cuadro. Se reparten casi igual: ningún hilo queda solo con el cuadro. GPU 43–88 %.

**Skyrim en un interior** (`~/fnv/medidas/skyrim-1223/interior`, establos de Carrera Blanca, dos personas cerca, diálogo abierto, 16 lecturas): 30,0
FPS siempre; núcleos 0/1/2 a 26/20/20 %, sistema incluido: ~22 ms de CPU por cuadro. GPU 23–63 % a 384 MHz. Es una sala chica: no equivale
al casino.

## b239 en el casino (23/12)

`~/fnv/medidas/claude-b239-general-2027`, cruce / quieto: con las plantillas siguiendo 20,15 / 23,53 y 20,17 / 23,95; con
`NVSW_PLANTILLA_SIGUE=0` 20,89 / 23,56 y 20,99 / 23,74. Seguir las luces cuesta ~0,8 FPS cruzando y nada quieto. Con el comprobador 19,33 / 20,93.

**Comprobador** (46.000 dibujos; la b237 comparó 136.000): ya no salen `ObjToCubeSpace`, `BoundWorldCenter` ni la w del desvanecido, y las luces
de los que se mueven quedan dentro de la tolerancia. Las filas «(no puesto)» son registros que el dibujo de siempre no escribe. Quedan dos por mirar:
`Toggles` verde (hay niebla o no), 375 dibujos: la firma mira `fog_index` antes de que el dibujo lo ponga, sin confirmar; y `LightData[1]` en la
pasada 0x132, 371. Juntas, 1,6 % de lo comparado. `EmittanceColor` y `AmbientColor` siguen siendo restos de otro dibujo.

## La traba al arrancar: el sonido (23/12)

`stderr.txt` de la consola, 347 arranques: tres con `audoutInitialize failed (0x0000e401)` (índices 181, 336 y 340: b200 y dos de la b238), y son los
tres que nunca presentaron un cuadro. Ninguna falla de sonido siguió de largo y ninguna traba tuvo el sonido abierto. `start.txt` ya lo decía
(«8h.1 audout no arrancó»). En esas corridas la ventana hija es 0xb8 y no 0xc0: el hilo de sonido del juego no llegó a pedir sus dos recursos.

- `start_device` guardaba el primer «no» para toda la corrida; `dsound` contestaba entonces `DSERR_NODRIVER` y el juego no llegaba a `CreateDevice`. Dónde
  espera exactamente no se vio (las pilas de la b240 lo dirían); por qué falla `audoutInitialize` (0xe401 = kernel 114, handle inválido) tampoco.
- **b241**: cinco intentos con 50 ms entre uno y otro; si ninguno abre, el juego igual tiene placa, el hilo del sonido tira la mezcla a ritmo real y prueba cada
  2 s. `NVSW_AUDOUT_FALLA=N` da por fallidos los primeros N, para reproducirlo. Probado en la PC con libnx simulada; falta la consola.

**`_reent` compartido** (también b241, hallado en el mismo repaso; sin prueba de que cause esta traba): la tabla de `compat.rs` repartía un `_reent` por página
de TLS de 0x1000, pero el kernel pone ocho hilos por página (regiones de 0x200). Hasta ocho hilos vivos compartían `errno` y `deviceData`, y cada hilo nuevo los
ponía a cero. Ahora es uno por región.

## b239 al aire libre (23/12, noche)

`~/fnv/medidas/claude-b239-camino-2141`, ruta de celdas, norte / oeste: normal 26,87 / 26,32 y 26,33 / 26,74; `NVSW_CAMINO_FONDO=1` 26,45 / 26,56 y
26,93 / 26,73. Igual velocidad. Cuadros de más de 100 ms: 7 y 4 contra 4 y 2; el peor 425 y 317 ms contra 305 y 318. Con las dos pasadas de cada una no
alcanza para encenderlo por omisión.

## Qué dibujos cuestan en la extracción (`escena.txt` de la b239, casino, sin seguir luces)

Ajuste sobre los cinco tramos: ~5 µs por dibujo con plantilla, ~80 µs por cada uno capturado de nuevo o «de siempre». En el peor tramo, 100 de 472 dibujos se
llevan ~8 de 10 ms. Los de siempre son casi todos «luz inestable»; las capturas, por propiedad: alfa (+28), desvanecido (+2c), distancia (+34). Los
que tienen esqueleto van por `render_skinned` y no se cuentan acá. Orden: seguir alfa y desvanecido; luces inestables; contar los esqueletos.

### Los hilos de «qué se ve» duermen al esperar · b242 · Claude · 23/12

`NV_PAR_RENDER=1` daba 1,0 FPS en b207. En `Split::work` y `Split::wait` (`culling/par.rs`), los
ayudantes y el hilo principal esperaban girando con `yield_now`. El juego original espera estas
tareas en semáforos (`mtrenderingsystem_o2_variant.cpp` de fnv_decomp): sus hilos duermen.

- **b242:** las dos esperas duermen en una señal (`Split::bell`), que suena al agregar tareas, al
  terminar la última y si un hilo se corta. El grupo de ayudantes (`real_threads.rs`) ya dormía.
- **Probado en la PC** con la sincronización sola: 412.612 repartos, 14,4 millones de tareas
  anidadas y 36.776 fallas provocadas, sin trabas. Falta la consola: que el giro sea la causa del
  1,0 FPS sigue siendo una sospecha.
- Sigue apagado si no se pide: el valor por omisión exige 8 procesadores lógicos.
- **Por medir:** `NV_PAR_RENDER=1` con `NV_PAR_RENDER_THREADS` 1 y 2; `bMTRendering=1` otra vez,
  ahora con las plantillas (la medición del 7 de diciembre es anterior), y las dos por separado.

Núcleos por omisión en el juego (hilos de hardware de la 360, dos por núcleo): dibujo 0 y 1, IA 3 y
4, física 4, 4, 4, 5, 5, 5. La IA corre mientras se dibuja el mundo; el port ya lo hace.
NVForever separa juego y dibujo porque es un motor nuevo sobre Bevy; su paso de física aparte está
hecho y sin medir. No hay código suyo para traer.

**b241, arranques (23/12, `claude-b241-arranque-2214`):** 13 de 13 llegan al juego. Con el sonido
fallando 3 veces abre en el intento 4; con 8, en el 9, con el juego en marcha; si no abre nunca, el
juego sigue mudo. Diez normales: 22,06 FPS (21,6–22,4) quieto en la partida de prueba.

### Una luz que se mueve no rehace el dibujo · b243 · Claude · 23/12

Desde la b239 las filas de luz se recalculan si se mueve el objeto; si se movía la luz, el dibujo se
capturaba de nuevo y a la tercera vez en 60 cuadros quedaba 300 cuadros en el camino de siempre
(«luz inestable», ~80 µs por dibujo contra ~5).

- **b243:** el lugar y el radio de las luces puntuales salen de la firma (`place_sig`) y las filas se
  rehacen con `moved_light_rows`. Sólo si todas las filas se siguen; si no, captura como antes.
  `NVSW_LUZ_MUEVE=0` vuelve a lo anterior.
- `escena.txt` dice ahora qué cambió en cada captura por luz (lista o direccional, material o niebla,
  color sin fila, lugar sin fila, objeto movido sin fila, sol). Todavía no se sabe cuál pesa más.
- Alfa (+28) y desvanecido (+2c) quedan para después: además de la constante cambian la mezcla
  (`set_blend_of`), así que no alcanza con mandar una fila.

**b241 contra b239 en el casino** (`claude-b241-casino-2300`, cruce / quieto): b241 20,09 / 23,83 y
19,95 / 23,92; b239 20,62 / 23,97 y 19,29 / 23,56. Igual velocidad.

## Revisión del proyecto en tres pasadas · Claude · 23/12

**Errores.** `bloques.rs`, `obstacle_wait.rs`, `paquete.rs`, `par.rs` y los cambios de `extract.rs` se releyeron sin encontrar fallas de
funcionamiento (b242 y b243 siguen sin medir).

- La línea «bloque 118: pozo de chunks 0, espera sin candado false» de `log.txt` es falsa: `wgpu-dk/src/lib.rs:127-133` devuelve valores
  fijos del puente anterior. Lo que vale se lee en `wgpu-dk/native/bridge.c:44-68` y sí se aplica.
- «pipeline gráfico #1 sin crear: UAM rechazó el GLSL» sale en casi todos los registros guardados (375 líneas). Falta saber qué shader es
  y qué deja de dibujarse; el aviso no lo dice.

**Lo que se pasó por alto.**

- **El tiempo de cuadro depende poco de la cantidad de dibujos.** b239/b241 al aire libre, unos 15.000 cuadros: mediana de 33 ms con
  100–300 dibujos, 35,8 con 300–500 y 40–41,6 con 500–700. En el casino, 0,019 ms por dibujo sobre una base de 36,6 ms (r² 0,44).
  Es una correlación entre escenas distintas, no un experimento.
- **Reparto del hilo principal** (b229, casino, 60 ms; los renglones se solapan): dibujo del mundo 27,3; scripts y tareas tras la IA 9,4;
  animación 6,7; jugador 6,3; audio 4,7; esperas 5,1. Principal ocupado 87 %. b235 bajó el total y no hay perfil posterior.
- **La memoria a 1600 MHz no tiene medición registrada.** `NVSW_GPU=460m` existe desde el bloque 135: es un perfil de portátil del
  sistema (0x92220007), con CPU y GPU iguales a las de hoy. Decide el usuario.
- El hilo principal del juego corre con la misma prioridad (0x3b) que los demás y cambia de núcleo. No se midió con el código actual.

**Orden propuesto.** 1) perfil limpio de b241; 2) `NVSW_GPU=460m` si el usuario acepta, y prioridad del principal; 3) b243 y b242; 4) fase B
(dibujo del cuadro N mientras corre la lógica de N+1): es el único bloque del tamaño que falta. Los prototipos 42–43 y 63–67 fallaron por
estado compartido y porque el ayudante tardaba el doble sin dibujo nativo; las plantillas de extracción cambian ese punto de partida.

### Un objeto que se desvanece no rehace el dibujo · b244 · Claude · 24/12

Perfil del casino con la b241 (`claude-b241-perfil-casino-2349`, hilo 6, llevado a 50 ms; inclusivo, se solapan): dibujos 16,1 ms, de los que
12,4 siguen en el camino de siempre (`render_pass_reference`); esqueletos 5,5; visibilidad 4,4; audio 4,4; con piel (`render_skinned`) 3,1.

La plantilla se comparaba con el alfa (+28) y el desvanecido (+2c) exactos, así que un objeto que aparece o se va se capturaba de nuevo en cada
cuadro (~93 µs). En los dibujos de `ShadowLightShader`:

- el desvanecido sólo decide si hay mezcla (`accumulator::set_blend_of`, menor que 1); su valor no va a ninguna constante;
- el alfa decide lo mismo y además es la cuarta palabra de la fila `011fa0c0` (`geometry::ambient_emittance`).

**b244:** la plantilla compara si hay mezcla y no los valores, y el alfa nuevo va con el dibujo (`ONLY_ALPHA`: sólo la cuarta palabra; el color
de la fila es de la plantilla). Se captura como antes si la fila no es el alfa solo (`0x244`–`0x24b`, modo 8, ambiente blanco, `0xfc`/`0xfd`) o
fue a otro lado, y en los carteles. `NVSW_ALFA_PLANTILLA=0` lo apaga; `escena.txt` cuenta «alfa seguido». Pruebas de la PC: la regla suelta y
las cinco de `native_scene`. **Falta la consola:** `NVSW_ESCENA_COMPROBAR=20` y velocidad.

### Los personajes con esqueleto por plantilla · b245 · Claude · 24/12

**La b244 no se compila sola:** tenía dos líneas en un orden que Rust rechaza (`E0502` en `extract.rs`). Se canceló su CI (51497082808) y su cambio
sale por primera vez en la b245.

**Estadísticas de la b242 en el casino** (`escena-b242.txt`, una pasada, tramos de 300 cuadros). En los tres tramos pesados el sombreador de luces
(`010af2f8`) cuesta 8,1 a 11,3 ms por cuadro: 290 a 396 dibujos por plantilla, 26 a 51 capturas y 58 a 88 de siempre. De las capturas por
propiedad, el alfa y el desvanecido son 10 a 34 por cuadro (b244); los de siempre son casi todos por "luz inestable" (b243). Los personajes con esqueleto
no figuraban: pasaban de largo sin contarse. En el perfil de la b241 eran 3,1 de 50 ms.

**b245:** un dibujo con piel es una plantilla por parte (`draw/skinned.rs`, `SkinDraw`, `SkinHit`).

- Los vértices salen de los huesos en el mundo menos el origen de la cámara, así que cámara, luces y sombra se siguen como las de un objeto sin girar puesto
  en ese origen. Sólo el ojo usa el lugar y la escala propios (`eye_rows`).
- Los huesos se leen de las matrices que `bone_matrices` arma una vez por cuadro y van con cada dibujo, tres filas por hueso.
- Una parte puede usar los huesos de la primera dibujada de su tanda (miembros cortados): `skinned::drawn`, comparado con el bucle original en
  todas las combinaciones de hasta 5 partes.
- Siguen por el camino de siempre: mallas sin empaquetar (caras que se mueven), otros sombreadores, pasadas `0x10..0x13` y `0x230..0x233`, y lo que
  mande una constante que no se sabe seguir (no se reintenta en 300 cuadros).
- `NVSW_PIEL_PLANTILLA=0` lo apaga. En `escena.txt`: "con piel" y los motivos "piel: ...".

**Probado en la PC:** 13 de 13 pruebas de `extract.rs`, `moved.rs` y `skinned.rs` en un banco con piezas de reemplazo (`~/.cache/banco-extract`: revisa tipos y
préstamos sin compilar `engine-typed`), y 5 de 5 de `native_scene`. **Falta la consola:** `NVSW_ESCENA_COMPROBAR=20` (compara sólo la primera parte), captura de
personajes y tiempo contra `NVSW_PIEL_PLANTILLA=0`.

### Las luces que se funden y los reflejos según la distancia · b246 · Claude · 24/12

La b246 contiene la b245, cuya CI (51498679046) se canceló para no compilar dos veces lo mismo.

**Corrección:** la b243 no resuelve todos los "luz inestable" del casino. Las pasadas `0x154` a `0x177` guardaban sus luces enteras en la firma, así que cualquier
parpadeo o movimiento volvía a capturar. En el tramo del cuadro 900 de `escena-b242.txt`, `0x172`, `0x15a`, `0x166` y `0x16c` son 28 de los 58 dibujos de siempre.
El resto (`0x132`, `0x0d0`, `0x0c9`...) sí es de la b243.

- **Luces:** esas pasadas multiplican el color de cada luz por el desvanecido del objeto (`light_setup`, slot `+0x10c`). Ahora el color va con el dibujo ya
  multiplicado y el lugar se sigue como en las demás. Con una luz direccional en la lista, el desvanecido sigue en la firma; con una clase de desvanecido
  propio, todo queda como antes.
- **Reflejos (`0x244` a `0x24b`):** la distancia sólo llega a la cuarta palabra de la fila de ambiente (alfa por desvanecido); va con `ONLY_ALPHA`. Eran 4 a 7 capturas
  por cuadro. Los que además multiplican por la luminancia no se siguen: la fila no coincide al capturar.
- `NVSW_FUNDIDO_PLANTILLA=0` apaga las dos cosas. Banco: 13 de 13. **Falta medir** contra el interruptor y con `NVSW_ESCENA_COMPROBAR=20`.

### `Lighting30` por plantilla · b247 · Claude · 24/12

La b247 contiene las b245 y b246, cuya CI (51499067308) se canceló para no compilar tres veces lo mismo. En el casino son 1,4 a 4 dibujos por cuadro, 0,2 a 0,6 ms.

El relevamiento de la b229 (`claude-b229-ini-casino-1420/escena.txt`) dice qué mandan las pasadas `0x181` y `0x190`: matriz (vs c0), niebla (vs c44), ambiente
(ps c0), ojo desde el objeto (ps c1), emisión (ps c2), material (ps c3) y luces (ps c20: una fila con la cantidad y después color y lugar de cada una).

- **Siguen al dibujo:** ojo, colores y lugares de las luces. Son las mismas cuentas de b232, b239 y b243, con las filas salteadas de a dos.
- **En la firma:** emisión, texturas, material, niebla, umbral, modo, y dirección y alfa de la direccional. Van en la firma de luces: si cambian seguido
  (afuera, con el sol), el dibujo vuelve al camino normal en vez de recapturar sin parar.
- **Quedan como antes:** otras pasadas, dibujos con piel, luz oscurecida (`+0x6c` menor que 1), plantilla de recorte activa, modos 8, 10 y 15, y listas que no sean
  una direccional y después puntuales. Una captura que manda una constante no prevista se descarta y no se reintenta por 300 cuadros.
- Los métodos de la clase se comprobaron en la tabla `010ba0f8` del ejecutable.
- `NVSW_LUZ30_PLANTILLA=0` la apaga. Banco: 15 de 15. **Falta medir**, con `NVSW_ESCENA_COMPROBAR=20` primero: nada de esto corrió en la consola.

### La traba al arrancar: es el soporte de SaltyNX, no el sonido · b248 · Claude · 24/12

**Corrige lo escrito en «La traba al arrancar: el sonido» y el «corregida» de la b241.** La b241 se trabó en la pasada 4 de `claude-b242-visibilidad-0029`
(copia en `~/fnv/medidas/traba-b241-1224`), con el sonido fallando de verdad (0xe401) hasta el final del registro.

- **Dónde:** el hilo principal espera `CreateDevice` y el de dibujo está en `nvInitialize` -> `_nvCleanup` -> `tmemWaitForPermission`. Tampoco contestaron los
  sensores ni los relojes: fallaron todos los servicios. El sonido era sólo el primero en notarse.
- **Causa probable:** `dkp_overlay_poll` (b196) hacía `smExit()` y `smInitialize()` cuando SaltySD y `sm:` contestaban 0x10801 (sin sesiones libres). Si la vuelta se
  niega, el proceso queda sin administrador de servicios y todo da 0xe401, handle inválido.
- **Evidencia:** en los registros guardados con la línea `[overlay196]`, 222 arranques con rc=0x0 llegaron al juego y los 4 con rc=0x10801 se trabaron (b200, dos de la
  b238 y la b241). No se vio fallar `smInitialize`; se deduce. Tampoco se sabe quién agota las sesiones.
- **Arreglo:** no se suelta más esa sesión. Sin compilar ni probar. En versiones anteriores: `NVSW_SALTYNX=0`; sin elegirlo, viene apagado.
- Por qué 13 de 13 no lo vio: es cerca de 1 de cada 50, y la falla provocada sólo simulaba la del sonido.


### Reparto entre núcleos en el casino con la b242 · Claude · 24/12

- **Esqueletos** (`NV_PAR_BONES=on`, 2 hilos; `claude-b242-esqueletos-0010`, dos pasadas de cada una): sin diferencia fuera del ruido en los últimos tres tramos
  (+9,6 % con otra cantidad de dibujos, -0,2 % y -1,4 %). Queda apagado.
- **Visibilidad** (`NV_PAR_RENDER=1`, 2 hilos; `claude-b242-visibilidad-0029`): caminando 2,13 y 2,71 FPS contra 20,69 de la única pasada de base. Queda apagado.
  Descarta que el giro de las esperas explicara el 1 FPS de la b207: la b242 lo sacó y sigue unas 8 a 10 veces más lento. Causa sin encontrar.

### El terreno lejano asoma sobre el cercano · b248 · Claude · 24/12

Visto por el usuario jugando con la b241 cerca de la estación de guardabosques Alfa (`~/fnv/medidas/partida-usuario-1224`, fotos 001, 002 y error-a): parches
lisos de bordes rectos en el suelo, que después se fueron solos.

- **Causa:** el terreno lejano (pasada `0x230`) recibe en la constante de vértices `HighDetailRange` (c12, memoria `011fa2e0`) la zona que tapa el terreno cercano.
  `geometry::vertex_entry_16` la hace con el centro de las celdas cargadas (`011f95f4`) **menos la cámara**: cambia a cada paso. La plantilla la dejaba como en la
  captura, así que el terreno lejano se escondía donde estaba el jugador antes y asomaba donde está ahora. El nombre, el registro y la memoria se leyeron del ejecutable.
- **Arreglo:** esa fila va con cada dibujo. En la firma de `0x230` entran además los dos valores propios del pedazo (`+0x94`, `+0x98`), que tampoco estaban.
- Un primer intento (`4be815156`) culpaba a `setups::land_values`; no era eso y se retiró.
- Banco: 16 de 16. **Falta verlo en la consola**, caminando varias celdas al aire libre.
- Afecta a toda versión con `NV_NATIVE_RENDERER=1`, también b241 y b247.

**Corrección (b249): el arreglo de la b248 estaba mal.** El usuario la jugó el 24/12 y los parches siguen (video, `~/fnv/medidas/partida-usuario-b248`).
`SLS2002.vso` compara `HighDetailRange` (c12) con la posición del pedazo (`ObjToCubeSpace`, c8–c9), también tomada desde la cámara, y la plantilla deja
c8–c9 como en la captura. La b248 movía sólo c12 con la cámara: se desajustaba al caminar; antes, sólo al cambiar las celdas cargadas. Ahora el rango se
hace con las celdas de hoy y **la cámara de la captura** (`CachedDraw::range_camera`). La prueba repite la cuenta del shader. Sin compilar en el CI ni ver en consola.

### Oclusión ambiental en la Lite · 24/12

Misma partida: encendida desde el menú rápido en la presentación 4501, a la misma cantidad de dibujos (~465) bajó de 26 a 9–14 FPS y la cola pasó de 5 a
50–99 ms. Con otra vista, 19–20 FPS hasta el final. Es un agregado de nv-rs, no del juego original. Quedó guardada en `settings.ini`.

### Quién tiene la memoria · 24/12

Partida del usuario con la b248 (5 minutos): libre 1225 → 384 MiB de 3011. Con el registro se explica esto del uso final (2627):

| Dueño | MiB |
|---|---:|
| Ventana de memoria del juego (`mem.rs`, `LOW` 1 GiB + `HIGH` 32 MiB), apartada entera al arrancar | 1056 |
| Texturas | 196 |
| Espejos de lectura (`Device::kept`): copia de cada nivel por si el juego la relee | 170 |
| Búferes y su copia | 121 |
| Sin explicar | ~1080 |

- De los ~840 MiB que creció, texturas, búferes y espejos son ~420. El resto no tiene dueño conocido.
- **b250:** `memoria_por_duenio` escribe cada 600 cuadros lo de deko3d (`dkp_live`), los sonidos guardados y hasta dónde llegó la ventana del juego.
- **Candidatos, después de ver esos números:** no guardar el espejo de las texturas comprimidas y releerlas de la GPU si el juego las pide
  (`d3d9device::stage` corta el programa si no puede leer, así que tiene que ser seguro); achicar la ventana de 1 GiB sólo si sobra (con 768 MiB murió la b143).

**Espejos de lectura en la GPU · b250.** `NVSW_ESPEJOS=gpu`: un nivel comprimido (DXT) ya no se guarda dos veces; si el juego lo relee, se copia de la GPU
(`Device::read_blocks`). Espera a la GPU, así que una lectura cuesta un tirón: el registro cuenta cuántas hay («niveles comprimidos releídos»). Si la copia falla,
el nivel va en cero con aviso, en vez de cortar el programa. `NVSW_ESPEJOS=comprobar`: guarda como siempre y compara el primero de cada formato y tamaño.
Sin la variable, todo como antes. En la PC (Vulkan): los tres modos iguales en DXT1, DXT3 y DXT5 hasta 1×1, y 102 de 102 pruebas del crate.
**Orden en la consola:** primero `comprobar` y ver «0 distintas»; recién después `gpu`.

**Meta de calidad (el usuario, 24/12): el perfil medio de PC.** Primero combate y memoria. Después, de a uno y midiendo: anisotrópico 8x, árboles, pasto, sombras y reflejos.

### Cierre por memoria jugando con la b241 · Claude · 24/12

A los 24 minutos de partida el proceso terminó en `rust_oom`: `sin memoria: pedi 9572282 B`, cuadro 31718. Pila: `bsaudiomanager::update_sound` →
`game_sound::sound::copy_buffer` → `Unlock` de `dsound.rs` → `Mem::bytes`. Registros en `~/fnv/medidas/partida-usuario-1224/cierre`.

- El latido anterior (cuadro 31396) daba 568 MiB libres, y en toda la partida el mínimo fue 445. **Lo probable es fragmentación** (ningún pedazo seguido de
  9,5 MB); no está comprobado, porque `mallinfo` da el total libre y no el pedazo mayor.
- `dsound.rs` guarda un sonido entero varias veces (la ventana, `samples` y los datos de la voz), y cada copia pide su bloque seguido.
- La reserva de 64 MiB ya se había devuelto antes del primer cuadro, así que no había nada que soltar. El «vivos 0 B» de esa línea tampoco cuenta nada.
- **Propuesto, sin hacer:** una copia compartida entre `samples` y la voz; si no hay memoria para un sonido, que no suene; decir el pedazo libre mayor.
- **Las corridas no lo iban a encontrar:** en `claude-b241-casino-2300` el mínimo libre fue de unos 800 MiB. Hace falta sesión larga y cambiar de zona.

### Combate en las corridas · Claude · 24/12

`ruta-combate.txt` (en `~/fnv/medidas/guiones-claude`): pelea chica en Goodsprings, seis hormigas de fuego en El Dorado, pelea de 16 con granadas y una carga al
final. Cada una con su tramo de antes. Leída por `ruta.rs` en la PC (57 pasos); **sin correr en la consola**. El tope de nivel se baja en esa corrida porque el
menú de subir de nivel la cortaría. Las peleas no salen iguales: comparar varias pasadas y mirar los percentiles y los tirones, no sólo el promedio.
`serie-general.sh NUEVA [BASE]` corre arranques, celdas, casino y combate. El informe agrega memoria libre mínima, temperatura y si el juego se cerró.
La ruta de interiores sigue aparte hasta corregir sus avisos al entrar.

**Primeras peleas medidas (b241, con fotos, una pasada cada una; aproximadas).** Goodsprings, 4 bandidos y 4 necrófagos: 7,4 y 6,5 FPS disparando, 7,7 y 9,1
girando, contra 22,0 y 20,6 antes de la pelea. En la primera, el hilo de render ocupa 14 ms de unos 135: **lo que pesa es la lógica en el hilo principal**, no el dibujo.
Falta el perfil. Las dos rutas se cortaron por carteles del juego (revisar el personaje, reputación); la ruta ahora los cierra y sigue usando bandidos.

**Primer perfil de una pelea (b248, 24/12, `claude-b248-perfil-combate-0257`): el sonido.** Hilo principal (6), 28.536 muestras, 195 ms por
cuadro (el perfilador también cuesta; las peleas dieron 4,3 a 6,5 FPS): `BSAudioManager::Update` 79 ms, de ellos ~40 esperando el candado
de las voces (`Mix::voices_locked`), que el hilo del sonido tiene tomado mientras mezcla un período entero (45 % de su tiempo), y 11 ms en
`dsound::cursors_at`, que contaba las posiciones muestra por muestra. Dibujo del mundo 29 ms, tareas de la IA 33, scripts 9, impactos 8. La
barra de vida (`SetInfoForRef`, la sospecha por el mod Combat Lag Fix) no aparece: no es lo que frena.

**b250 (`NVSW_SONIDO_SUELTO`, encendido; `=0` lo apaga; sin medir):** la mezcla suelta el candado entre una voz y otra (mismo resultado bit a
bit, `the_loose_mix_is_the_same_mix`) y las posiciones se cuentan de una vez (a lo sumo dos muestras de diferencia).

**BSA (24/12):** `Fallout - Textures2.bsa` rearmado sin compresión (`~/fnv/medidas/bsa-1224`, 10.605 archivos iguales, 916 → 1536 MiB) para
comparar con `serie-bsa.sh`; el original no se toca. Archivos sueltos no: son ~180.000.

**Mando y FPS (24/12, partidas del usuario en b241 y b248, `jug_suma/jug_swaps` de `[pad173]`):** el retraso es de 2,2 a 2,7 cuadros a cualquier
velocidad, o sea 74–86 ms a 30–35 FPS, 101–109 a 20–25, 139–148 a 15–20 y ~167 a 10–15: al variar los FPS varía el retraso. Además cada giro
usa la duración del cuadro anterior (5 a 10 % de diferencia típica, 11 a 30 % en uno de cada diez), el paso del juego se corta en 166 ms (por
debajo de 6 FPS todo va en cámara lenta) y el juego descarta los decimales del giro. Esto último se arregla en b250 (`NVSW_GIRO_FINO`,
encendido; `=0` lo apaga). Para el retraso, medir `NVSW_STICK_FRESCO=1` con dos y tres imágenes (`ruta-mando-salon.txt`).

**Pop-in (24/12, pedido del usuario: «mucho pop-in en vez de fade»), hipótesis a medir en b250:** el fundido del juego (`culling/fade.rs`, 2 s) llega
al dibujo (el valor `+0x28` lo siguen las plantillas desde b244) y las distancias de objetos y personajes son las de `medium.ini`. Pero un objeto de
radio menor a 600 que lleva 20 cuadros sin verse aparece entero si ya está dentro de su distancia: si termina de cargar tarde, salta. El arreglo
`NV_LOAD_STEPS` termina las cargas con 1 ms **por cuadro** (la pila de un borde: unos 60 cuadros, 1 s en PC, unos 3 s a 20 FPS). b250 lo multiplica por
los cuadros de 60 FPS que duró el anterior, de 1 a 3 ms (`NVSW_CARGA_RITMO`, encendido; `=0` lo apaga), y anota cada pila en `stderr.txt`
(`[carga250] N cargas por terminar, listas en X ms`). Otras diferencias con `medium.ini` que adelantan o acortan: `fTreeLoadDistance` 0 contra
25000, `fBlockLoadDistanceLow` 25000 contra 50000, `fSplitDistanceMult` 0,75 contra 1, `fLightLODStartFade` 200 contra 1000, `fSpecularLODStartFade` 200 contra 500, hierba 0 contra 3000.

**b249 medida (24/12):** Textures2 sin comprimir: +1,0 % y +1,2 % en celdas, tirones iguales: no se usa. Terreno: ocho vistas del lago sin la mancha
gris (falta la orilla misma). Mando en el salón: 200 y 211 ms como está, 195 y 194 con `NVSW_STICK_FRESCO=1`, 208 y 210 con dos imágenes (que además
pierde 12 a 17 % de FPS): el retraso está en la cola de la GPU, no en la lectura.

**Ritmo de los cuadros (b251, sin medir):** quieto en el salón los cuadros duran 36, 36, 90 y 60 ms en ciclo (55 de media, la GPU). Nada frenaba al
procesador salvo el anillo de comandos lleno. `dkp_present` espera ahora a que la GPU termine el cuadro anterior (`NVSW_RITMO_GPU=1`; `0` lo apaga,
2 y 3 dan más margen). Se espera cuadros parejos y menos retraso; los FPS medios no deberían cambiar. Medir con `ruta-mando-salon.txt`.

**b250 medida (24/12):** pelea con el sonido suelto contra `NVSW_SONIDO_SUELTO=0` (ABBA, dos pasadas): pelea chica tirando 7,2 contra 5,8 FPS y
girando 9,7 contra 7,8; hormigas tirando 7,0 contra 6,4; pelea grande 3,9 contra 3,8 (ruido). Se queda prendido. La carga por tiempo no sirvió:
en `ruta-celdas` nunca hubo 32 cargas por terminar y costó 1,0 % y 3,3 %: apagada por defecto en la b251, que además anota las cargas en curso
(`[carga251]`). `NVSW_ESPEJOS=comprobar`: 187 clases, 0 distintas. El fundido (`00b4e490`) da los mismos pasos que el traducido: el pop-in no sale de ahí;
quedan las lecturas y los ajustes de árboles y paisaje lejano (`serie-paisaje.sh`). Los hitches de `ruta-celdas` caen cada 11 cuadros justos,
con 88 a 125 ms en el envío a la GPU: el anillo lleno que corrige el ritmo de la b251.

**b249, reparto de animaciones** (`bTaskletActorSceneGraphUpdates=1`, pelea, ABBA): +3,5 % antes de pelear, +14 % girando con las hormigas, el
resto dentro del ruido; sin fallas. Se repite con la b250.

**b250, segunda serie (24/12):** `NVSW_ESPEJOS=gpu` en `ruta-celdas` (ABBA): espejos de lectura de 160 a 6,5 MB, memoria libre mínima de 680 y 685 a
832 y 833 MiB, FPS -1,6 y -0,7 % (ruido). Falta mirar fotos antes de prenderlo. Reparto de animaciones en pelea: sin ganancia clara (+2,5 % antes de
pelear, dentro del ruido; una de sus dos pasadas la cortó un menú o una carga a mitad de la pelea): no se prende. Falta un perfil de pelea con la b250.

**Árboles y paisaje lejano como `medium.ini` (b250, `ruta-celdas`, dos pasadas):** `fTreeLoadDistance=25000`: igual en FPS, dibujos y fotos del lago
(ahí no aporta). `fBlockLoadDistanceLow=50000` con `fSplitDistanceMult=1`: -2,3 y -6,3 % y unos 90 MB. Sin cambiar en la configuración del usuario.
Fotos con `NVSW_ESPEJOS=gpu`: iguales a las normales; queda por defecto en la consola desde la b252 (`=0` lo apaga). Ninguna foto con suelo gris.

**Perfil de una pelea con la b250 (24/12, 227 ms por cuadro con el perfil, cuatro tandas de enemigos):** el principal espera 80 ms a los dos hilos de tareas
de la IA (`wait_for_threads_leaving_their_counts`). El segundo gasta 126 ms en el paso de Havok (choques 72, integrar 55); el primero casi sólo espera.
El sonido bajó de 79 a 39 ms. `bhk_world_accumulate_step` da pasos de `fMaxTime` (16 ms), hasta 3 por cuadro: por debajo de 20 FPS son siempre 3, y cada
paso cuesta unos 42 ms. En prueba: `HAVOK:fMaxTime=0.0333` (`serie-fisica.sh`). De los 126 ms, 18 eran leer vectores de cuatro en cuatro palabras fuera de
línea: `Mem::u32x4`, `f32x4` y sus escrituras (dos accesos de ocho bytes, en línea) reemplazan 214 de esas funciones de Havok, sin medir.

**`HAVOK:fMaxTime=0.0333` en pelea (b250, ABBA, dos pasadas): descartado.** Pelea chica -11 y -22 %, grande -13 y -23 %, después de la grande 5,8 contra
15,1 FPS (ambas pasadas); hormigas entre igual y -9 %. Fuera de la pelea, igual. Con tres pasos igual por cuadro, cada uno sale más caro. Queda por medir
`NVSW_FISICA_PASOS` (b252) y las lecturas de a cuatro.

**Ritmo de los cuadros medido (b251, ABBA):** quieto en el salón el salto medio entre un cuadro y el siguiente baja de 27 y 28 ms a 5 y 6, y el 95 % de
93 a 61 ms, con los mismos FPS (18,0). Girando 21,8 contra 22,8 FPS (7 % más dibujos); celdas igual al norte y -2,4 % al oeste. Los tirones de las celdas siguen.
El retraso del mando no baja: 225 y 224 ms contra 197 y 211. `NVSW_RITMO_GPU=propio` (b252) espera el propio cuadro, a medir. `[carga251]` no
escribió nada en las celdas: nunca hubo 8 cargas en curso ni por terminar, así que las lecturas tampoco explican el pop-in.

**`NVSW_STICK_FRESCO=1` con el ritmo de la b251 (salón, ABBA):** 198 y 200 ms contra 220 y 231, peor 214 contra 264, mismos FPS (18,0 y 22,2): prendido
por defecto en la b252 (`=0` lo apaga). Con el ritmo queda como la b249 sin él y con los cuadros parejos.

**Pelea b251 / b252 / `NVSW_FISICA_PASOS=2` (ABBA; b251 con una sola pasada entera).** Pasos 3 → 2, dos pasadas cada uno: tiros grande 4,33 → 4,71,
granadas 4,76/4,54/4,29 → 5,80/6,90/5,61, giro grande 5,14 → 7,10, después 10,8 → 15,1 FPS (ahí la b252 dio 7,3 y 14,3), giro chico 10,7 → 10,3
(una pasada contra dos), tras la carga igual (38,6 y 38,4). **No se enciende solo:** por debajo de 30 FPS los objetos y cuerpos avanzan hasta un tercio menos
por cuadro que ahora. b252 contra b251: +5 a +23 % en la grande y -11 % en `hormigas-tiros`, contra una sola pasada: no concluye.

**`NVSW_RITMO_GPU=propio` (b252, salón, ABBA): descartado.** Quieto 15,4 contra 18,1 FPS (ambas pasadas de cada uno iguales), girando 21,4 contra 22,1, y
el mando empeora: 220 y 223 ms contra 200 y 198. Queda `=1`. En el salón lo que falta es GPU: esperar de otra forma no baja el retraso.

**`NVSW_CARGA_RITMO=1` en `ruta-cargas` (b252, ABBA):** sin costo de FPS (18,8 contra 19,0; 21,8 contra 22,1; 17,7 contra 17,9: ruido) y tirones parecidos
(28 contra 26 de más de 100 ms en total). **Falta lo principal, el tiempo de vaciado:** `[carga251]` va a `deko3d-stderr.txt`, que cada arranque pisa, y la medida
no lo guardaba (ya sí). Se repitió:

**Repetición con el tiempo de vaciado (`claude-b252-cargas2-1425`, ABBA, 4 pasadas completas):** los montones grandes terminan en 10,1/11,0 s contra 17,9/17,9; 7,1/7,1 contra
13,2/13,6; 3,1/3,1 contra 9,9/10,6; 1,1/1,1 contra 4,8/4,7. FPS: noreste 18,7/18,6 contra 19,2/19,8; quieto 20,4/22,0 contra 22,6/21,9; sur 17,9/17,9 contra
18,2/17,7. **Queda activo por omisión en b253** (`NVSW_CARGA_RITMO=0` lo apaga). La ruta corre al doble de velocidad: falta verlo a ojo caminando normal.

**Pelea repetida (`claude-b252-pelea2-1334`, 6 pasadas, 3 cortadas por un menú que se abre en plena pelea: 1 y 5 con b252, 4 con b251):** b252 no se ve peor que b251
(grupo grande disparando 3,98 contra 3,86/3,08; hormigas 7,47 contra 7,25/6,71), pero con una o dos pasadas por tramo y la pelea distinta cada vez no prueba
una mejora. `NV_PAR_BONES=on`: grupo grande 4,73/4,62 contra 3,98; hormigas 7,18/7,05 contra 7,47; después de la pelea chica 10,7/12,8 contra 14,8. **Sin
conclusión**; sigue apagado. Para decidir hace falta un tramo repetible (los mismos personajes quietos). `ruta.py` ya saca `cortada.jpg` para ver qué menú es.

**Perfil de pelea (`claude-b252-perfil-combate-1329`, hasta 32 personajes sumados, 7,3 → 3,2 FPS):** main: sonido 33 % (candado del sonido 14–21 %), dibujo
17 %, `main_update_non_render_safe_ai_tasks` 18 %; esperas que duermen 6,5 %. Hilo 32: ocupado 47 % (física 37: choques 22, integrar 13,6). Hilo 31: 7 %.
Mientras el 32 trabaja, main dibuja y hace el sonido: sacar el candado (buzón de b253) acorta el cuadro sólo hasta que mande el hilo 32. En esta pelea
el sonido pesa más que en la de b250; estimado grueso, menos de 10 % del cuadro. A medir con b253.

### Ports de los que aprender (24/12, catálogo Switch Ports Daily; sólo leídos, nada medido por nosotros)

- **[Megaton](https://github.com/jose-guilherme93/megaton)** (GPL-3.0, sólo referencia): Fallout 3 de PC recompilado de x86, mismo motor, Switch 1. Declara 30 FPS fijos en
  exteriores con `medium` y 47–50 en `low` a 1020/384/1331; cantina de Megaton ~25–30. No da medidas de peleas y admite tirones por la SD.
  Lectura adelantada de 512 KB por BSA; el limitador duerme de a 1 ms y espera activo los últimos 1,5 ms; su PGO en consola falló.
- **[fnvOunce](https://github.com/Bugel/fnvOunce)** (GPL-3.0, sólo referencia): nuestro mismo `FalloutNV.exe`, pero en Switch 2. Corrupción por
  spinlocks soltados con una escritura simple: necesitan orden x86 (escrituras *release*). A revisar en nuestros candados del juego.
  Su recorte de visibilidad en paralelo y su orden de alfa nativo quedaron apagados por inestables.
- **[Warband NX](https://github.com/SazukinPavel/warband-nx)** (MIT, con avisos de terceros): x86-64 recompilado, con Havok y deko3d. PGO +7 a +8,6 %; esqueletos en 3 núcleos +14 % en
  batallas; paquete de datos en el orden de lectura. Sus 60 FPS son con CPU a 1224 MHz en batalla.
  Error de deko3d: `dkCmdBufBindVtxBuffers` reserva 5 palabras por búfer y escribe 6 (comprobado en el código). El puente enlaza de a uno: con
  uno solo no se pasa (la reserva compara con `>=`). No enlazar varios juntos sin margen.
- **[Viblivion](https://github.com/new-coke/viblivion)** (sin licencia, sólo referencia): Oblivion. `8b0eff58e` (23/12) junta el final de las cargas, el pasto y el
  LOD en el hueco en que el hilo de dibujo está libre; `6521ad249` pone el hilo de dibujo por encima de los de carga.

- **[skyrim_decomp](https://github.com/Mudcrab-Team/skyrim_decomp)** (mayormente CC0; algunas unidades GPL, MIT o de otra licencia: mirar la cabecera): Skyrim SE de PC 1.7.104,
  70,4 % de las funciones y 28,7 % de los bytes (24/12). Muchos nombres son conjeturas. Para leer: `bssystem/JobThread_ebde40.*` (un hilo busca trabajos
  del mismo tipo que otro tiene en espera), `JobList*`, `bsmain/`, `bshavok/`, `skyrim/ai/ProcessLists*`. Las direcciones no son las de la versión de Switch.

**Reparto de trabajos de Skyrim, leído el 24/12 (sólo leído; no hay medidas):**
- Una lista (`JobList`) guarda pares función + dato. Quien la llena la entrega, sigue con lo suyo y al final espera (`Finish_impl`, 0xebc070). Si el que
  espera es un hilo de trabajos y está permitido, **ayuda a terminar la lista** en vez de esperar.
- Lo que se ve encolado: animación de una celda en tandas (`2bae30`, borrador), nodos por celda (`227750`), misiones (`3d1610`), recorte de sombras por
  cascada (`157ed80`, borrador) y las dos listas de dibujo, profundidad y mundo, mientras el que llama prepara las sombras (`1538430`).
- No está resuelto el paso de Havok en varios hilos: no se puede decir cómo lo usa Skyrim. `data/symbol-names.json` son candidatos de otras versiones, no pruebas.
- Nuestra pelea (perfil b252): main ocupado 65 %, sonido 48 %, hilo 32 46 %, el resto ~14 %: ~1,7 de 3 núcleos. Hay lugar para ayudantes, pero
  "ocupado" incluye esperar turno de procesador. Los hilos 900/901 del perfil son otra vez el principal: no sumarlos.
- Se traduce en: (1) la física del 32 (`NVSW_FISICA_HILOS`, b253); (2) huesos en tandas chicas, con el principal ayudando (`NV_PAR_BONES` ya reparte;
  falta una pelea repetible). Las listas de dibujo en paralelo: `NV_PAR_RENDER` empeora mucho (b242: 2,1–2,7 FPS contra 20,7). No hace falta copiar su sistema.

### Base de dibujo (deko3d) contra renut · 24/12 · sólo leído, nada cambiado ni medido

Comparado `bridge.c` + `wgpu-dk` con `plume_deko3d*` de renut (`5c5e409`) y el código de deko3d. Por qué importa: la GPU sola tarda 32–49 ms por cuadro (b207)
y en `ruta-cargas` de b252 hay lugares donde el hilo de dibujo espera 41–49 ms (`sync` de `perf.txt`).
1. **Compresión de los destinos (`NVSW_COMPRESION`, apagada, nunca medida).** renut comprime color y profundidad. Nuestro interruptor también comprime la
   profundidad pero no la descomprime antes de leerla como textura (falta `dkCmdBufResolveDepthValues`): separar color y profundidad, empezar por color.
2. **Todas las barreras son `Full` con L2.** `ejecutar.rs::barrera` pide siempre `L2Cache`, y con eso `begin` elige `Full`: el ahorro del bloque 132 no actúa
   nunca acá. ~18 por cuadro. renut: pasada → textura = `Fragments` + `Image`; cómputo = `Primitives`; `Full` sólo con copias.
   `riesgos.rs` ya sabe qué se escribió y cómo: que diga también qué barrera hace falta.
3. **Un bloque de memoria de shaders por pipeline.** 2.292 pipelines, 286 programas; cada pipeline copia los suyos. Por eso `NVSW_BIND_DIFF` da 0 de 411.801
   «con los shaders ya atados», y son más de la mitad de los ~3.800 bloques vivos. renut: bloques de 16 MiB compartidos.
4. **Pasada previa de profundidad (`NVSW_PREVIA_Z=2`)**: ya hecha, −3,6 ms de GPU en el salón; faltan fotos y repetirla donde mande la GPU.
5. Constantes y vértices: `Vec` → intermedio → copia de la GPU (~750 KiB por cuadro). renut escribe directo en memoria que la GPU lee. Poco tiempo hoy
   (`subidas` 0,3 ms, `envio` 4,4), pero cada copia obliga a una barrera `Full`.
**Escrito para la b254 (24/12; sin compilar para la consola ni medir).** Línea `[base254]` en el log cada 600 envíos.
- `NVSW_SHADERS_JUNTOS` (**encendido**, `=0` lo apaga): un programa, una copia, en bloques de 1 MiB que duran hasta cerrar. Estrena el camino de `dkp_bind`
  que no vuelve a atar shaders iguales (hasta ahora daba 0): si algo se dibuja con el shader de otro, mirar ahí primero.
- `NVSW_BARRERA_LIGERA=1` (apagado): `Primitives` sin L2 entre pasadas y cómputo; completa si hay una copia de por medio y al principio del envío.
- `NVSW_COMPRESION=1` (apagado): ahora sólo color. La profundidad queda para cuando se descomprima antes de leerla.
- **Medidas con la b256 (25/12, celdas, ABBA, 2 pasadas de cada una, sin cierres).** Barrera ligera: 28,62 contra 28,53 al norte y 23,41 contra 23,34 al oeste, ruido: queda apagada.
  Compresión del color: 29,12 contra 28,63 (+1,7 %) y 24,10 contra 23,55 (+2,4 %), con las pasadas sin solaparse.
  Interiores (`ruta-interiores.txt`, ABBA, 2 pasadas): casa +4,1, salón +2,6 a +3,1, Wrangler +2,3 y +3,2, Gomorra +3,0 a +4,7, Lucky 38 +1,6 a +2,0; el refugio, dentro del ruido. En el salón, 16 fotos con y sin:
  iguales en las tomas quietas (0,02 a 0,06 de 255); las demás difieren por el instante. **Encendida para la b258** (`NVSW_COMPRESION=0` la apaga). Falta mirar el Pip-Boy, V.A.T.S. y el exterior de día.
- En la PC: 13 pruebas de `wgpu-dk`; 2.300 pipelines de 300 programas en un simulacro de deko3d (un bloque, ningún programa pisado); el Rust de consola,
  sólo revisado de tipos. Medir por separado, con fotos: salón y un lugar donde mande la GPU.
- Igual o ya resuelto: Zcull encendido, alto de bloque (89), posiciones de MSAA, factor de alfa, uam de renut, estados por diferencia. `tiledCache`
  está apagado también en renut. Sacar wgpu (E3) sigue sin ser lo primero.

### b253 (24/12, sin compilar para la consola): el mezclador de sonido por tramos

- Perfil de pelea de la b250: `bs_audio_manager_update` 39 ms de 227 por cuadro en el principal, 15 de ellos
  esperando el candado de las voces; el hilo del sonido gasta ~100 ms por cuadro mezclando.
- El mezclador lee la entrada por tramos (antes: una división y una consulta por muestra), entrega los cuadros
  convertidos de una vez y hace el núcleo de cuatro carriles con NEON y sin salto.
- Igual bit a bit que antes en 72 000 tramos con voces al azar (PC; la variante NEON sólo se revisó en el
  ensamblador) y 63 pruebas del módulo. En la PC, 1,5 a 1,9 veces más rápido. **Falta medir en la consola.**
- **Buzón (`NVSW_SONIDO_BUZON`, encendido; `=0` lo apaga):** volumen, lugar, frecuencia y reloj no necesitan respuesta. Si el candado de
  las voces está tomado, el cambio queda anotado y entra, en orden, antes de la voz siguiente. Sólo con el segundo convertidor encendido
  (`Sound::apl`); antes, se espera como siempre. 72 pruebas del módulo bien en la PC (`cargo test -p engine-platform --lib -- dsound`, ya
  compila ahí): la mezcla con el candado tomado es la misma muestra por muestra. **Falta medir en la consola.**
- **Candado del núcleo (`KernelLock::unlock`, sin interruptor):** en Horizon, avisar a un hilo le entrega el candado interno antes de que
  tenga procesador; la liberación siguiente lo pedía y esperaba ahí (3 de 227 ms del principal en la pelea, b250). Ahora, con un hilo ya
  avisado que todavía no corrió, no se vuelve a avisar. **La primera versión perdía un despertar** (el que esperaba lo tomaba solo entre la
  mirada y el aviso, y la marca quedaba puesta): lo encontró `no_waiter_of_the_kernel_lock_is_left_asleep`; se vuelve a mirar bajo `m`.
- **Copia de sonidos:** un búfer nuevo ya no pide su bloque de ceros (el primer `Unlock` lo tiraba). En la pelea era la mayor espera del
  asignador dentro de `Sound::copy`. Tocado sin escribir, recibe el silencio en `Play`.
- **Un candado de lectura por archivo (`compat.rs`, `at_offset`):** `pread` se arma con `lseek` + `read` bajo un candado, que era uno solo para
  todos los archivos y quedaba tomado mientras la SD respondía. En los tirones guardados (`lecturas.py`), el principal lee a 11,0 KB/ms si
  nadie más lee y a 5,5 si los otros leen más de 1 MB; el peor, 30 KB en 1.454 ms de un tirón de 2.019. Sólo 582 de 17.860 tirones tienen
  lecturas del principal: quita algunos de los largos, no los FPS. Parte es la SD misma, así que falta medirlo. 480.000 lecturas cruzadas
  (70 archivos, 8 hilos) byte por byte iguales en la PC; libnx guarda la posición por archivo y atiende tres sesiones.
- **`GetDesc` de una malla** copiaba la malla entera (`Kind::clone`, con `kept`) para leer seis números: 0,9 de 227 ms en la pelea.
- **renut, 24/12:** sin cambios desde `5c5e409a` (20/12, el que ya teníamos). Lo que coincide o sirve: su arreglo 65 es esta misma espera
  del candado (principal 5,6 % → 0,0 %, con `svcWaitForAddress`; el nuestro sólo evita el aviso de más). spacemarine: PGO + LTO y el
  resto de esa versión, +4,5–5,4 % de FPS. NFSMW: el hilo pesado con todos los núcleos y preferencia por el 3, 25,0 → 27,7 (según su
  autor; necesita NPDM, no pedido). Compilar un sombreador presta prioridad sólo si espera el hilo que dibuja (su 591).
- Presa (cow 18 10): las fotos de PC no miran hacia ella; las paredes estiradas siguen sin comparar.

### Qué decide la duración del cuadro en una pelea (perfil de la b250, 24/12)

- El principal larga los hilos 31 y 32 (`008c78c0`), dibuja (28,8) y actualiza el sonido (39,0) mientras trabajan, y espera (80) antes de
  los scripts. Cuadro = hilo 32 (146) + lo del principal antes de largarlo y después de esperarlo (~81).
- **En la pelea grande, ahorrar en sonido o dibujo sólo alarga la espera.** Cuadra con la b250: sonido suelto, +24 % en la chica y nada en la
  grande. Las mejoras de sonido de la b253 valen para peleas chicas y para fuera de la pelea.
- Lo que sí acorta la grande: el paso de física (128 del 32) y lo de después de la espera, `0086f6a0`, 40 ms: huesos 14,7, proyectiles e
  impactos 12,9 (las marcas de la b253 están acá), nodos en cola 4,6, cola de tareas 4,3, cadáveres 3,5.
- La espera viene de `NV_SCRIPTS_AFTER_AI_TASKS` (nv-rs), no del exe. No quitarla: sin ella un script y el paso de física pisan sin candado
  la cuenta de operaciones del mundo de Havok.
- `NV_PAR_BONES=on` sólo se midió con pocos personajes. Los huesos se mueven cuando los hilos 31 y 32 ya terminaron: con 16
  personajes puede servir. A medir en pelea con la b252 (`serie-b252-pelea2.sh`), sin compilar.

### Guía de rendimiento de FNV (performance.moddinglinked.com, leída entera el 24/12)

- **Ya lo tenemos:** índice de celdas para todos los archivos (`NV_CELL_OFFSETS`), zlib nuevo (`native_inflate`), texturas sin copia en
  RAM (`NVSW_ESPEJOS=gpu`, b252; es el `bUseDefaultPoolForTextures` de NVTF), reloj y montón de NVTF, 30 FPS con dos refrescos por cuadro.
- **No aplica:** controladores, energía y modos de Windows, DXVK, Flip Model, RTSS, HDR.
- **A medir:** *Depth Resolve*. Con `bDoDepthOfField=1` el juego dibuja otra vez la escena para tener profundidad (diálogos, bajo el agua,
  cámara de muerte). Medir un diálogo con y sin; si pesa, darle al efecto la profundidad que ya existe. Idea, sin código del mod.
- **A repasar:** *Engine Optimizations* de Stewie: la guía no lista qué cambia.

**Tirones al cruzar celdas (b251, `ruta-celdas`), hallados al comprobar lo anterior:**
- El peor, 333 a 493 ms, sale siempre al cruzar la misma celda: el principal duerme 194 a 352 ms, ~200 a 356 siestas de ~1 ms, al
  descargar una celda. **Culpable sin confirmar**; el candado de vueltas queda descartado (haría 10 000 vueltas antes). La b253 lo escribe
  en `tirones.txt` («most of it … in …»).
- 187 y 60 ms: el principal espera el candado de caras (`011d5a9c`) mientras un hilo de carga arma una cabeza y lee la SD sin soltarlo.
- 174 y 118 ms: `OnIdle` espera a otro hilo del juego.

### Mods de Stewie, leídos en su fuente 10.05 (24/12; sin licencia: sólo como referencia, nada copiado)

- **Los «inlines»** (varios, caminos, guardado, menús, tipos, actores, sonido, scripts, dibujo) recortan llamadas del x86 sin optimizar.
  Acá esas funciones ya son Rust compilado. *Engine Optimizations* viene sólo como DLL y su menú lista esos mismos grupos.
- **Repetición de texturas (b253, sin compilar):** `00e7eb00` sale antes si la textura es la misma, aunque quede el modo de repetición
  de otra superficie; se ve como franjas estiradas. Teníamos el mismo error (`render/stage.rs`). `NVSW_REPETICION=0` lo apaga y
  `[repeticion253]` cuenta cuántas veces pasa. **Hipótesis a probar con fotos:** las rocas de la presa (cow 18 10) y la mancha del terreno.
- **Imágenes de menú (b253, sin compilar):** una ruta con `/` no se encontraba en la paleta y se buscaba en la SD en cada actualización.
- **Descartados por ahora:** lista de cambios de proceso (menos de 1 ms en la pelea); la música por cuadro no aparece en el perfil.
- **Hallado de paso:** en la pelea de la b250 las calcomanías proyectadas (impactos) cuestan ~8 ms por cuadro. A mirar.

### Partida del usuario con la b251 (24/12, 22 min, exterior de noche, sin cierres)

- 17,9 FPS de media jugando (59 % del tiempo entre 12 y 18). La anterior (b248) dio 21,6, pero **no se comparan**: otro lugar, más pelea y
  más ajustes gráficos (distancias 6/4/4, pasto a 3000).
- **Pop-in: se corrige lo dicho con la b251 en `ruta-celdas`.** Acá las cargas sí se amontonan: 58 veces, hasta 450 por terminar y 35 s (549
  cuadros) en vaciarse. El principal las termina con 1 a 3 ms por cuadro, así que a 16 FPS avanza mucho menos que a 60. Ya existe
  `NVSW_CARGA_RITMO=1` (reparte según el tiempo del cuadro): medirlo donde se amontonan, con FPS y tiempo de vaciado.
- 542 ms por el candado de caras (`011d5a9c`), 458 de ellos esperando a que otro hilo lea la SD.
- Tres de 995, 1472 y 1875 ms: el hilo de dibujo en «trabajo propio», sin causa conocida. Dos guardados, de 1,1 y 2,3 s.
- b253 (sin compilar para la consola): con el candado de caras tomado por otro hilo, el principal deja las cargas para el cuadro siguiente,
  700 ms como mucho (`NVSW_CARAS_ESPERA=0` lo apaga; línea `[caras253]`). Y `tirones.txt` nombra el comando y la entrada más largos del
  hilo de dibujo. Si un tirón largo no trae ninguno de 5 ms o más, al hilo le faltó el procesador.
- b253, pelea (perfil de la b250, 227 ms por cuadro; sin compilar ni medir en la consola):
  - Marcas de impactos en cuerpos (`00685ef0`, 8,2 ms): cada vértice en una pasada (`magic/decal_project.rs`) en vez de ocho llamadas;
    igual bit a bit en 2 millones de vértices al azar, lo que sale de los flotantes normales va por el camino viejo. Los pesos de los
    huesos, sin una llamada por elemento (2,2 ms). `00683c10` (mallas sin partes) queda como estaba.
  - Choques de Havok: `with_stack` limpiaba 2 a 12 KB por llamada (el exe no limpia su pila); `with_stack_uncleared` en
    `process_agent`, `hk_agent1n_machine_process` y `collide_island_narrow_phase_continuous`, con las fichas chicas todavía a cero.
    `NVSW_PILA_CERO=1` lo apaga. Espera: 1 a 2 ms de los 146 del hilo 32.
  - El hilo 31 está quieto 215 de 227 ms mientras el 32 hace la física y el principal lo espera 80. Repartir los choques entre los dos
    sería lo grande, pero comparten asignador, avisos y listas de contactos: no empezar sin el perfil completo del 32
    (`serie-b252-perfil.sh`; el de la b250 sólo guardó 40 funciones de ese hilo).

### Física en dos hilos · b253 · Claude · 24/12

Pedida por el usuario. Va **apagada de fábrica** y **sin medir**: el código está escrito, probado por partes en la PC
y sin compilar entero (va al CI).

- **`NVSW_FISICA_HILOS=1`**: usa la simulación en varios hilos que Havok ya trae en el ejecutable (`iSimType` 4),
  con un hilo auxiliar (`iNumThreads:HAVOK`, 1 de fábrica). nv-rs la tenía bloqueada porque los avisos de choque
  (sonidos, daño, impactos) correrían en dos hilos a la vez. `havok/shared_step.rs` les pone un candado
  reentrante con espera máxima de 200 ms; si se vence, sigue sin él y lo escribe (`[fisica253]`).
  La prueba de nv-rs con cajas da hasta 7 mm de diferencia contra el paso normal: no es idéntica bit a bit.
  Mirar: caídas, cadáveres, sonidos y daño por choque, cuelgues. Las acciones (`applyAction`) corren sin candado.
- **Animar menos seguido a los personajes lejanos: descartado por el usuario** (24/12), sin medir. El código se sacó.

## Partida del usuario en FNV-NX (24/12, versión de Xbox 360, 720p, relojes de fábrica)

Registros en `~/fnv/medidas/cypher-1224` (`renut_001.log` cada 10 s, `rex_profile.log`, 8 capturas). El tramo de 30 FPS clavados del principio es el
video de la introducción (un dibujo por cuadro), no un límite de FPS.

| Lugar (captura) | FPS | GPU | Dibujos por cuadro | Mando → GPU terminada |
|---|---|---|---|---|
| Diálogo con Mitchell (16:20:51) | 31 | 32 ms | 130 | 88 ms |
| Goodsprings, afuera (16:23:20 a 16:23:29) | 24–28 | 31–39 ms | 720–780 | 72–91 ms |
| Junto a una puerta, tercera persona, consola de registro abierta en parte (16:24:00) | 19–22 | 44–52 ms | 780–810 | 87–125 ms |

- Afuera el hilo principal suyo va al 75–86 %, su hilo de dibujo a 7–11 ms por cuadro y usa 2,2 a 2,9 núcleos: manda la GPU, como en nuestro salón.
- No hay pelea ni salón en esta partida, y es otra versión del juego: no sirve para decir cuál port va mejor en esos lugares.
- Para copiar la idea (no el código): un renglón cada 10 s con 1 % peor, cuadro más largo, GPU media y retraso del mando hasta la GPU terminada.
- Paneles de desarrollo con L+R y la cruceta: arriba datos, derecha opciones, abajo consola (lee y cambia opciones por nombre), izquierda logros.

## Por qué se hunde `NV_PAR_RENDER=1` · 24/12 · causa muy probable, sin comprobar en la consola

- En cada reparto, cada ayudante instala tres funciones (`00b63500`, `00b63090`, `00b6bb30`, `par.rs::install_logging`). `typed::State::replaced` avisaba con
  `eprintln!` **cada vez** (agregado nuestro, bloque 32): 7 escrituras por aviso, 42 por reparto con dos ayudantes, sin búfer y a la SD, con el principal esperando.
- **Por qué no se veía:** `stderr` va a `stderr.txt` sólo hasta que abre deko3d; después, a `deko3d-stderr.txt`, que cada arranque pisa y esas series no guardaron.
- **Por qué empezó después:** esas tres son nativas (y avisan) desde el 20/12 (`f841f05ee`, `d5c8c8051`). b39 (15/12): 9,4–10,7 FPS contra 10,9. b207: 1,0.
- **Hecho para la b254:** se avisa una vez por dirección y por motor. Comprobar: `deko3d-stderr.txt` con 6 avisos como mucho, y los FPS.
- **Lo que queda:** desde esa misma fecha `caller_swap` se niega (`would_disable_family`) y **el principal no camina ninguna tarea: sólo espera** a los ayudantes. Para
  ganar algo tiene que participar: permitirlo en familias en modo `on` y, al reponer, sacar la dirección de `overridden` y rehacer el filtro.
- **Sin prometer:** cuando andaba (b32–b39) tampoco ganaba. Entonces esperaba girando y mandaba otra cosa; ahora duerme (b242) y «qué se ve» son 14 de 50 ms en el casino.

**Hilo 32 (física), perfil completo de la b252:** ocupado 46 %. De eso, Havok 73 % repartido en muchas funciones (la mayor, 2,7 %), llamadas 6 %, candados y TLS 4 %,
poner en cero 4 % (la b253 ya quita los marcos grandes). Choque contra mallas (`bv_tree_process`) un tercio; la consulta al árbol, 10 %. **No hay un gasto suelto
que recortar:** queda repartir (`NVSW_FISICA_HILOS`) o dar menos pasos (`NVSW_FISICA_PASOS`).

**Pruebas de `engine-core` (`typed::`):** 159 pasan y 2 fallan, igual que sin el cambio (`families_past_31…`, `families_after_a_setup…`): esperan que registrar encima
apague la familia entera, y desde el bloque 32 sólo sale esa dirección. Falta actualizarlas.

## b253 medida · 24/12 · la configuración normal terminó todas sus pasadas

Dos pasadas de cada build, partida 17, reloj de fábrica. Memoria libre mínima 806 MiB, chip 46,6 °C.

- **Celdas:** norte 25,6 → 25,5 FPS; oeste 23,0 → 22,8: igual. Cuadros de más de 100 ms: 2 → 4 y 7 → 12 (sumando dos pasadas); tirones anotados 41 y 43 → 55 y 50.
  **Los tirones al cruzar no mejoraron y pueden ser algo más.** `[caras253]`: las cargas esperan 220–660 ms a una cara.
- **Pelea, fuera del ruido:** tiroteo chico 6,3 → 7,6; giro chico 8,9 → 10,5 (la b252 con una sola pasada); hormigas antes 17,2 → 18,9; hormigas a tiros 7,3 → 8,6.
  **Dentro del ruido:** hormigas giro, pelea grande (4,3 → 4,4) y granadas. La pelea no se repite igual: casi todos los tramos acaban en otra posición.
- **`NVSW_REPETICION`:** `[repeticion253]` no salió nunca en la represa y las fotos con y sin son equivalentes. La roca estirada sigue: **su causa es otra**.
- **Sonido:** sin comprobar de oído.
- **`NVSW_FISICA_HILOS=1` (apagada) se cae al cargar la partida:** `write to unmapped memory at 00002080`, en `00d93ba0`, hilo del grupo de Havok. El juego crea la memoria
  de Havok con pila de hilo 0 (`00c68230`) y se la da a mano al principal (0x60000) y a los de IA (0x16800, `008c9d70`); a los del grupo, nadie. `0x2080` son sus
  dos listas de 0x1000 y un bloque de 0x80 contados desde cero. **Hecho para la b254:** `give_working_memory` les da lo mismo que a los de IA. Sin compilar ni medir;
  puede haber más fallos detrás de éste.

## La base del ejecutable, revisada · 24/12 · leído en la b252/b253 y sus perfiles; nada de esto medido en consola

- **Lista de funciones calientes vencida.** `switch/config/orden-funciones.txt` era del 16/12: de 3.547 nombres quedaban 658 y cubrían el 27 % del principal y el
  11 % del hilo 32. Hoy el 95 % del tiempo activo cae en 1.853 funciones, repartidas en 2.026 páginas de 4 KB; juntas entran en unas 964 (la TLB de segundo nivel del A57
  tiene 1.024 entradas). **Hecho para la b254:** lista nueva con pelea, casino y celdas (`switch/scripts/perf/orden_perfiles.py`), 8.469 funciones, 11,5 MB, 95 % de las
  muestras. Sólo cambia el enlazado. **Ojo:** en el bloque 34 ordenar no ganó nada solo; hay que rehacerla cada tanto porque los nombres cambian.
- **Relleno en el código caliente:** `.text` volvió a 143 MB (112 en el bloque 37, cuando achicarlo dio 10,1 → 10,9 FPS). En las 1.900 funciones más usadas, cerca del
  25 % de las instrucciones son la prueba de ventana de cada lectura o escritura y su camino de reserva. En **tiempo directo** es menos: 3,4 % del principal y 5,2 %
  del hilo 32 (pelea, b252). Lo que cueste en caché de instrucciones no está medido.

**Orden propuesto (cada paso con su medida):**
1. **Sin vigilancia de escrituras en la consola.** `Mem::store` prueba `store_diag` siempre; sólo lo encienden diagnósticos y `NV_CULL_COMPACT=on|check` (descartado; el `=1`
   del entorno es apagado). Que sea falso al compilar para Horizon y que esos diagnósticos digan que no están.
2. **Llamadas nativas sin prueba.** Hay 143.687 `typed_call!` con dirección fija; de las 118 direcciones que la consola registra encima, sólo 3 las nombra alguno
   (`00b43fe0`, `00b44000`, `00b45db0`), más las 3 de `NV_PAR_RENDER`. `typed_direct` puede ser verdadero al compilar salvo en esa lista. Antes: confirmar qué familias están
   apagadas (bits 3, 4, 14, 29, 31, 40 y 43) y avisar fuerte si se registra encima una que no esté.
3. **Lectura sin prueba de ventana.** Pide juntar la ventana alta (`0x7E000000`) con la baja y proteger la primera página, para que un puntero malo falle en el procesador en
   vez de comprobarse. Más riesgo: un puntero malo podría caer en memoria del host y arruinarla en silencio.
4. **Cuadros solapados** (fase B): sigue siendo lo que más puede dar al aire libre, y lo más riesgoso.
5. **Hipótesis, sin comprobar:** instalado como programa propio en vez de NRO, el código podría ir en páginas de 2 MB, y permitiría pedir el cuarto núcleo.

## b254 y b255 · 24/12

El usuario pidió dos builds: la recomendada (**b254**) y la que lleva los cinco pasos de la revisión de la base (**b255**).

| Paso | b254 | b255 |
|---|---|---|
| 1. Lista de funciones calientes al día | sí | sí |
| 2. Guardar sin preguntar por la vigilancia (`STORE_WATCH`) | sí | sí |
| 3. Nativas sin comprobar (`always_direct`, nueve direcciones de excepción) | sí | sí |
| 4. Memoria del juego seguida, sin prueba en cada acceso (`CONTIGUOUS`) | no | sí |
| 5. Reparto del cuadro: visibilidad en varios núcleos y lectura por adelantado | no | sí |

- **Paso 4.** La ventana alta queda a su distancia real de la baja, con lugar pedido al mismo heap; el hueco (992 MiB) vuelve al heap y
  lo usa el host. Los primeros 64 KiB quedan sin permiso: un puntero nulo corta el programa e informa Atmosphère. Un puntero perdido al hueco o a más
  de 2 GiB ya no se detecta: puede leer o pisar memoria del host. `NVSW_MEM_CHECADA` y `NV_BLOCK_CHECK` ya no ven los accesos comunes.
- **Paso 5, y por qué no es «un cuadro mientras se dibuja el anterior».** Con las plantillas, dibujar en el principal es sobre todo leer la escena y
  compararla. Para solapar cuadros habría que copiar eso mismo antes de que cambie, a un costo parecido, y el hilo de dibujo viejo no corre
  con las plantillas (los bloques 42–67 nunca pasaron a la base). En su lugar: `NV_PAR_RENDER` encendido (2 ayudantes, nodos de 32 hijos o más; el
  principal ya participa porque `caller_swap` dejó de negarse) y `adelanto.rs`, un hilo que lee las próximas pasadas para que estén en la L2.
  No agrega retraso al control. Apagar: `NV_PAR_RENDER=0`, `NVSW_ADELANTO=0`.
- **Al medir b255:** normal, `NV_PAR_RENDER=0`, `NVSW_ADELANTO=0` y las dos juntas, contra b254. `NV_PAR_RENDER=1` se hundía a 1–2,7 FPS; la causa
  (un aviso a la SD en cada reparto) está corregida pero sin comprobar.
- Al integrar cambios de Phase, correr `switch/scripts/perf/revisar_nativas.py`: dice qué dirección falta en la lista del paso 3.

## b254: cierre al cargar una partida (24/12)

- **Qué pasó:** 4 cierres en 4 cargas, los 4 iguales (`read of unmapped memory`, `00865360 < 008492b0 < 005c54d0`). La b253 carga bien.
- **Dónde:** `load_controller_manager` (`00564010`), en el `strcmp` en línea. El rastro sale con `NVSW_FAULT_LOG=ARCHIVO`.
- **Causa:** error del compilador (rustc 1.101.0-nightly db8f076d2, LLVM 23.1.1). Al vectorizar un bucle con dos salidas borra las dos comparaciones: avanza de a 16 bytes sin mirar nada,
  los textos dan iguales y sigue leyendo hasta salirse de la memoria. En la b254 y la b255 está en `00564010` y `0055ffa0`; en la b253 no aparece esa forma.
- **Reproducido en la PC** con el mismo compilador y la definición de la Switch, en un crate de 30 líneas.
- **Arreglo:** `llvm-args: -enable-early-exit-vectorization=false` en `aarch64-nintendo-horizon.json`. En el ejemplo el bucle desaparece. Falta compilar y probar en la consola.
  Costo posible: los bucles con salida temprana van de a un elemento. Hay que medirlo contra la b253.
- **Comprobar en cada build:** `switch/scripts/perf/bucles_vacios.py ELF SÍMBOLOS 20`.

## Cambio de arma (24/12)

- Perfil de la b253 (40 cambios contra quieto): `reload_targets` cuesta unos 100 ms por cambio, mitad al guardar y mitad al sacar.
- `574d608af` (`controller_sequence.rs`, en la b256) **alcanzó para poco** (25/12, 40 cambios, con el perfilador). Cada cambio da dos cuadros lentos seguidos: de 135 a 117 ms de media,
  o sea de 84 a 73 ms de más sobre el cuadro normal. `reload_targets` sigue en 9,3 % del hilo principal durante la prueba (antes 9,8 de un total mayor: unas 19 % menos muestras).
- **Para la b258, sin compilar:** el resto está en `fn_00a31910`, que por cada hueso de cada animación soltaba el mismo controlador viejo y tomaba el mismo nuevo con dos operaciones atómicas
  (2,3 de los 9,3 puntos). Ahora se cuentan y se aplican de una vez al final de cada animación. Además recorría la tabla de huesos entera por cada uno (unos 2,7 puntos): ahora prueba primero el casillero
  donde estaba la última vez, comparándolo antes de usarlo. Modelo comparado con el original en 20.000 casos al azar: misma memoria y mismos borrados.
  Sólo con hilos reales; las pruebas siguen viendo cada operación. De los 73 ms de más por cuadro, unos 66 son `reload_targets`; estas dos cosas
  son cerca del 60 % de eso: como mucho, de 117 a unos 80 ms. **No desaparece.**
- Idea más grande, sin empezar: reconectar sólo las animaciones activas (8 como mucho) y dejar el resto para cuando se usen. Al guardar y sacar se hace todo dos veces y lo primero se tira.
  Riesgo: los interpoladores del controlador viejo se liberan, y una animación sin reconectar quedaría apuntando ahí. Hay que revisar todos los que las leen antes de intentarlo.
- Los `syNNN.txt` tienen que hacerse sin las marcas `$d`/`$x` de `nm`: tapan los nombres (pasó con los de la b256 y la b257, ya rehechos).

## Pelea con la b253: referencia, perfil y un cierre (24/12)

- **Referencia** (dos pasadas): antes 20,1; chica disparando 7,7 y girando 10,6; hormigas disparando 8,1; grande disparando 4,4; granadas 4,6–4,8. Mínimo libre 809 MiB.
  La ruta saca el cartel de reputación de los Powder Gangers antes de medir (`AddReputationExact 001558e6 0 100`): cortaba las pasadas.
- **Perfil** (`claude-b253-perfil-combate-2105`, enemigos sumándose, 7,4 → 3,2 FPS), en parte del tiempo de cada hilo:
  - Principal: 38 % esperando a los hilos de tareas, 17 % `main_update_non_render_safe_ai_tasks`, 13 % dibujo del mundo, 10 % sonido (con la b252 era 33 %, en otra pelea).
  - Hilo 32: ocupado 62 %; la física es 54 % (choques 33, integrar y resolver 20).
  - Lo que hoy decide el cuadro es la física. Lo próximo a medir es `NVSW_FISICA_HILOS=1`.
- **Un cierre:** `read of unmapped memory at 00000103 (in 0086e650 < 0086a850)` a los 180 s, tercera tanda de enemigos, con el perfilador. No está en ningún registro anterior.
  La repetición igual, con `NVSW_FAULT_LOG`, terminó bien. Causa desconocida.

## Phase: el fork se cerró y sigue en MCI (revisado 24/12, 23 h)

- `phase-1ne/nv-rs` quedó terminado en `d8cc35e0b`: desde `a1d13428d` sólo hay documentación, avisos de licencia y comentarios. Nada para integrar.
- El trabajo sigue en `phase-1ne/mojave-ci` (Mojave Conservation Initiative, GPLv3+, igual que este repositorio), revisado hasta `5848a1e17`. Primero quiere igualar al juego original;
  saca NVSE, JIP, JohnnyGuitar y UI Organizer (los usamos: no seguirlo entero). Nada de lo revisado apunta a FPS.
- **Sirve:** `153888fef` rayo contra el terreno (`00d24b50`), que falla cerca del borde de una celda; toca el mismo archivo que la b252 (`e9bdce302`), hay que unirlo a mano.
  `d2863eafb`, un pedido de memoria de 0xFFFFFFF9 a 0xFFFFFFFF bytes devolvía un bloque vacío: corrección chica en `mem.rs`.
  **Integrados los dos en la rama (después de la b256), sin compilar para la consola ni medir.** Rayos: 25.000 al azar iguales a la traducción original en un crate aparte; el código
  anterior falla en la misma prueba. Memoria: 118 pruebas de `mem::` bien. Al medir, mirar que los rayos (cuentas x87 paso a paso) no cuesten FPS.
- **A pensar:** `d7a16b1e3` escribe la partida al disco antes de cambiarle el nombre (protege de un corte; en la SD puede alargar el guardado). `fb6410999` termina los guardados en cualquier salida.
- **No conviene ahora:** `0ef0f7ced` busca la variable en cada lectura de un script (más lento en el principal) y `398fa9bd2` va con ése; `1fe5377ce` y el PR 44 sólo cambian valores
  extremos o NaN; `57446a08d` no afecta al juego (una sola corrida); el PR 20 es orden de código; el PR 15 es un cronómetro de sonido.

## Los avisos propios frenaban el juego (24/12)

- En el perfil de la pelea con la b253, `eprintln!` es el 3,4 % del hilo principal: unas 25 líneas en 80 s, cerca de 100 ms cada una (cuenta por la parte del tiempo, no cronometrada).
  `stderr` va a la SD sin búfer, con un `fsFileWrite` por cada pedazo del formato. Salían al terminar cada tanda de cargas (`[carga251]`, b251) y al armar caras (`[caras253]`, b253).
- **Arreglo, sin compilar para la consola ni medir:** `engine_core::avisos` los guarda en memoria y el latido los escribe cada 5 s, fuera del principal. Ahora están en `latido.txt` y `log.txt`,
  no en `deko3d-stderr.txt`. Regla: nada de `eprintln!` en el juego en marcha.
- Comprobar en la próxima build: el perfil sin `_eprint` en el hilo 6, y los tirones al cruzar celdas contra la b256.
- Sin explicar todavía: 5,3 % del principal en `mutexLock` durante la pelea.

## Un tirón cada 600 cuadros, nuestro (24/12)

- En todas las corridas miradas de la b251 a la b256, y en la partida del 24/12, hay tirones en los cuadros 600·k−1 y 600·k: en la partida, 61 de 443, cuando por azar serían 1 o 2.
  Exceso sobre el cuadro típico (b253 y b256; sólo los que el registro anota): mediana 60 ms el primero (hasta 121) y 48 ms el segundo. A 30 FPS, unos 110 ms cada 20 s.
- Dos trabajos del hilo principal caen ahí: `player_move.rs` abría `start.txt` y hacía `fsync` de `stderr` (marca «8r frame»), y `nvhost.rs` contaba el heap con `mallinfo` (línea «b250: memoria»).
  Que sean esos dos sale de leer el código y de la coincidencia exacta de cuadros; cuánto pone cada uno no está cronometrado.
- **Arreglo, sin compilar para la consola ni medir:** la marca sale sólo en los cuadros 1 y 600, y el heap libre lo cuenta sólo el latido (línea «bloque 115», cada 30 s), que ahora dice cuánto tardó.
- `mallinfo` toma el candado de malloc también desde el latido: si la cifra nueva es alta, puede frenar a los otros hilos cada 30 s y hay que espaciarla o sacarla.
- Comprobar en la b258: ningún tirón repetido en múltiplos de 600.

## La carga al cruzar de zona (25/12)

- El tirón mayor del recorrido de celdas (305 ms con la b256, 252 de ellos en `00c3dfa0`) es la espera por las cargas de prioridad 0 de la celda en la que se entra.
  La fila de celdas de adelante ya no cuenta: el arreglo `cell_entry_wait` está encendido. **Casi no pasa jugando:** una vez en la partida del 24/12 (118 ms). El recorrido vuela al triple de velocidad y no da tiempo
  a la precarga. No se toca: esperar menos es entrar a una celda sin sus objetos críticos.
- Lo que sí pasa jugando, en esa partida: 39 tirones de cruce, 3,0 s de exceso. La puesta de la rejilla (9 celdas entran, 9 a 14 salen) suma 1,0 s, hasta 296 ms en un cuadro.
  La mayoría de los otros son cuadros que descargan una sola celda en 5 a 10 ms y dejan **unos 55 ms de mediana sin nombre**.
- Descartado: que ese hueco sean los mensajes `[carga251]`. Ya estaba en la b229, con una mediana parecida (38 a 54 ms entre la b229 y la b241).
- **Para la b258:** el perfilador junta aparte las muestras del principal dentro de los cuadros largos («hilo 902», desde `NVSW_PERFIL_TIRON` = 80 ms). Correrlo en un recorrido a velocidad normal, sin `speedmult`.
- En la misma partida, fuera de los cruces, la espera en `Present` es lo que más suma: 10,5 de los 28,9 s de exceso. Es el hilo de dibujo o la placa, no la carga.

## b256 contra b253, pelea (24/12, 3 pasadas contra 2, relojes de fábrica)

- Ningún cierre. Tiros: grupo chico 8,0 a 9,6 FPS; hormigas 7,7 a 10,2; grupo grande 4,4 a 5,3. Giro en el grupo grande 4,8 a 6,8. Interior 38,5 y 38,7. Memoria libre mínima 812 a 864 MiB.
- Un tramo suelto de la b256 salió bajo (13,1 después del grupo chico; las otras dos, 23,0 y 22,1).

## La espera en `Present`: el hilo de dibujo ocupado (25/12)

- Partida del 24/12 (b253, con overclock): 100 tirones con más de 5 ms de espera en `Present`, 10,5 s en total. En los 26 mayores el hilo de dibujo figura ocupado con «trabajo propio», no esperando la ventana
  ni a la cola; en muchos, los envíos de la cola también tardan de 40 a 155 ms en ese cuadro. Dos cuadros solos suman el 29 %: 1.984 ms (un comando `Packets` de 1.562 ms) y 1.073 ms (789 creando pipelines).
- «Ocupado» es tiempo de reloj: incluye el rato en que el hilo no tiene núcleo. Hipótesis, sin probar: en la pelea compite por turnos (prioridad 0x3b) con el principal, la física, el sonido y las cargas en 3 núcleos.
- `NVSW_PRIORIDADES=nv-render=2c,nv-wgpu-submit=2c` existe desde el bloque 78 y seguía **sin medir**. Está en todas las builds: `serie-prioridad.sh b256`, pelea y celdas, ABBA.
  Mirar FPS, cuadros de más de 100 ms y que el sonido no corte (los dos hilos dejan de ceder el núcleo a los de 0x3b).
- El perfil de la pelea no sirve para esto: `perfil-host.txt` cortaba en 64 hilos y dejó afuera al de dibujo. Desde la b258, 256.

## Sombreadores en plena partida y la parada de 2 s (25/12)

- **Sombreadores:** en la partida del 24/12 el hilo de dibujo compiló tres con UAM: 197, 219 y 784 ms (los dos primeros, en menús). Cada uno se hace una vez y queda en la SD, así que las corridas de prueba
  no lo muestran: entre la b220 y la b256 hay sólo cinco en unas 230 corridas (b229 y b251). No es lo que frena esa partida; sí le va a pasar mucho más a quien empiece con la SD limpia.
- `NVSW_PIPELINE_FONDO=1` (b226) los hace en otro hilo, pero los objetos sin su sombreador no se dibujan hasta que está. Medido una vez con la b229 y sin ganancia. Queda apagado.
  Los programas compilados derivan de los del juego: no se reparten. Para testers, hacerlos en la carga o volver a medir este interruptor con la SD limpia.
- **La parada de 2.046 ms** (cuadro 24557): casi ningún hilo trabajó en ese cuadro (118 pedidos de memoria fuera del principal, ningún envío). Sin explicar. Las capturas de video no calzan con esa hora, aunque sin reloj
  en el registro no se puede asegurar. Desde la b258 el perfilador junta también el hilo de dibujo en los cuadros largos («hilo 903», con `NVSW_PERFIL_HILO2`).
- **Celdas, b256 contra b253** (dos pasadas nuevas de la b256, una de la b253): norte 28,5 contra 25,5 FPS; oeste 23,5 contra 22,7. Igual que en la primera pasada.

## Por qué el overclock casi no ayudó (partida del 24/12, b253)

- Se aplicó: `clkrst` leyó CPU 1428 y 1683, GPU 614,4 y memoria 1600 MHz. El port no fija la CPU: pide el perfil oficial (GPU a 460,8) al salir de cada carga, y sys-clk manda por encima.
- Lo más parecido a la misma escena: a 1020 MHz, 52 ms con unos 1.020 dibujos; enseguida, a 1683 MHz, 45 ms con unos 900. Un 65 % más de CPU, un 13 % menos de cuadro, y con menos dibujos.
  Al aire libre con 500 a 700 dibujos, a 1428 MHz: mediana de 44 ms. Las b239/b241 daban 40 a 41,6 ms a relojes de fábrica en otros lugares. No es un ABBA: indica, no prueba.
- Al aire libre el dibujo (unos 20 ms) y la cola (unos 10) terminan antes que el principal: subir la GPU ahí no puede ayudar.
- Lectura: el cuadro del principal no escala con el reloj de la CPU. Candidatos: esperas entre hilos y accesos a memoria que fallan la caché. La memoria contigua de la b257 prueba lo segundo sin overclock.
- La espera de 38 % en la pelea es toda `NV_SCRIPTS_AFTER_AI_TASKS` (`esperas.py`). Sigue la decisión anterior: no se quita. Se acorta haciendo más rápida la física (`NVSW_FISICA_HILOS=1`, en prueba).

## El camino crítico de la pelea grande (perfil de la b253, 25/12)

En % del cuadro, por sitio de llamada dentro de `0086e650` (`hijos.py`):

| Tramo | % | Qué corre |
|---|---:|---|
| Antes de lanzar las tareas de IA | ~14 | jugador 5,0; fin de cargas 5,7 (3,2 eran los `eprintln!` de `[carga251]`, ya arreglado); resto |
| Tareas de IA en el hilo 32 | 64,6 | paso de Havok 55,5; movimiento 3,8; detección 2,1 |
| Mientras tanto, en el principal | 64,7 | dibujo del mundo 14,5; sonido 10,3; **espera 38,4**; otros |
| Después | ~21 | scripts 3,7; `main_update_non_render_safe_ai_tasks` 17,0 (huesos 7,3; proyectiles 3,5; nodos, cadáveres y colas) |

- Los dos 64,6 coinciden: **ahorrar dibujo del mundo o sonido en el principal no acorta este cuadro**, sólo alarga la espera. Cuenta la física y los dos tramos en serie. Vale para peleas grandes; fuera de ellas manda el principal.
- Cuenta de lo que se puede ganar, si lo demás no cambia: un paso de Havok 40 % más corto quita 22 puntos, +28 % de FPS; sin los avisos, +3 %; los huesos en dos hilos, cerca de +4 %.
- El hilo 31 espera el 93 % del tiempo: hay un núcleo para `NVSW_FISICA_HILOS=1`.
- No seguir por ahora con el sonido para la pelea (candado de voces 2,2 %, bloques nuevos 1,6 %): está en el tramo que no cuenta.

### Cómo reducir la física (25/12)

**Dónde se va, en % del cuadro:** choques 33 (23 son cuerpos contra terreno y edificios: 9 buscar los triángulos, 13 probarlos), articulaciones e integración 20.

**Con todos muertos la pelea sigue costando.** `combate-grande-despues`, 30 pasadas de b250 a b256: entre 62 y 172 ms, sin relación con los dibujos
(1.250 en 63 ms, 750 en 172). En `combate-chico-despues` baja en escalones sin cambiar los dibujos (131 → 116 → 94 → 70 ms). Hipótesis, sin probar: cuerpos
que siguen despiertos. Una isla se duerme con más de 5 comprobaciones quietas (`00cf8da0`), una cada 4 pasos: al menos 24 pasos, 0,4 s a 60 por
segundo y 1,6 s a 15. Además, por debajo de 20 FPS la física va en cámara lenta (3 pasos de 16 ms por cuadro) y los cuerpos tardan más en caer y quedar quietos.

- **Para probarlo:** `NVSW_FISICA_CUENTA=1` (b258, apagado) escribe cada 2 s islas, cuerpos despiertos, animados, quietos e islas mezcladas (`[fisica258]`).
- **Descartado leyendo:** que Havok junte cadáveres en una isla. `m_minDesiredIslandSize` ya es 0 con `iSimType` 1. En el modo de varios hilos toma `+0xd4` de la
  configuración: ahí sí puede juntarlos. Mirar los tramos «después» con `NVSW_FISICA_HILOS=1`.
- **Candidato:** la búsqueda de triángulos se rehace en cada paso; `calcAabbAndQueryTree` acepta una caja guardada y `00d2d890` le pasa 0. Tope: 9 puntos, menos lo que
  cuesten los triángulos de más de una caja agrandada. Hay que invalidarla si cambia la forma.

**Búsqueda contra el terreno, escrita (b258, apagada, sin compilar entera ni medir): `NVSW_CAJA_TERRENO=1`.** `havok/caja.rs` le da a `00d2d4f0` la caja guardada que el
juego no usa. Se anula al crear el agente, al cambiar los filtros y cada 8 usos. Medir junto con `NVSW_FISICA_CUENTA=1` (`busquedas`, `ahorradas`). Mirar que nada atraviese el piso.

**`NVSW_FISICA_HILOS=1` en la b256: se cierra al cargar la partida** (`00d93ba0: the flag … is waited on for ever`, hilo 18). Ya no es la falla de la b254. Sigue apagada.
Causa muy probable, leída en el código: la señal (`+0x20` del grupo) la levanta siempre el hilo que exporta los resultados (`00d969e0`, trabajos 6 y 10), pero nuestra
versión dejaba de esperar tras un millón de lecturas, unas milésimas; al otro hilo le pueden sacar el núcleo más tiempo que eso. **Arreglado para la b258**
(`shared_step::wait_for_flag`): cede el núcleo, recién a los 10 s lo da por colgado y ordena la memoria entre núcleos. También la otra espera (`collide_entities_broad_phase_continuous`), que no
tenía tope. Falta la consola. Si anda, mirar además los tramos «después»: este modo sí junta cuerpos en islas.

**Otros ports con Havok:** Warband NX reparte esqueletos en 3 núcleos (+14 %) y guarda en la SD los árboles MOPP para cargar más rápido (batalla 1,1 → 0,5 s); Viblivion
usa `iNumHavokThreads=2` (acá, medido, no mejoró). No encontré en los revisados una optimización del cálculo de choques.

### Guiones del juego y lo que queda en serie (25/12, perfiles de la b253)
- Quieto afuera (56 ms por cuadro con el perfilador, ~18 FPS), % del hilo principal: guiones del juego 12 (referencias de las celdas 7,2; misiones y resto 4), sonido 4,6, física propia del jugador 4,5.
- **Aviso al kernel sin nadie esperando** (b258): `Shared::release` llamaba a `svcSignalProcessWideKey` cada vez que un hilo soltaba los datos de xNVSE (en cada
  contador de referencias de un guion). ~0,5 % quieto, ~0,15 % en pelea. Ahora avisa sólo si alguien espera; prueba con tres hilos en engine-core.
- Hilo de física en la pelea grande: registros internos de tiempo de Havok y TLS 0,9 %, candados 0,8 %, limpiar memoria 2,6 % sumando sus tres funciones. Ninguno mueve los FPS solo.
- Huesos (7,3 % en la pelea): `NV_PAR_BONES` ya los reparte y medido no ganó; no se repite.

### ¿Se calculan choques que no pueden mover nada? (25/12, a medir con la b258)
- La capa de los personajes vivos (8) choca con objetos fijos (1, 2) y terreno (13) en la tabla del juego (`InitFlags`), y `00cb6f70` no cambia la marca de choque
  (`+0x2a`) al pasar un cuerpo a «animado»: si nació «móvil», Havok sigue calculando su par contra el suelo, aunque ninguno de los dos pueda ser empujado.
- `NVSW_FISICA_CUENTA=1` ahora cuenta también `pares`, `inertes` (ninguno se mueve por la física), `inertes_vivos` y `cadaver_fijo`.
- Si los inertes son muchos, se podrían saltar. Antes hay que ver quién escucha esos contactos (sonidos de impacto, avisos del juego) para no perderlos.

**Quién escucha esos contactos** (leído el 25/12):
- En el mundo, el juego registra un oyente, `FOCollisionListener` (`00623cb0`), con un aviso por punto de contacto nuevo. Hace tres cosas:
  1. Sonido de choque, si la velocidad llega a `fMinSoundVel` y a 1. Un hueso vivo contra el suelo **puede** sonar (sólo se excluye la parte 0x11); con límite de tiempo por par de materiales.
  2. Daño por golpe a referencias con la marca de destruible (`0x1000000`), desde `fPhysicsDamageSpeedMin`: un personaje puede dañar así un objeto fijo destruible.
  3. Aviso a proyectiles de tipo 3 (`+0x224` es «es proyectil», no «es actor»). No hay proyectiles en estos pares inertes de personaje y terreno.
- Por cuerpo (`00c9c540`) sólo se enganchan telequinesis y `hkpProjectileGun`. Agua y espacio acústico leen al jugador con otro tipo de aviso: no tocar los pares del jugador.
- **Conclusión:** no saltarlos del todo. Si la cuenta da muchos, calcular los inertes 1 de cada 4 pasos (nunca los del jugador ni los de destruibles): el sonido
  llega con a lo sumo 3 pasos de atraso, aunque un roce de menos de 4 pasos se puede perder. Sin escribir hasta tener la cuenta de la b258.

**Limpiar memoria antes de usarla: 4,55 % del hilo 32** (25/12, perfil de la b253, pelea grande; con lo que llama). `with_stack` pone en cero cada marco local y el juego original no.
- Más caros: recorrido MOPP 1,38 (ya hecho); articulaciones 0,40; caja y consulta del árbol 0,38; vértices de contacto por triángulo 0,26; consulta MOPP 0,26 y 0,21.
- **Para la b258, sin compilar ni medir:** los cuatro últimos sin limpiar (1,1 % como máximo), comprobado leyendo quién escribe y quién lee cada byte del marco. Y una sola lectura del dato del hilo
  para las dos marcas de tiempo de cada triángulo (las marcas pesan 0,56 en total en esa lectura).
- **Afuera:** el armado de articulaciones (`hk_solver_build_jacobian_from_atoms_not_contact`, marco de 2.176 bytes): sin prueba de que nada se lea antes de escribirse.

**Listas chicas que el compilador dejó como llamadas** (25/12, mismo perfil): `[0, 0x10, ...].map(|k| load(...))` quedó sin incrustar en las funciones que más se usan. Suma cerca de 2,8 % del hilo 32:
matrices de 3 y 4 columnas 1,86, cuantizar cajas 0,38, `lanes_op` 0,27, puntas de cápsulas 0,23. **Para la b258, sin compilar ni medir:** escritas a mano en `maths::columns` y `columns4`, `capsule_aabb`,
`load_matrix` y `world_ends`, `calc_aabb`, `hkp_gsk_get_closest_feature`, `quantise` y `lanes_op`. Las lecturas siguen costando: se gana la llamada y la vuelta, no los 2,8 enteros. En el hilo principal casi no aparece.
Con `quien_paga.py` (fuera del repositorio) se ve qué sitio paga cada función: lee la instrucción de llamada de cada dirección del perfil.

**Más del hilo principal, para la b258** (25/12, perfiles de la b253; sin medir):
- La escena extraída entraba al paquete de dibujo con un `memmove` por palabra: 0,68 % quieto. Ahora de a palabras enteras. 83 pruebas de `d3d9-stream` bien.
- La inversa de la raíz del esqueleto se calculaba por cada malla con piel: 1,06 % quieto, 0,54 en pelea. Se guarda la última y se reutiliza si el origen es igual bit a bit (`NVSW_INVERSA=0` lo apaga). Sin compilar.
  Cuánto acierta no está medido: supone que las mallas de un personaje comparten raíz y se actualizan seguidas.
- La raíz cuadrada de la unión de esferas, directa en vez de por el despacho genérico: 0,2 como mucho. Sin compilar; la prueba de la familia ahora la nombra por dirección, sin correr.
- **Descartado:** el candado de las voces (2,24 en pelea) ya se suelta entre voz y voz desde la b250; los avisos `a section of…` salen una vez por lugar y casi todos cargando; leer la palabra de control x87
  es una instrucción; `x87_dot3_store32` (2,4 quieto) ya tiene un camino normal de 47 instrucciones y reescribirlo lo deja en 41.

**Prioridades del hilo de dibujo, celdas (25/12, b256, ABBA): descartadas.** `NVSW_PRIORIDADES=nv-render=2c,nv-wgpu-submit=2c`: norte 28,36 contra 28,53 FPS, oeste 23,46 contra 23,52. En la pelea tampoco ganó.

**Las partículas en otro hilo: descartadas** (25/12, b256, ABBA, quieto afuera: 22,40 contra 22,40 FPS, sin cierres). Lo que se había pensado: Quieto afuera, la cola `011ca174` gasta 4,8 % del principal en los controladores de los sistemas de partículas (el cálculo
del sistema, 2,5; lo que emiten, 2,0) y dibujarlas, 1,4. El juego trae `General:bUseThreadedParticleSystem` (0 de fábrica): `NiParticleSystem::UpdateSystem` entrega el cálculo a un hilo de tareas. **Tope: 2,5 puntos.**
Sólo se probó en el bloque 17, a 11 FPS, junto con otras: no se podía ver. Prueba: `NVSW_INI=General:bUseThreadedParticleSystem:1` en la b256, celdas, ABBA; mirar cierres y que humo y chispas se vean igual.

**Guardar partida: de 0,5 a 3,6 s en un solo cuadro (25/12, en estudio).** Hay al menos dos partes, y no van juntas:
- *Espera de las rutas.* `00850ba0` es `BGSSaveLoadManager::StartSaveGame`: pausa `PathManager` e `IOManager` y gira hasta que terminan las búsquedas de camino en curso (no entran nuevas: `00aa6220` reserva
  la escritura). Encaja con el guardado de 2046 ms (principal 396 pedidos de memoria, otros hilos 162.339). La b258 anota `save: waited N ms`. Salida posible: pedir la pausa y empezar a guardar recién cuando
  esté lista, como ya hace el juego con `NavMeshObstacleManager` (estado 1).
  **Escrito para la b258, sin compilar** (`early_pause` en `save/manager_ops.rs`, `NVSW_GUARDAR_PAUSA=0` lo apaga): sólo los guardados en cola (puertas, esperas, guiones). Espera como mucho 90 cuadros
  y después guarda como antes. El guardado rápido y el del menú siguen iguales. Simulado (300 partidas al azar, tiempos inventados): espera por guardado de 54 a 5 cuadros, ninguna pausa queda puesta, y el
  `NavMeshObstacleManager` deja de quedar trabado cuando un guardado le levanta la pausa (pasa con la lógica original). Mirar en la b258: `save: the paths paused N frames ahead` y que los personajes caminen después.
- *El guardado en sí* (perfil de la b256, 25/12, 14 guardados al aire libre): cuadros de 432 a 695 ms, mediana ~460, contra ~44 de uno normal. Coincide con la mayoría de los de las partidas reales (420 a 690).
  Reparto aproximado de los ~415 ms de más: recorrer y anotar los objetos **55 %** (los personajes, casi 40), **la foto de la partida 29 %** (el principal espera al hilo de dibujo para leerla), la espera de las rutas 7 %, lo demás 9.
  Escribir el archivo pesa poco (~5 %). La copia a la SD no entra en la prueba, pero va en un hilo aparte.
- **La foto, para la b258:** `NV_SAVE_PICTURE_LATER=1` ya existía (escribe el cuerpo mientras el dibujo trabaja y pone la foto al final), pero sólo en `TESSaveLoadGame`, que New Vegas no usa para guardar.
  Conectada a `BGSSaveLoadHeader::SaveHeader`. **Apagada, sin compilar para la consola ni medir.** Tope: ~100 ms por guardado. Antes de encenderla: que la partida cargue, que la foto se vea y que el resto del archivo
  sea igual que sin ella.
- Quedan sin explicar del todo los guardados de más de 1 s: la espera de las rutas (arriba) y los que coinciden con una carga de zona.

**Referencias:** `momusdigital/fnv_decomp`, `f3_decomp` y `f4_decomp` (CC0) traen los nombres originales por dirección (`// @fnv 0x...`): buscar ahí qué es cada `fn_00XXXXXX` antes de dar una función por vista.
`f4_decomp` (Fallout 4 de PC, `a401d70`) trae unos 6.200 nombres `Clase::función` en los comentarios; buscar por nombre, no por archivo. El port a PS Vita quedó abandonado.

**Qué hace Fallout 4 con lo que a nosotros nos cuesta (25/12, leído en `f4_decomp`, nada portado).**
- *Un cuadro son listas de trabajos con nombre y puntos de encuentro* (`140cbc250`, 6 hilos por omisión): `DuringMainRender`, `ActorUpdate`, `AfterActorUpdate`, `RagdollVelocity`, `AfterPhysics`, `PostPhysicsUpdate`, `CellAttach`...
  Las tareas se toman de una lista común; acá las clases de trabajo tienen hilo fijo (31 y 32).
- *Cada personaje es un trabajo* (`ProcessLists::UpdateActorAnimScenegraph`, `140f0d1d0`), y se puede porque las escrituras a la física se guardan y se aplican después (`hknpBSWorld::DeferPhysicsCommands`).
  Es la pieza que nos falta: sin ella guiones, personajes y física escriben sobre lo mismo (por eso no se quita la espera de `NV_SCRIPTS_AFTER_AI_TASKS`). **Idea a estudiar**, grande.
- *Descarte por grupos* (`CullingJob::BatchCull`, `141cd0ce0`): los hilos piden grupos de una lista con un candado cortísimo. Acá se midió repartirlo (`NV_PAR_RENDER`) y se hundía; la corrección está en la b257, sin medir.
- *Guardar*: también en el hilo principal y de una vez; escribir primero en memoria ya lo hacemos. Pero la espera de las rutas (`PathManagerImpl::Pause`, `1424a7a40`) cede el procesador en cada vuelta (`Sleep(0)`,
  y `Sleep(1)` después de 10.000); New Vegas gira sin soltarlo. **Escrito para la b258** (`Sleep(1)` en `00850ba0`, sólo en la consola, sin compilar ni medir): vale también para el guardado rápido y el del menú.

**Mover trabajo del hilo 32 al 31: no hay nada que ganar** (25/12, perfil de la b253, pelea grande). Antes del paso de Havok el 32 hace detección (2,2), movimiento (3,8)
y menores; el 31 trabaja en paralelo unos 9 puntos (animación, combate, magia, actores altos). Los dos llegan ocupados al paso; el 31 queda libre recién cuando Havok
empieza (espera la etapa 7 del 32: 52,8). Lo que baja el cuadro es el paso mismo: dos hilos, terreno guardado o menos pares.

**Contar en la PC:** `lector_pares.py` y `pc-nvrs.py` (fuera del repositorio, en las medidas) leen desde afuera la memoria de la versión de Phase del 23/12 y cuentan los mismos
pares que `NVSW_FISICA_CUENTA=1`. Sirve para cantidades, no para tiempos.

**Quieto afuera: la actualización de la escena** (25/12, perfil de la b253; 56 ms por cuadro con el perfilador, antes figuraba mal como 56 FPS). `update_downward` 26,2 %
del hilo principal, en dos partes grandes:
- Esqueletos (`0096c860` → `00493bd0`): 12,3. Repartirlos con `bTaskletActorSceneGraphUpdates=1` ya se midió (b249) sin ganancia clara, y `NV_PAR_BONES` tampoco: no repetir.
- Cola `011ca174` (`00552570`): 5,8. No repite el cálculo de los esqueletos: son nodos de la celda con partículas, que el hilo de tareas saltea (byte +6 de los datos,
  `00c1ad90`) y deja al principal. Recorre todas las mallas del nodo, no sólo las partículas; lo que sobra es a lo sumo unos 3 puntos, sin contar todavía.
- `skin_bound` (esfera de cada malla con esqueleto, unión hueso por hueso): 3,4. Candidato chico a escribirse de a cuatro números, con resultado idéntico bit a bit.

**Mapa de referencias pendientes, recorrido vacío en cada cuadro (b258, encendido; `NVSW_MAPA_VACIO=0` lo apaga).** `fn_00448cc0_limited` busca cada cuadro qué modelos
hay que empezar a cargar, y para eso revisa todas las casillas del mapa una por una con la búsqueda completa (`0044e550`), aunque no haya nada: 3,0 % del hilo principal
quieto afuera, 0,6 en pelea (perfil de la b253). Ahora saltea bajo el mismo candado las casillas de cabeza nula y busca como antes desde la primera ocupada o la última.
Vale también para `0044c640` y `00906570`. Modelo comparado en 60.000 mapas al azar: mismo resultado y mismo estado del iterador. Falta compilar (CI) y medir.
En ese caso el hilo principal casi no espera (~2 %): cada ahorro ahí llega al cuadro. La maquinaria de llamadas (`vcall`, `call`, `typed_overridden_listed`…) suma ~6 % y ya estaba afinada.

**Guiones: el envoltorio de xNVSE por línea (b258).** `evaluate_line` pedía cinco veces la ficha del hilo (hilo actual, candado de `ext::<Nvse>`, dos diccionarios) por cada
línea de guion; ahora dos. `run` e `init_action_list` bajan de tres a una antes de la llamada. `contexts` + `lines` pesan 1,55 % del hilo principal quieto afuera (perfil de la
b253): se espera recuperar alrededor de la mitad. Sin interruptor: mismo comportamiento, 691 pruebas de `nvse` bien. Queda `site_handlers` (1,2 % con lo que llama adentro).

**Guiones: la anotación de cada llamada envuelta (b258).** `Engine::call_next` buscaba tres veces en un diccionario por hilo para anotar y borrar una sola entrada, y cada línea de guion pasa
dos veces por ahí. Ahora es una lista corta con el hilo en cada entrada. Pesa 0,66 % propio quieto afuera y 0,31 en la pelea (perfil de la b253): **es el tope, se recupera una parte.** Sin interruptor.
40 pruebas de la parte y 691 de `nvse` bien; en `engine-core` fallan sólo las dos viejas de familias. `site_handlers` propio pesa 0,18: no vale tocarlo.

**Sonido: cada disparo copiaba sus muestras dos veces (b258).** `fresh_samples` pedía el bloque, lo llenaba de ceros y después copiaba encima: 1,56 % del hilo principal en la
pelea (perfil de la b253), 1,19 en el pedido y los ceros y 0,37 en la copia. Ahora copia directo de a 4 KB; si no hay memoria el sonido se pierde como antes. La copia pasará a pagar
parte de lo que pagaban los ceros (traer la memoria), así que se espera recuperar entre 0,4 y 0,9. 73 pruebas de `dsound` bien. Sin interruptor.
Los impactos de bala (2,96 en la misma pelea) son trabajo del juego repartido entre manchas, casquillos y heridas: nada que sobre a la vista.

## Revisión de la física por phase-1ne (25/12)

Leyeron la rama, sin medir en la Switch. Su cuenta: los arreglos seguros juntos darían 5 a 15 % del tiempo de física; las palancas grandes siguen siendo `NVSW_FISICA_HILOS` y
`NVSW_FISICA_PASOS`. Contrastado con el perfil de la b253 en pelea (% del hilo 32; Havok es 55,5):

| Lo que señalan | Peso medido | Estado |
|---|---:|---|
| Recorrido del árbol MOPP (`00dd1400`): 640 bytes a cero por recursión y el gestor de memoria por hoja | 3,2 el recorrido entero | Confirmado; hecho para la b258, sin compilar ni medir |
| Choque contra triángulos (`bv_tree_process`): copias palabra por palabra, transformación y cápsula recalculadas | 13,2 el paso por triángulos | Copias confirmadas: de a 16 bytes para la b258 (100.000 copias al azar iguales en un modelo), sin compilar ni medir. Falta lo que se recalcula por triángulo |
| Resolver contactos (`solver::iterations`) y armarlos (`hk_simple_contact…build_jacobian`) | 6,3 y 2,8 | Sin verificar; cuidado con el orden de redondeo x87 |
| Poner en cero (todo el hilo) | 1,6 | Conocido y repartido |
| Lecturas de TLS (todo el hilo) | 0,9 | Conocido |
| Eventos TOI | 0,8 | Chico |

## NoXblivion 1.4, novedades de Phase y la lista de funciones que no se aplicaba · 25/12

**La lista de funciones calientes no se aplicó en la b256 ni en la b257.** Apagar una opción del compilador en `aarch64-nintendo-horizon.json` (`3ae13f3f0`) cambió la marca de paquete de todos los nombres: de 8.680 quedaron
165, y el enlazador no avisa. Rehecha con los nombres de la b257 y los perfiles de pelea (b253), quieto y armas (b256), casino y celdas (b241): 7.081 funciones, 5,8 MB, 87,8 % de las muestras. Las 1.850 más usadas
ocupan hoy 1.371 páginas de 4 KB y juntas unas 496 (la TLB de segundo nivel del A57 tiene 1.024 entradas). **Sin medir**; en el bloque 34 ordenar no ganó nada solo. Límite: 634 nombres (89 de los 300 primeros) llevan un sufijo
`.llvm.N` que cambia en cada build y se pierden. Para arreglarlo del todo hay que rehacer los nombres en el CI y enlazar otra vez: pide permiso. `scripts/perf/orden_cubre.py` avisa si no se aplicó.

**[NoXblivion](https://github.com/jorgespfear/NoXblivion) 1.4** (Oblivion de 360, Switch 1, deko3d; **sin licencia: sólo referencia**). Dicen 31–32 → 51–52 FPS en una calle con gente, quieto y con su perfil liviano (saca sombras y
reflejos). Combate y sesiones largas, sin probar por ellos.
- *Objetos tapados:* 46 a 56 % de sus dibujos no dejan ni un píxel. Consultan a la GPU y saltan los que dieron cero dos veces, con revisión cada 4 u 8 cuadros; los grandes, sólo con la cámara quieta. Acá: primero contar cuántos son;
  `wgpu-dk` todavía no tiene consultas de oclusión. Riesgo: que algo aparezca de golpe al girar. Sirve al aire libre y en interiores, no en la pelea grande (ahí manda la física).
- *Lectura de textura emitida junto con otra instrucción:* dicen haber comprobado en consola que uam calcula mal en ese caso (`TargetGM107::canDualIssue`). Nuestro uam tiene la misma función sin esa excepción. Candidato para la mancha gris del
  terreno y otros defectos, **sin comprobar**. Obliga a recompilar todos los sombreadores: probarlo aparte.
- *Repetir dibujos iguales:* ya lo hacen nuestras plantillas. *Ordenar funciones por quién llama a quién* (grupos de 64 KB) y PGO: para después.
- No van con la meta de calidad: animar menos a los personajes lejanos, sombras cuadro por medio.

**Phase, `mojave-ci`, de `5848a1e17` a `b4d2d8fff`:** nada que integrar por velocidad. Las cuentas en flotantes de las claves de animación y de la búsqueda de caminos tocan funciones que suman alrededor de 0,3 % en nuestros perfiles, y son sobre todo arreglos
de exactitud. Lo demás: ruleta, taller y tienda, un cierre con `save NOMBRE 1`, documentación y CI. También sacaron de su repositorio el código de JIP LN, xNVSE, JohnnyGuitar y UI Organizer; acá siguen.
