# Relevo para otra sesión · NVRS-NX · 26/12/2026

Port de nv-rs (Fallout: New Vegas en Rust) a una **Nintendo Switch Lite** con deko3d. **Meta: 30 FPS estables con los relojes de fábrica y la calidad
de la versión de PC** (perfil `medium.ini`). No se ganan cuadros bajando gráficos. **Esta página manda sobre las demás si se contradicen.**

## Orden de lectura

1. Esta página: estado, próximo paso, reglas y herramientas.
2. [PROBLEMAS.md](PROBLEMAS.md): los problemas más grandes, con medidas, y lo descartado.
3. `../PLAN-HILO-PRINCIPAL.md`: el resumen del principio; después es un registro por fecha. **Buscar ahí antes de proponer algo.**
4. Según haga falta: `../AGENTS.md` (trampas y bitácora), `../upstream-sync.md` (antes de integrar algo de Phase), `../RENUT-Y-OVERLAYS.md` (otros ports).

`../PLAN-CPU.md`, `../PLAN-DEKO3D.md`, `../PLAN-DESPUES-DE-PHASEONE.md`, `../CAMBIOS-CODEX.md`, `../FREEBUFF.md` e `../inventario.md` son historia.

## Estado de las builds

| Build | Estado | Usar |
|---|---|---|
| b176 | Referencia vieja y estable, en la ruta principal de la SD | De respaldo |
| **b253** | Medida. Un cierre en una pelea larga | Reemplazada por la b257 |
| b254, b255 | Cierres por un error del compilador, ya esquivado | No |
| **b256** | Terminada. Más rápida que la b253 en casi todo y sin cierres con la configuración normal | Base de comparación |
| **b257** | La b256 más memoria contigua, `NV_PAR_RENDER` y lectura adelantada. **Pelea: +22 a +66 % en casi todos los tramos** contra la b256 (2 pasadas ABBA); celdas +3,2 y +0,8 %; Wrangler +14 a +22 %, los demás interiores iguales o hasta +3 %. Sin cierres en las rutas ni en 25 minutos jugados por el usuario, que la sintió mejor | **La recomendada para jugar** (decisión del usuario, 25/12). Publicada para testers (`switch-b257`). Falta una sesión larga |
| **b258** | La b257 (memoria contigua) más lo de la lista de abajo. Jugada 22 minutos sin cierres. **No aprobada:** un toque corto de ZR a veces no dispara (visto jugando; el 3 de 20 de las pruebas era un error de medición) y hay disparos que suenan tarde o faltan | No |
| **b259** | La b258 más guardado seguro, menos cola de sonido y el rastro de ZR (lista de abajo). ZR 60 de 60 en prueba, sonido sin cortes de cola y guardado bien (PROBLEMAS.md). **En la ruta B.** El usuario jugó una partida con el rastro (144 toques) y ZR todavía pierde algunos: el arreglo va para la b260 | Todavía no: el usuario no la aprobó (25/12) |
| **b260** | Todo lo de la b259 más ZR, el menú «Mods», la carpeta `mods` y los ajustes del usuario del 25/12 (lista de abajo). Commit `f50e20b29`, CI `51895859841`: **compiló bien e instalada en la ruta B el 26/12. Sin probar.** Hereda `NVSW_COMPRESION=1`, sospechosa de la imagen rota de la b259 | No, hasta probarla |

- El código de la b258 está en `local/switch-phase-b222`, ya unido con la b257 (`local/switch-phase-b255-cinco`).
- **Qué parte de la b257 ayuda: la memoria contigua** (tabla en PROBLEMAS.md). `NV_PAR_RENDER` y `NVSW_ADELANTO` no suman nada visible en pelea.

## Próximo paso, en orden

1. **La b256 está terminada** (25/12). `NVSW_BARRERA_LIGERA=1` no cambia nada; `NVSW_COMPRESION=1` da +2 a +4 % con la misma imagen y queda encendida en la b258. `NVSW_FISICA_HILOS=1` se cerraba al
   cargar: resuelto en la b259, pero en pelea la mejora es chica o ruido; sigue apagada.
2. El perfil de guardar ya está leído (en el plan y en PROBLEMAS.md).
3. Las pruebas de la b257 terminaron. En la b258 queda la memoria contigua; `NV_PAR_RENDER` y `NVSW_ADELANTO`, apagados (se encienden con `=1` y `=192`).
4. La b259 se pidió con la b258 sin aprobar, con permiso del usuario, porque trae el rastro de ZR. Si `engine-typed` no compila, arreglar y repetir. **Regla del usuario: una build nueva sólo cuando la anterior está probada entera y revisada.**
5. La b259 está medida y jugada con el rastro, sin aprobar. La b260 se pidió el 26/12 con permiso del usuario, sólo para ver si compilaba: compiló. Instalada el mismo día a su pedido. **Copiar mods a la SD necesita su OK.**
   Después: la página «Mods», el toque de ZR y ESM Fixes con y sin (PROBLEMAS.md, «Mods revisados»). La prueba del refugio con `NVSW_COMPRESION=0` está en pausa: no retomarla sin que la pida.
6. **PGO sólo después de que una build pase todas las pruebas.** Mostrar antes el cambio del CI y esperar respuesta.

Mientras la consola mide, se puede leer código y escribir para la build siguiente. No para agregarle cosas grandes: cuanto más junte, más cuesta saber qué rompió algo.

## Qué trae la b260 y cómo comprobarlo (compiló el 26/12; sin probar en la consola)

| Cambio | Interruptor | Qué mirar |
|---|---|---|
| Un toque de ZR que cae mientras el arma vuelve a reposo se guarda hasta 400 ms y se presenta una vez más. Sólo armas de fuego no automáticas, fuera de VATS y sin recargar | `NVSW_TOQUE_GUARDADO=0` lo apaga | Con `NVSW_RASTRO_TIRO=1`: ningún `SIN BALA` con capas `[2, 2, 2]`; nunca dos balas por un toque |
| Página «Mods» en el menú principal: activar, desactivar y ordenar mods y plugins | `NV_MODS_MENU=0` la apaga | Gris del apagado, posición de los botones, resaltado al mover, sonidos |
| Carpeta `mods` al lado de `Data` (uso en `../README.md`); vale al reiniciar | `NVSW_MODS=0` la apaga | Líneas `[mods]` de `log.txt`; sin mods activos, el juego igual que antes |
| Un mod que trae un maestro del juego (`FalloutNV.esm`, un DLC) no lo cambia de orden | — | Que las partidas carguen con ESM Fixes activo |
| Ajustes del usuario del 25/12 en `switch/config/` | — | Su serie de comparación quedó sin terminar (PROBLEMAS.md) |

## Qué trae la b259 y cómo comprobarlo

| Cambio | Interruptor | Qué mirar |
|---|---|---|
| Guardado: la partida vieja pasa a `.nvsw-old` hasta que la nueva tiene su nombre; si se cortó en el medio, vuelve al arrancar | — | Sobrescribir una partida descartable: que cargue y no quede `.nvsw-old`. `[guardado259] recuperado` en `log.txt` sólo tras un corte |
| Cola de sonido de 6 bloques (128 ms) en vez de 8 (171 ms) | `NVSW_SONIDO_BUFERES`, 4 a 8 | Que no haya cortes en pelea ni al cargar; disparo menos tarde |
| Rastro de cada toque de ZR | `NVSW_RASTRO_TIRO=1` (apagado) | `[tiro259] toque N` en `log.txt`. Cada línea sale con el toque siguiente: dar uno de más. `pasos ms:acción/grupo`, con `F` si el juego frena el ataque |
| Física en dos hilos: reserva y creación de hilos comprobadas, señal atómica | `NVSW_FISICA_HILOS=1` (apagado) | Que cargue y no se cierre |

## Qué trae la b258 y cómo comprobarlo

| Cambio | Interruptor | Qué mirar |
|---|---|---|
| Física en dos hilos | `NVSW_FISICA_HILOS=1` (apagado) | Que cargue y no se cierre; pelea grande |
| Búsqueda de triángulos guardada entre pasos | `NVSW_CAJA_TERRENO=1` (apagado) | Que nada atraviese el piso |
| Contador de física | `NVSW_FISICA_CUENTA=1` (apagado) | `contarlo tomó N us`; sólo mide |
| Mapa vacío, sin revisar casilla por casilla | `NVSW_MAPA_VACIO=0` lo apaga | FPS quieto al aire libre |
| Inversa de la raíz del esqueleto guardada | `NVSW_INVERSA=0` lo apaga | Personajes bien dibujados |
| Autoguardado que pide la pausa antes | `NVSW_GUARDAR_PAUSA=0` lo apaga | `save: the paths paused N frames ahead`; que los personajes caminen después de guardar; cargar una partida con un autoguardado en cola (antes de la revisión podía quedar colgado) |
| Caché de sonido de 16 MB y 2 MB por sonido, en la copia de `Fallout.ini` que lee el juego | `NVSW_SONIDO_CACHE=0` deja la original | Disparos seguidos sin silencios; `b258: caché de sonidos, 2 de 2 claves` en `log.txt` |
| Compresión del color, encendida | `NVSW_COMPRESION=0` la apaga | Pip-Boy, V.A.T.S. y exterior de día |
| Los toques cortos del gatillo no se pierden (`peek_state`) | — | Rifle semiautomático en pelea: cada toque de ZR, un tiro |
| El registro guarda lo que no pudo escribir (`log_file`) | — | Leer `log.txt` durante una pasada: que no falten líneas |
| Funciones más usadas, juntas (la lista no se aplicaba desde la b256) | Al compilar: `NVSW_SIN_ORDEN` | `orden_cubre.py` con el ELF; después, FPS |
| Medidor de trabas del dibujo | — | `[traba258]` en `deko3d-stderr.txt`: con poco tiempo en el procesador, el hilo esperaba o no tenía núcleo; con casi todo, trabajaba |
| Una prueba con `NVSW_INI` ya no deja las claves de la caché de sonido en `FalloutPrefs-switch.ini` | — | Comparar el archivo antes y después |
| La espera de los guardados cede el procesador | — | `save: waited N ms` |
| La foto de la partida se lee al final del guardado | `NV_SAVE_PICTURE_LATER=1` (apagado) | Con una partida de prueba: que cargue, que la foto se vea y que el resto del archivo no cambie |
| Cambio de arma: contadores y huesos | — | Dos cuadros de ~117 ms por cambio en la b256; mejor caso calculado, ~80 |
| Guiones, sonido, matrices y árbol de choques sin copias de más | — | Que guiones y sonido funcionen |
| Dos arreglos de Phase: rayos contra el terreno al borde de una celda y pedidos de memoria enormes | — | Que los rayos no cuesten FPS |
| Avisos propios fuera del hilo principal | — | Ningún tirón en cuadros múltiplos de 600 |

## Reglas que no se rompen

**Público y privado**
- El repositorio es **público**: nada de datos del juego, partidas, direcciones, nombres, IP ni shaders compilados o derivados de los de Bethesda.
- Nada a GitHub sin permiso del usuario. No integrar PR abiertos o en borrador sin que lo decida. Commits con la dirección `noreply`.
- Código GPL o sin licencia de otros ports: leerlo, no copiarlo. `fnv_decomp`, `f3_decomp` y `f4_decomp` son CC0.

**PC**
- **No compilar `engine-typed` ni lo que depende de él** (`nvswitch`, `host`, `engine`): la PC tiene 7 GB y se corta la sesión. Va al CI, `switch-build.yml` con `jobs=1` y `uam=renut`, 50 a 120 minutos.
- Sí se pueden probar los paquetes chicos (`engine-core`, `d3d9-wgpu`, `wgpu-dk`, `nvse`), con un tope de 3 GB de memoria. En `engine-core` fallan dos pruebas viejas conocidas (`families_past_31_…` y `families_after_a_setup_…`).
- No borrar nada que no hayas creado sin mirarlo y preguntar. No usar `git stash` a secas: hay otros worktrees.

**Consola**
- La presta el usuario: pedirla. Sólo con el juego cerrado y en HOME; una medición por vez; no consultarla mientras corre otra o el usuario juega.
- **No tocar sus partidas** (sólo leer) ni sus ajustes: `FalloutPrefs-switch.ini`, sys-clk, SaltyNX y `fnv.toml`. Al terminar, reponer su `entorno.txt` y comprobar que la partida 17 siga idéntica.
- Después de subir un NRO, bajarlo y comparar el SHA-256. No borrar archivos de la SD: sugerirlos.
- Sin overclock. Nunca `iTexMipMapSkip=1`. Pocas escrituras en la SD.

**Código**
- Si la función tiene versión nativa (`Typed from <dirección>` en `engine-typed`), el cambio va ahí y no en `engine-*/src/units/`.
- **No quitar `NV_SCRIPTS_AFTER_AI_TASKS`:** sin esa espera, los guiones y la física escriben a la vez los mismos datos.
- Cada cambio arriesgado, con su interruptor. Decir qué está medido y qué no.

## Medir

Los guiones están fuera del repositorio, en `~/fnv/medidas/guiones-claude/`. Cada serie comprueba que la consola esté libre, repone la configuración y verifica la partida.

| Para | Guion |
|---|---|
| Revisar una build bajada del CI | `revisar-build.sh bNNN` |
| Subirla a la ruta B | `instalar-prueba.sh bNNN`; volver a la b253: `instalar-b253.sh` |
| Prueba general | `serie-prueba-1.sh`, `serie-prueba-2.sh` |
| Comparar con y sin una variable, en orden ABBA | `serie-variante.sh bNNN nombre ruta.txt "VAR=valor"` |
| Cuánto tarda en oírse un disparo, con dos tamaños de caché | `serie-sonido.sh bNNN`, después `busca_disparos.py` |
| Perfiles | `serie-perfil-pelea.sh`, `serie-perfil-armas.sh`, `serie-perfil-guardar.sh` |
| Leer un perfil | `perfil_hilo.py`, `quien_paga.py`, `hijos.py` |
| Leer un cierre | `rastro.py` con `NVSW_FAULT_LOG` |

- Rutas: `ruta-celdas.txt` (aire libre), `ruta-combate.txt`, `ruta-interiores.txt`, `ruta-armas-quieto.txt`, `ruta-cruce-normal.txt`.
- **Las peleas no se repiten iguales:** diferencias chicas ahí no prueban nada. Los tirones no se miden con el perfilador puesto.
- `PÁNICO … nvhost.rs:1766` al principio de cada registro es la prueba de arranque, no un error. El aviso de que las partidas no se guardan sale sólo en las rutas, a propósito.
- Los NRO y ELF están en `~/fnv/nro/bNNN/`; los viejos, en la SD externa. Con la configuración regional en español, usar `LC_ALL=C` para `awk` y `sort`.

## Referencias

- `~/fnv/repos/fnv_decomp`: nombres originales por dirección (`// @fnv 0x…`). **Buscar ahí qué es cada `fn_00XXXXXX`.** Leerlo con `git show origin/HEAD:ruta`, que es más nuevo que la copia.
- `~/fnv/repos/referencias/decomp-1225/f4_decomp`: Fallout 4 de PC, el mismo motor más nuevo. Buscar por nombre `Clase::función`. Lo hallado está en el plan.
- [Página de progreso de Phase](https://phase-1ne.github.io/nv-rs/): una foto del 23/12 de quién hizo qué, por sistema. Datos en `data/progress.json`. Su `main` tiene las 47.770 funciones nativas;
  **a esta rama le faltan 257** (137 son las que envuelven los extensores). Cruzadas con los perfiles de la b253 y la b256, ninguna pasa del 0,06 % propio en el hilo principal: no traerlas por velocidad.
- Phase: revisado hasta `b4d2d8fff` de `mojave-ci`. Falta decidir sobre `d7a16b1e3` y `fb6410999`.

## Mapa del código

| Sistema | Traducción original (`crates/`) | Qué tiene |
|---|---|---|
| Juego | `engine-fallout-*` | IA, combate, misiones, guiones, celdas, menús |
| Havok | `engine-havok` | Choques, cadáveres, articulaciones |
| Gamebryo | `engine-gamebryo` | Escena, animación, partículas |
| Bethesda | `engine-bs` | Sombreadores, sonido, archivos, sistema |
| Base | `engine-core` | Memoria, hilos, cuentas x87 |
| SpeedTree | `engine-speedtree` | Árboles y plantas |
| **Versión nativa de todo lo anterior** | **`engine-typed`** | Lo que corre de verdad: los cambios van acá |
| Switch | `nvswitch`, `wgpu-dk` | Arranque de la consola y dibujo con deko3d |
| Dibujo | `d3d9-stream`, `d3d9-wgpu` | De Direct3D 9 a `wgpu-dk` |

## Qué espera el usuario

Respuestas en español, cortas y con el resultado primero. Si algo dicho antes estaba mal, corregirlo a la vista. Avisarle cuándo la consola queda libre. Pendiente contarle, al
terminar las series: qué mejoró, qué no y qué build usar. Falta su opinión sobre el sonido de la b253 y su decisión sobre `NVSW_FISICA_PASOS=2`.

## Perfiles guardados

`perfiles/` tiene el hilo principal en ms por cuadro: casino y aire libre (b241) y pelea (b250). Los renglones inclusivos se solapan: no se suman. **En la de aire libre, `script_run`
marca 9 ms, pero casi 6 son el teletransporte de la propia ruta.** Los de la b253 y la b256 están resumidos en PROBLEMAS.md.
