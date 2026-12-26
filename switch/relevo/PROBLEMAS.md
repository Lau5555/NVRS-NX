# Los problemas más grandes de NVRS-NX · 26/12/2026

Para un agente que llega de cero. Port de nv-rs (Fallout: New Vegas en Rust) a una **Switch Lite** con deko3d. **Meta: 30 FPS estables con los
relojes de fábrica y calidad de PC** (perfil `medium.ini`). No se ganan cuadros bajando gráficos. Reglas y mapa del proyecto: [README.md](README.md).

**Builds:** la **b256** está terminada. La **b257** (memoria contigua, `NV_PAR_RENDER`, lectura adelantada) es la más rápida medida y no tuvo cierres; le falta una sesión larga.
La **b258** se jugó 22 minutos sin cierres, pero no está aprobada (ZR y sonido). La **b259** está medida (última sección) y jugada con el rastro de ZR; falta que el usuario la apruebe. La **b260** compiló y se instaló el 26/12; falta probarla. La b254 y la b255 no se usan (error del compilador, ya resuelto).
Todos los ms son por cuadro y los porcentajes salen de perfiles, con el perfilador puesto. Los renglones inclusivos se solapan: no se suman.

## Dónde estamos

| Escena | b253 | b256 | Qué manda |
|---|---:|---:|---|
| Celdas, norte / oeste | 25,5 / 22,7 | 28,5 / 23,5 | Hilo principal |
| Interior de prueba | 38,5 | 38,7 | — |
| Pelea chica, disparando | 8,0 | 9,6 | Mezcla |
| Hormigas, disparando | 7,7 | 10,2 | Mezcla |
| Pelea grande (16 enemigos), disparando / girando | 4,4 / 4,8 | 5,3 / 6,8 | Física |

FPS a relojes de fábrica, 2 pasadas con la b253 y 3 con la b256 (celdas: una con la b253). Sin repetir desde antes: casino 20 cruzando y 23,9 quieto (b241);
interiores pesados 18, ahí manda la GPU (b251). La b257 está en la tabla de abajo. **Las peleas no salen iguales:** la misma configuración dio 144 y 189 ms en dos pasadas del grupo grande.

**Qué parte de la b257 ayuda** (25/12, FPS promedio disparando, girando y después; ruta de combate, ABCCBA, 2 pasadas de cada una):

| Pelea | b256 | b257, sólo memoria contigua | b257 completa |
|---|---:|---:|---:|
| Chica | 13,0 | 17,3 | 16,6 |
| Hormigas (sin el «después») | 10,6 | 11,9 | 11,5 |
| Grande | 7,4 | 11,9 | 10,9 |

«Sólo memoria» es la b257 con `NV_PAR_RENDER=0` y `NVSW_ADELANTO=0`. La mejora viene de la memoria contigua; los otros dos no suman nada visible. No comparar esta tabla con la de arriba: junta otros tramos.

## 1. Peleas: 5 a 14 FPS (el más grande)

**El camino crítico de la pelea grande** (perfil de la b253, % del cuadro):

| Tramo | % | Qué corre |
|---|---:|---|
| Antes de largar las tareas de IA | ~14 | Jugador 5,0; fin de cargas 5,7 |
| Hilo 32 | 64,6 | **Paso de Havok 55,5**; movimiento 3,8; detección 2,2 |
| Después | ~21 | Scripts 3,7; `main_update_non_render_safe_ai_tasks` 17 (huesos 7,3; proyectiles 3,5) |

Mientras el 32 trabaja, el principal dibuja, actualiza el sonido y **espera el 38 %**. Ahorrar dibujo o sonido no acorta ese cuadro. En peleas chicas sí ayuda.

- La espera la agrega un arreglo de nv-rs (`NV_SCRIPTS_AFTER_AI_TASKS`, `crates/host/src/fixes.rs`). **No quitarlo:** sin él, los scripts y la física escriben a la vez los mismos datos.
- Havok: choques 33 (23 son cuerpos contra terreno y edificios: buscar los triángulos 9, probarlos 13), articulaciones e integración 20. Son muchas funciones chicas; ninguna sobresale.
- Por debajo de 20 FPS el juego da siempre 3 pasos de física por cuadro y va en cámara lenta.

**Escrito para la b258** (la física en dos hilos se midió en la b259, más abajo; el resto, sin medir por separado):

| Cambio | Interruptor | Qué se espera |
|---|---|---|
| Física en dos hilos | `NVSW_FISICA_HILOS=1` (apagado) | La palanca más grande. En la b254 y la b256 se cerraba al cargar; causa muy probable: una espera que se rendía en milésimas |
| Guardar la búsqueda de triángulos entre pasos | `NVSW_CAJA_TERRENO=1` (apagado) | Tope: 9 puntos. Mirar que nada atraviese el piso |
| Árbol MOPP: sin limpiar 640 bytes por recursión ni pedir el gestor de memoria en cada hoja | — | El recorrido entero pesa 3,2 |
| Fichas de triángulo y transformaciones copiadas de a 16 bytes | — | Chico |
| Contador de islas, cuerpos despiertos y pares que no mueven nada | `NVSW_FISICA_CUENTA=1` (apagado) | Sólo mide |

**Medido en la b259 (25/12), `NVSW_FISICA_HILOS=1`, pelea sin / con / con / sin:** ya no se cierra al cargar; tres pasadas con la opción completas (una de carga, dos de pelea)
y una cortada porque la PC perdió la conexión con la consola, sin cierre registrado y sin causa conocida. Pelea grande: tiroteo 8,9 → 9,2 FPS (ruido), giro 13,7 → 16,0,
granadas 2 y 3 8,9 → 11,1 y 9,8 → 11,5. Giro chico 17,2 → 19,0. Granada 1 10,8 → 9,8, hormigas giro 12,9 → 12,1, quieto igual. La pelea no se repite igual, así que casi todo
puede ser ruido: mejora chica como mucho en el tiroteo. Sigue apagada.

**Medido en la b259, `NV_SAVE_PICTURE_LATER=1`, sin / con / con / sin:** guardar traba ~395 → ~278 ms (el primero, 1023 y 1050 → 919 y 986). Las dos partidas pasan la revisión
del archivo y la foto es casi igual. La orden de cargarla en la misma sesión corrió y el juego siguió normal. Falta cargarla después de cerrar y abrir el juego.

`NVSW_FISICA_PASOS=2` (b252): giro en la pelea grande 5,1 → 7,1 FPS, granadas 4,3–4,8 → 5,6–6,9, tiroteo 4,3 → 4,7. **Costo:** por debajo de 30 FPS cuerpos y objetos avanzan hasta
un tercio menos por cuadro. Apagado; lo decide el usuario.

**Preguntas abiertas:**
1. **¿Cuántos pares de choque no pueden mover a nadie?** Los huesos de los personajes vivos chocan con el suelo en la tabla del juego aunque ninguno de los dos pueda ser empujado. No se
   pueden saltar del todo: `FOCollisionListener` (`00623cb0`) usa esos contactos para sonidos y daño a objetos destruibles. Falta el conteo.
2. **Con todos muertos la pelea sigue costando** 62 a 172 ms, sin relación con los dibujos. Hipótesis: cadáveres que no se duermen.
3. Prueba por triángulo (`00da4aa0`): qué se recalcula igual para todos los triángulos del mismo cuerpo.
4. **¿Se pueden guardar las escrituras a la física y aplicarlas después?** Fallout 4 lo hace (`hknpBSWorld::DeferPhysicsCommands`) y por eso cada personaje es un trabajo que toma cualquier hilo. Es la pieza que
   falta para repartir personajes sin que se pisen con los guiones y Havok. Cambio grande: primero, la lista de quién escribe en Havok fuera de su paso.
5. Contactos (`solver::iterations` 6,3; armado de filas 2,8): recargas y guardados de más, sin cambiar el orden de redondeo x87.

La revisión de phase-1ne (25/12) señaló el árbol MOPP, los triángulos y los contactos. Calcula 5 a 15 % menos de física sumando todo lo seguro, sin medir en la Switch.

## 2. Fuera de las peleas: frenan el hilo principal y la GPU

Quieto al aire libre (perfil de la b253, 56 ms por cuadro) espera cerca del 2 %. **Ahí cada ahorro llega a los FPS**, pero está muy repartido: la mayor función propia pesa 2 %.

| Parte | % del principal | Nota |
|---|---:|---|
| Dibujo del mundo (`world_frame`) | 39,5 | Casi todo por plantillas |
| Escena (`update_downward`) | 26,2 | Esqueletos 12,3; cola de nodos con partículas 5,8 |
| Scripts | 12 | Referencias de las celdas 7,2 |
| Sonido | 4,6 | |

- **Escrito para la b258:** el mapa de modelos por cargar ya no se revisa casilla por casilla estando vacío (`NVSW_MAPA_VACIO=0` lo apaga; pesaba 3,0), la ficha de xNVSE se busca dos
  veces por línea de script en vez de cinco (1,55 en total) y las muestras de cada disparo se copian sin llenar antes el bloque de ceros (1,56 en pelea).
- **También para la b258:** la inversa de la raíz del esqueleto se guarda entre las mallas de un personaje (`NVSW_INVERSA=0` lo apaga) y cada llamada envuelta de los guiones se anota en una lista corta
  (tope de ganancia: 0,66 % quieto y 0,31 en pelea).
- **Candidatos:** la cola de partículas recorre todas las mallas del nodo (`005526f0`); `skin_bound` (3,4) de a cuatro números.
- **El overclock casi no ayudó** (b253: 65 % más de CPU, cerca de 13 % menos de cuadro; no es un ABBA). Candidatos: esperas entre hilos y fallos de caché.
- `NV_PAR_RENDER=1` bajaba a 2–3 FPS por avisos escritos a la SD en cada reparto. Arreglado y encendido en la b257: ni suma ni resta de forma visible.
- **En la b257 los accesos a memoria ya son una sola instrucción** (comprobado en el desensamblado de una decena de funciones calientes). `Engine::vcall` tampoco tiene un recorte grande: pesa ~0,5 % propio en pelea (perfil de la b253).
- **Sin intentar:** preparar un cuadro mientras se dibuja el anterior. Es lo que más podría dar y lo más riesgoso.
- El cuarto núcleo necesita un NPDM propio: consultar antes. PGO queda para cuando una build pase todas las pruebas, con permiso del usuario.

### La GPU también frena (b259, 25/12)

- En las rutas largas de la b259, cerca de la mitad de los tramos de `perf.txt` pasan más del 30 % del cuadro en `swap`, con cuadros de 47 a 60 ms de media. `NVSW_RITMO_GPU=1` hace que
  `swap` espere a que la GPU termine el cuadro anterior: ahí el límite es, muy probablemente, la GPU. En la pelea más pesada (111–118 ms) `swap` da ~1 ms: manda el principal.
- Encaja con lo medido en la b207 a 720p y 460,8 MHz: 48,6 ms en la escena de siempre, 41,8 en el salón y ~38 en Goodsprings, contra los 33,3 que hacen falta. El principal bajó desde entonces y la GPU quedó a la vista.
- **Falta confirmarlo** con `NV_B_GPU_TIEMPOS=1` en la b259 (tiempo por pasada). Después: `NVSW_PREVIA_Z=2` (−3,6 ms en el salón, faltan fotos) y comprimir la profundidad (falta descomprimirla antes de leerla).
- Para 30 FPS hacen falta las dos cosas: el principal y la GPU por debajo de 33,3 ms.

### Trabajo de más en cada píxel (26/12, contado en la PC; nada cambiado ni medido en la consola)

- **Corrección de formato por textura.** `sm/wgsl.rs::sample` envuelve cada lectura en `fixup(…, fix[n])`: un `switch` de 7 casos que se decide en cada píxel. Las texturas comunes (DXT1/3/5) caen en el
  caso «nada», el último. En 15 sombreadores `SLS2xxx` de `shaderpackage019`, traducidos con naga y compilados con el uam de la PC, sacarlo quita el 37 % de las instrucciones escritas (~55 por textura).
  Ejecutadas, estimado con 20 a 28 por textura: 22 a 28 % menos en el sombreador mediano, de 6 a 50 % según cuál. No es el ahorro en ms: la GPU también gasta en texturas y mezcla.
- **Arreglo propuesto:** los 7 casos son un cambio de canales que la GPU hace sola en la vista de la textura (`DkImageView.swizzle`; hoy `objetos.rs` pone siempre R, G, B, A). Sin pipelines nuevas.
  Cuidados: sólo en la vista que se lee, nunca en la de destino; revisar profundidad (`INTZ`), A8, L8, X8R8G8B8. Obliga a recompilar los sombreadores una vez.
- **Escrito (26/12), sin compilar para la consola ni medir:** `NVSW_CANALES_VISTA=1` (apagado) pone el orden de canales en la vista y saca `fixup` del sombreador. Apagado, el texto de los sombreadores no cambia.
- **Prueba de alfa:** cada sombreador lleva la comparación y un `discard`, aun con la prueba apagada (~58 instrucciones escritas; otro 11 %). `NVSW_OPACOS=1` lo sacaba con 200 pipelines más (−1,3 ms). deko3d
  tiene la prueba por hardware (`alphaCompareOp`, `dkCmdBufSetAlphaRef`), sin variantes. Cuidado: los bordes de `alpha_bounds` (pasos de 1/4096) y las salidas en flotante.
- **Escrito (26/12), sin compilar entero para la consola ni medir:** `NVSW_ALFA_GPU=1` (apagado). La GPU hace la prueba y el sombreador va sin comparación ni `discard`. Función y referencia son parte del pipeline:
  una pipeline más por referencia distinta, con el mismo sombreador. Siguen en el sombreador: alfa a cobertura, igual y distinto, y las variantes de sol. La referencia va entre dos valores de 8 bits; una prueba de
  PC la compara con `alpha_bounds` en todas las funciones y referencias. Los opacos entran a `NVSW_PREVIA_Z=2`; los recortes no (la previa dibuja sin fragmento). **A mirar al medirlo:** rejas, pelo y plantas iguales;
  tirones y objetos que tardan en aparecer la primera vez (hay que rehacer los sombreadores, y las pipelines con recorte no se guardan en la lista de arranque); destinos en flotante.
- **`NVSW_PREVIA_Z=2` sola no hace nada:** sólo adelanta sombreadores sin `discard`, y desde la b228 `NVSW_OPACOS` está apagada. Por eso dio 0 dibujos en la b229. Los −3,6 ms de la b222 eran con las dos: probar
  `NVSW_OPACOS=1` y `NVSW_PREVIA_Z=2` juntas.
- Para repetir la cuenta: `~/fnv/herramientas/costo-sombreadores` (`var.py`, `tam.txt`) y `sdp-convert`.

### Revisión del port de Skate 3 en Rust (26/12; sólo lectura)
[JohnUzoka/skate-3-rust-engine-nx](https://github.com/JohnUzoka/skate-3-rust-engine-nx), rama `horizon-port`: Bevy + NVK en Switch. **GPL-3.0: sólo ideas, no copiar código.** Los números son de ellos, en su juego.

- **Pasada previa de profundidad:** la mayor ganancia que documentan, ~24 ms por cuadro y la mitad de los píxeles del mundo. Incluye los dibujos con recorte de alfa: el recorte se hace en la previa y la principal
  dibuja con profundidad igual. La nuestra (`NVSW_PREVIA_Z=2`) sólo toma sombreadores sin `discard`. Con la prueba de alfa por hardware, los opacos quedarían sin `discard` y sin las 200 pipelines de
  `NVSW_OPACOS`. Medir primero `NVSW_OPACOS=1` + `NVSW_PREVIA_Z=2`; sirve donde manda la GPU, no en la pelea grande.
- **Física, `4c8ac8b`:** leen las filas de contactos una vez por resolución y no en cada vuelta; 0,043 → 0,037 ms en PC, mismo resultado. Nuestro `solver.rs` relee y guarda en cada fila de cada vuelta. Las funciones de
  `solver::` suman ~5,7 de los 61 puntos de trabajo del hilo (b253). Si el ahorro fuera parecido (~14 %), menos de 1 punto: poca ganancia. Cuidado con el orden de redondeo x87.
- **Objetos tapados:** pirámide de profundidad en la GPU, con dos pasadas. Es la misma meta que la de NoXblivion, sin que las cosas aparezcan de golpe, pero supone dibujo dirigido por la GPU: cambio grande. Antes, contar cuántos hay.
- No sirve acá: escala de imagen y FSR (baja la calidad), un solo hilo para la lógica, menús y vértices de Bevy.

### Pruebas anotadas para más adelante (pedido del usuario, 25/12)

1. Cerrar y abrir el juego y cargar una partida guardada con `NV_SAVE_PICTURE_LATER=1`. Riesgo bajo.
2. `NVSW_FISICA_CUENTA=1` en la pelea grande: sólo cuenta. Riesgo bajo.
3. `NVSW_CAJA_TERRENO=1` en la pelea grande: mirar que nadie atraviese el piso. Riesgo medio.
4. `NV_B_GPU_TIEMPOS=1` en la ruta de zonas: sólo mide. Riesgo bajo.

## 3. Tirones

| Tirón | Qué se sabe | Estado |
|---|---|---|
| 2,0 s, una vez | Casi ningún hilo trabajó en ese cuadro | **Sin causa conocida** |
| 1,0 y 2,0 s con el hilo de dibujo ocupado | En uno, un comando `Packets` de 1,56 s; en otro, 0,79 s creando pipelines | Abierto |
| 0,5 a 3,6 s al guardar | Dos partes. **Una espera:** `00850ba0` (`StartSaveGame`) gira hasta que terminan las búsquedas de camino (encaja con el caso de 2,0 s). **El guardado en sí:** ~415 ms de más, medido en la b256: 55 % recorrer los objetos, 29 % esperar la foto de la partida, 7 % las rutas | La espera y la foto, atacadas en la b258. La foto al final (`NV_SAVE_PICTURE_LATER=1`, apagada) baja la trabada de ~395 a ~278 ms, medido en la b259. Falta abaratar el recorrido (`save_game` de los personajes, `write_at`) |
| 0,2 a 2,2 s al compilar un sombreador | Casi todo el tiempo es `uam`. Una vez cada uno: después queda en la SD. Le pasa mucho más a quien empieza con la SD limpia | Abierto |
| Dos cuadros de ~117 ms al guardar o sacar el arma | `reload_targets` reapunta todas las animaciones del jugador | La b256 bajó poco (eran ~135). Otro recorte en la b258, sin medir (mejor caso calculado: ~80) |
| ~100 ms por aviso propio | `eprintln!` a la SD desde el principal | Arreglado para la b258 |
| 50 a 60 ms cada 600 cuadros | Dos tareas nuestras de registro | Arreglado para la b258 |
| 100 a 300 ms al cruzar celdas | La puesta de la rejilla llega a 296; quedan unos 55 de mediana sin nombre | Abierto; la b258 perfila aparte los cuadros largos |
| ~250 ms cuando aparece un personaje | Su camino se calcula en el momento | Abierto |

## 4. Cosas que aparecen de golpe (pop-in)

- En una partida real las cargas se amontonaron 58 veces: hasta 450 por terminar y 35 s en vaciarse. La ruta de prueba no lo reproduce: **no sirve para medirlo**.
- `NVSW_CARGA_RITMO` reparte según lo que dura el cuadro. Encendido desde la b253.
- El fundido del juego funciona igual que el traducido: el problema no sale de ahí.

## 5. Mando: unos 200 ms de retraso en el salón

- Son 2,2 a 2,7 cuadros a cualquier velocidad: **si suben los FPS, baja solo**. En el salón manda la cola de la GPU, no la lectura del mando.
- Encendidos: `NVSW_STICK_FRESCO` (−20 a −30 ms) y `NVSW_RITMO_GPU=1` (cuadros parejos, pero suma unos 20 ms).
- Dos imágenes en vez de tres: descartado, pierde 12 a 17 % de FPS.

## 6. Memoria

- Mínimo libre en la ruta de pelea: 812 MiB (b253) → 864 (b256).
- Una partida de 24 minutos se cerró sin memoria (b241). **Lo probable, sin comprobar, es fragmentación:** había 568 MiB libres y falló un pedido de 9,5 MB.
- Achicar la ventana del exe (1056 MiB) a 768 terminó en un cierre (b143).
- **Falta:** una sesión de una hora cambiando de zona, y anotar el pedazo libre más grande.

## 7. Defectos a la vista

- Un cierre en pelea larga con la b253 (`00000103 in 0086e650 < 0086a850`), una sola vez. Causa desconocida.
- Paredes de roca estiradas en la presa: el usuario no las volvió a ver en su última prueba (25/12); sin causa hallada, seguir mirando. `NVSW_REPETICION` no era la causa.
- Una roca junto a un auto, de noche cerca de la correccional, con la textura borrosa y estirada (clip del 25/12, 15:50, b258). El usuario dice que no es el mismo error que el de la presa. Sin comparar con PC.
- Cielo demasiado brillante: no pasa con el HDR encendido (usuario, 25/12). Con el HDR apagado, sin arreglar.
- Mancha gris en el terreno: sin cerrar. Vista en la b261 (clips del 26/12, 06:41, llegando al Puesto del Mojave, de noche). El suelo cercano se ve gris y borroso, con borde recto, y con pastos y autos ya puestos encima; dura unos 13 s y el suelo detallado vuelve de un cuadro al otro. Parece el terreno lejano sin ocultar sobre una celda ya cargada.
  - Sospecha, sin comprobar: `update_segments` (`engine-typed/src/distant_terrain/terrain_node.rs`) oculta cada trozo sólo si la celda está cargada **y** pasa `CELL_ALL_3D_FADING_IN`. Si un objeto tarda, o si nadie vuelve a llamar a `update_block_visibility`, el trozo lejano queda dibujado. No se sabe si el mod que agrega personajes lo alarga (el defecto es anterior al mod).
  - Falta: anotar por celda cuándo está cargada, cuándo pasa esa condición y cuándo se oculta el trozo; comparar con PC en el mismo lugar.

### Física: en qué se va el tiempo (26/12, revisión en la PC, sin medir nada nuevo)
Perfil de la b253 en la pelea grande, hilo de física. Es **anterior** a los arreglos de la b258. Puntos del hilo; 39 son esperas y 61, trabajo:

| Etapa | Puntos |
|---|---|
| Probar triángulos y cápsulas | 14,0 |
| Resolver contactos | 7,7 |
| Armar las filas de los contactos y articulaciones | 7,7 |
| Buscar triángulos | 6,5 |
| Llamadas y pila de nuestra parte | 3,7 |
| Mover los cuerpos | 3,6 |
| Pares cercanos (3 ejes) | 2,7 |
| Limpiar memoria | 1,5 |
| Sin clasificar | 12,4 |

La división sale del nombre de cada función: es aproximada.

- **`Engine::with_stack` figura con 9,4 puntos, pero no es limpieza:** el compilador mete adentro el cálculo de cada rutina. La limpieza que se ve aparte (`memset`, `Mem::zero`) es
  ~1,5. De los 9,4, unos 4,3 son de siete rutinas cuyo marco la b258 ya dejó de limpiar.
- Marcos frecuentes que se siguen limpiando: `hk_solver_build_jacobian_from_atoms_not_contact` (0x880), `gsk::closest_point` (0x400), `capsule_capsule_agent` (0xa0).
  Tope de todo lo que queda: ~1,5 puntos. Poca ganancia y riesgo de leer basura: no es prioridad.
- **Conclusión:** no hay una función cara para arreglar; el costo es la cantidad de choques. Orden: `NVSW_FISICA_CUENTA=1` (pares que no mueven nada, cadáveres despiertos),
  después `NVSW_CAJA_TERRENO=1`. Según la cuenta, saltar los pares inertes, viendo antes quién escucha esos contactos.

## Descartado con medidas: no repetir

- **PGO (b257, 25/12):** misma versión con y sin perfil, ABBA, dos pasadas: celdas −0,1 % y +0,7 % a favor de la normal; casa, salón y Wrangler entre −1,2 % y +2,5 % para PGO, todo dentro del ruido. La ruta de peleas se
  canceló por pedido del usuario: ahí no hay dato. Rama `local/switch-b257-pgo`.

`HAVOK:fMaxTime=0.0333` (−11 a −23 %) · `bTaskletActorSceneGraphUpdates` y `NV_PAR_BONES` (sin ganancia clara) · `NVSW_SHADERS_JUNTOS=0` (igual) · `NVSW_PRIORIDADES` para el hilo de dibujo (pelea y celdas, igual) · partículas en otro hilo (`bUseThreadedParticleSystem`, 22,40 contra 22,40 FPS) · `NVSW_BARRERA_LIGERA=1` (celdas, +0,3 %, ruido) · mover trabajo del hilo 32 al 31
antes del paso (ya está repartido) · bajar gráficos o animar menos seguido a los personajes lejanos (decisión del usuario).

## Por dónde empezar sin consola

1. La prueba por triángulo y los contactos (punto 1, preguntas 3 y 5), con una comparación contra la traducción original.
2. Contar en una PC los pares que no mueven nada y los cadáveres despiertos: el código del juego es el mismo. Sirven las cantidades, no los tiempos.
3. Diseñar, sin escribir código todavía, un cuadro solapado: qué datos comparten el principal y el dibujo (punto 2).
4. La lista de quién escribe en Havok fuera del paso de física (punto 1, pregunta 4).
5. Repasar el arreglo de ZR para la b260: `engine-typed` no se compila en la PC.

**Antes de proponer algo:** buscarlo en `../PLAN-HILO-PRINCIPAL.md`, donde está lo descartado y por qué. **Al entregar:** separar lo medido de lo supuesto, trabajar en
una rama propia, y no compilar otra build mientras la anterior no esté probada entera. La consola la presta el usuario: pedirla siempre.

## Partida del usuario con la b257 (25/12): gatillo y sonido

**Con la b258 (22 minutos, sin cierres) siguen los dos.** ZR: apuntando anda bien, desde la cadera a veces no dispara; `peek_state` no alcanzó. Los disparos todavía suenan tarde o faltan a veces, aunque el del rifle
ya casi no se lee de la SD (3 lecturas contra 32). 

**Causas revisadas en el código (25/12; una revisión externa hecha con Amp llegó también a la primera):**
1. *La cola del próximo tiro* (`queue_next_attack`, `player_character.rs`). La condición coincide con la del exe (`00948e74`–`00948e94`, límite 0,5 s). Pero el Service Rifle usa Attack3 (`2haattack3.kf`: 0,567 s, marca `a:` en 0,167 s),
   igual desde la cadera que apuntando: sólo descarta toques en los primeros ~67 ms después del tiro. No explica la diferencia entre posturas.
2. *Posible, sin probar (no explica por sí sola que apretar más ayude):* `actor_start_attack` (`00893a40`, `actor_p3.rs`) devuelve falso si la animación de apuntar (grupo 4) o las de arriba y abajo (5 y 6) están en transición (estado distinto de 1). El que llama borra igual
   `ATTACK_QUEUED`, así que el toque se pierde; en un arma semiautomática, mantener apretado no reintenta. Es lógica del juego original.
3. *El mando:* `mando_actual` guarda si hubo toque, no cuántos. No explica la diferencia entre posturas.

**Medido en la consola (25/12), contando balas en pantalla con toques del mando virtual. ESTA TABLA NO VALE: la Wi-Fi perdía los toques antes del juego (ver «Medido en la b259»):**

| Prueba (Service Rifle, quieto, sin pelea) | Balas / toques |
|---|---:|
| Cadera, 60 ms, pausa 0,3 s (b258 / b257) | 10/10 · 8/10 |
| Cadera, 60 ms, pausa 0,6 s (b258 / b257) | 10/10 · 10/10 |
| Cadera, 60 ms, pausa 1,5 s (b258 / b257) | 4/10 · 1/10 |
| Cadera, 200 ms, pausa 0,6 s (b258 / b257) | 8/10 · 5/10 |
| b258, cadera, 60 ms, uno cada 1,5 s | 3/20 |
| b258, apuntando, 60 ms, uno cada 1,5 s | 4/20 |
| b258, cadera, 200 ms, uno cada 1,5 s | 11/20 |
| b258, cadera, 500 ms, uno cada 1,5 s | 20/20 |
| b258, apuntando, 500 ms, uno cada 1,5 s | 20/20 |

Las cuatro primeras filas grababan el sonido y corrían más lentas (unos 10 a 30 FPS); las cinco últimas, a unos 47 FPS.

En esta prueba manda cuánto se aprieta y cuánto pasó desde el tiro anterior, no la postura. Con toques seguidos salen los 10: el botón llega al juego. Con el arma en reposo, un toque corto casi nunca dispara y uno de
medio segundo siempre. **Pista:** `held_attack` compara el tiempo apretado con `fPowerAttackDelay` (`011cdda8`), que en el exe vale 0,3 s. Al pasarlo pide el grupo 0x5C (ataque fuerte). Puede que los tiros de 500 ms salgan por ahí y que la pulsación inicial se haya perdido; no explica los 11 de 20 con 200 ms.
**Corrección (revisión de Amp, 25/12):** con un arma cargada `held_weapon_fires_on` da verdadero y en esa rama el contador no avanza: el camino de los 0,3 s no explica los tiros de 500 ms. Los conteos no alcanzan para saber dónde se pierde
el toque: hace falta un registro en memoria por toque (llegó el flanco, grupo elegido, `started` y motivo, etapa de la animación, bala) en la próxima build.
Falta saber si `fn_00948310` rechaza la pulsación y dispara después por el botón mantenido, o si empieza el tiro y soltar lo cancela.

- **Un toque corto de ZR a veces no dispara.** El juego lee el mando 3 veces por cuadro: `Controls::Poll` (la que manda), la interfaz (¿hay mando?) y la vibración. Las tres gastaban `PULSADOS`/`SOLTADOS`
  (`horizon_window.rs`), así que un toque que cayera antes de una de las otras dos se perdía. Arreglado para la b258: sólo la lectura a `GAME_PAD_STATE` los gasta; las demás usan `PadSource::peek_state`. Falta probarlo en la consola.
- **Disparos sin sonido: suenan tarde. Causa hallada.** Buscando la onda exacta del rifle en el audio de los clips: un tiro a 8,6 s suena a 9,4 s; dos, a 22,7 y 22,9 s, suenan juntos a 23,5 s.
  `fn_00adcd80` no guarda en la caché sonidos de más de `Audio:iMaxSizeForCachedSound` (256 KB), y `open_wave` le suma 0,25 s de silencio (48.000 bytes) a cada disparo: el del rifle pasa de 211 a 258 KB y
  se lee de la SD en cada tiro. De los 132 archivos de disparo 2D, 115 quedan afuera; con 2048 KB entran todos los de armas. Medido con la b257 (`serie-sonido.sh`, una pasada de cada una, con pelea alrededor):

  | Caché total / tope por sonido | Lecturas del disparo 2D en la SD | Veces que sonó | Lecturas de sonidos en total |
  |---|---:|---:|---:|
  | 2048 / 256 (como viene) | 32 | 26 | 828 |
  | 16384 / 256 | 28 | 24 | 600 |
  | **16384 / 2048** | **2** (una por archivo) | 22 | 548 |

  Desde que se abre el archivo hasta que suena pasan casi siempre entre 0,1 y 1,1 s en esa pelea. Los sonidos ocupan unos 31 MiB contra 13; memoria libre igual (903 y 907 MiB). **No medido:** la demora desde el toque de ZR,
  ni si cambia los FPS (con `NV_SOUND_RECORD` el juego arranca en modo de prueba). Propuesto para la b258, en la copia del INI que lee el juego; hoy se puede usar con `NVSW_INI`.
- **Trabas de 250 ms o más en esa partida** (`tirones.txt`, sin contar las demás del menú y las cargas de archivos):

  | Causa | Cuántas | Duración |
  |---|---:|---|
  | Sombreador compilado en el hilo de dibujo | 5 (dos, en un menú) | 0,3 a 2,2 s |
  | Cuadro con guardado (dos son también el primero tras una carga; uno, en un menú) | 8 | 0,4 a 1,3 s |
  | **El hilo de dibujo detenido en un comando `Scene`, sin explicar** | 3 (a los 266, 708 y 1256 s) | 0,9, 1,8 y 2,2 s |

  En las tres últimas no hay lecturas de SD, sombreadores ni llamadas lentas a deko3d que las expliquen. `Scene` son los dibujos por plantilla. No se sabe si el hilo trabaja o espera: lo dirá el medidor `[traba258]` de la b258.
  `NVSW_PIPELINE_FONDO=1` prepara los sombreadores en otro hilo, pero lo que los usa puede no dibujarse mientras tanto; medido una vez (b229), sin ganancia. Volver a probarlo con la SD sin esos sombreadores y mirando la imagen.

## ZR que no dispara: causa encontrada en la partida real con la b259 (25/12)

- **Partida del usuario, 144 toques.** Siete se perdieron así: el arma ya volvió a reposo, pero la animación todavía se está mezclando (capas 4, 5 y 6 en estado 2). `actor_start_attack` (`00893a40`) rechaza el tiro y el juego
  olvida el toque. En un clip de 30 toques pasó 3 veces, a 0,9-1 s del tiro anterior (Service Rifle). Los demás sin bala: 36 durante la animación del tiro anterior (el juego sólo encola cerca del final), 11 con el control sin correr,
  5 con el arma guardada y 7 sin explicar (nunca llegaron como toque nuevo).
- **Reproducido en la consola con la b259**, pares de toques de 200 ms, cinco por pausa. Segundos toques perdidos según el tiempo entre los dos: 700 ms, 0 de 5; 800, 5 de 5; 900, 5 de 5; 1000, 4 de 5; 1100, 0 de 5; 1200, 0 de 5.
  Los 14 tienen `capas [2, 2, 2] empezo 0`. Los 30 primeros toques dispararon. La b260 tiene que dar 0 perdidos en la misma prueba.
- **El juego de PC hace lo mismo.** En su ejecutable (1.4.0.525), `0089438d`, `008943b8` y `008943e3` comparan el estado de esas capas con 1 y devuelven falso. La mezcla se mide en segundos (`00a34ba0`), no en cuadros: la ventana dura
  casi igual a 60 que a 22 FPS, más hasta un cuadro. No es un error de la traducción. Leído en el código; no se midió jugando en PC.
- **Arreglo para la b260:** `toque_guardado` (engine-core) guarda ese toque y `fn_00948310` lo vuelve a pasar por las mismas comprobaciones cuando las capas quedan en 1. La regla del juego no se toca. Es una mejora sobre el original,
  no una corrección del port. Riesgo: un tiro hasta 0,4 s después del toque. Las automáticas quedan afuera: con el botón ya suelto, nada las pararía.

## Revisiones externas de la b258 (Amp, 25/12), comprobadas contra el código

- **Sonido, confirmado en el código:** `sound_out.rs` da 8 búferes de 21,3 ms al dispositivo (hasta 170,7 ms por delante) y el gestor de audio vacía una lista por cuadro mientras los pedidos nuevos entran en la otra (de uno a dos cuadros
  más). A 15 FPS son cerca de 0,25–0,3 s aunque el disparo esté en la caché. No alcanza para los 0,8 s de un clip ni explica un tiro que falta. Prueba: 8, 6 y 4 búferes, mirando cortes.
- **Ojo con `NV_SOUND_RECORD`:** con grabación, `Stream::loose` devuelve `false` y la mezcla va por el camino viejo; además graba antes de la cola del dispositivo. No sirve para medir el retraso que oye el jugador.
- **Física en dos hilos, confirmado:** pasados 200 ms sin turno, `with_listeners` sigue sin candado (es a propósito, para no colgarse; deja el aviso `[fisica253]`); `give_working_memory` no mira si la reserva de 384 KB dio 0; la señal
  `+0x20` es un byte común con barreras. Corregir la reserva y pasar la señal a atómica es barato. Los demás riesgos (cambio de dueño, avisos de islas) son condicionales: nadie mostró que ocurran. Sigue apagada.
- **Guardar, confirmado:** `NV_SAVE_PICTURE_LATER=1` está conectada y sin probar en consola (tope ~100 ms de ~390); la pausa anticipada de rutas sólo actúa en guardados en cola. `write_at` mira el modo dos veces por escritura: hay que
  medir cuántas son antes de tocarla. No repartir el recorrido de objetos entre cuadros: puede mezclar estados de distintos momentos.

### Segunda revisión (los cuatro arreglos previstos para la próxima build), comprobada

- **Posible pérdida de una partida al sobrescribirla. Prioridad para la próxima build.** En Horizon, `crates/host/src/save_out.rs` (`run_checked`) termina `.part`, borra el destino y renombra. Si el juego muere entre esos dos pasos la ranura
  queda sin archivo, y al arrancar `clean_parts` borra el `.part`, que era la copia completa. Nunca se vio que pasara. Arreglo: renombrar el destino a `.old`, poner el nuevo, borrar `.old`; al arrancar, si falta el destino y hay `.old`,
  reponerlo. Lo mismo para `.nvse`.
- **Un tiro puede cortar el sonido del anterior:** `choose_record` (`impactmixer.rs`) reutiliza el registro del propio personaje si el más viejo de los 20 sigue en uso, y el que llama le baja el volumen y lo para. Es del juego original; con el
  retraso del port el sonido cortado podría no haber llegado a oírse. Sin medir.
- **Física en dos hilos:** además de la reserva, el grupo cuenta los hilos pedidos e ignora si `create_thread` falló; un trabajo lee la señal directo, fuera de `wait_for_flag`; el router pide 0x20 bytes y usa 0x24 (lo cubre
  `FRAME_GAP`). La revisión siguió las llamadas y no encontró pasos ni avisos de islas simultáneos en las rutas normales.
- **Sonido con 4 búferes:** el margen real tras devolver uno es de 64 ms, no 85. Probar 6 y 4 por separado. No vaciar las dos listas de mensajes en el mismo cuadro: cambia el orden.
- **Foto al final:** si el dibujo no responde, la espera no tiene plazo. Probar sólo en ranuras descartables.

## Imagen rota en el refugio con la b259 (25/12): sin causa confirmada

- **Qué se vio:** en `coc Vault3b`, tercera pasada de una serie de medición, la escena salió tapada por bloques blancos y de colores; el HUD se veía bien. En la captura siguiente, 13 s después, la imagen era normal. El usuario cerró el juego a mano. El juego seguía a 22 y 15 FPS, y en `log.txt` no hay error ni aviso de cuadros detenidos.
- **Con qué:** HDR, profundidad de campo, desenfoque radial y agua completos (puestos con `NVSW_INI`), compresión del color encendida. La pasada 2, con lo mismo, terminó la ruta; no hay fotos de esa pasada, así que no se sabe si se vio bien.
- **Primera sospechosa, sin probar:** la compresión del color (`NVSW_COMPRESION`), encendida por defecto desde la b258: el daño son bloques y sólo en la escena. La b257 no la trae encendida.
- **Cómo comprobarlo sin build nueva:** `ruta-interiores.txt` (o sólo `Vault3b`) con fotos, varias veces con `NVSW_COMPRESION=0` y sin ella. Es intermitente: una pasada limpia no prueba nada. Frena la aprobación de la b259.
- **Pausado por el usuario (25/12):** la prueba se canceló antes de la primera foto. Informe: `INFORME-B259-IMAGEN-ROTA.md`.

## Ajustes del usuario contra los anteriores (b259, 25/12)

HDR, profundidad de campo, desenfoque radial, refracciones y desplazamiento del agua apagados (elección del usuario), contra los cinco encendidos. Interiores, **una pasada de cada una** (la serie se cortó por lo de arriba), CPU 1020 y GPU 460,8 MHz: más FPS en los 18 tramos, de +4 a +37 %. Ejemplos: Gomorra quieto 24,8→28,3; Lucky 38 quieto 22,7→25,8; refugio quieto 15,8→21,7; Wrangler quieto 16,6→18,1. No se sabe cuánto aporta cada ajuste. Falta el aire libre. Sin HDR sigue el defecto del cielo demasiado brillante (§7).

## Medido en la b259 (25/12)

- **ZR: 60 de 60.** Service Rifle, quieto, sin pelea, un toque cada 1,5 s: cadera 60 ms 20/20, apuntando 60 ms 20/20, cadera 30 ms 10/10, cadera 200 ms 10/10. Lo dicen el rastro y las balas en pantalla. Del toque a la bala: 76 ms de mediana, 109 el peor.
- **Las medidas anteriores estaban mal.** `press` y `release` iban en dos mensajes por Wi-Fi y la consola los recibía de a tandas; si caían juntos, el toque desaparecía antes del juego. Con entregas cada ~307 ms la cuenta da 3,9, 13 y 20 de 20 para 60, 200 y 500 ms; se midió 3, 11 y 20.
  En esa misma prueba con la b259 el juego registró 29 toques y los 29 dispararon. **Para toques cortos usar `clickSeq +ZR,W60,-ZR`**, que cronometra la consola.
- **Sigue abierto:** el usuario notó toques perdidos desde la cadera con el mando real, jugando. Esta prueba no cubre pelea, movimiento ni otras armas. Después jugó con el rastro y se encontró la causa: ver «ZR que no dispara».
- **Sonido:** la cola de 6 bloques (128 ms) no se vació en pelea chica, pelea grande y cargas: la mezcla más lenta tardó 61 ms y la espera más larga fue de 38. No se escuchó ni se midieron los disparos que faltan (`choose_record`).
- **Guardado:** en una carpeta aparte, tres guardados con el mismo nombre y una carga en la misma sesión; quedó un solo `.fos`, sin restos. En otra corrida se guardó encima de ese archivo: el contenido cambió y tampoco quedaron restos. Un `.nvsw-old` puesto a mano volvió a su nombre al arrancar y otro, con la copia nueva ya puesta, se borró.
  **Sin probar:** cargar la copia de la SD después de reiniciar, y un corte de luz real. `NV_SAVE_OUT` sólo acepta carpetas dentro de `own/`: las rutas viejas, con `ruta-prueba`, no copiaban nada.

## Qué cambió en la b259

- **Guardado:** el arreglo de la segunda revisión, con la terminación `.nvsw-old`. Vale para `.fos`, `.nvse` y el `.ini`. Al arrancar, antes de listar las partidas, se repone la que haya quedado apartada. La prueba aislada cubre cada punto de corte.
- **Sonido:** 6 bloques en la cola del dispositivo, 128 ms en vez de 171. No arregla los disparos que faltan (`choose_record`, sin medir).
- **ZR, sólo registro:** `NVSW_RASTRO_TIRO=1` anota de cada toque cuándo lo leyó el juego, si lo vio recién apretado, los intentos de disparo con el estado de las capas 4, 5 y 6, y las balas.
  El segundo repaso agregó la marca `0x3f0`, con la que el juego descarta el toque, y la secuencia de acción y grupo, que muestra qué cortó un tiro ya empezado.
- **Ojo al leerlo:** «soltado» incluye los 80 ms que el port retiene cada botón (`HOLD_KEY_MS`): un toque de 60 ms se ve de unos 140.
- **Física en dos hilos:** corregidos la reserva sin mirar, el hilo que no arranca, la señal común y el tamaño del router. Sigue apagada.

## Mods revisados: ESM Fixes y BSA Patcher (26/12, en la PC; sin probar en la consola)

- **Vanilla BSAs Patcher (Nexus 98738):** descomprime los BSA y repara sonidos (cuáles, sin revisar). De los del juego sólo están comprimidos Meshes, Textures, Textures2 y Misc. Textures2 sin comprimir ya se
  midió en la b249: +1,0 y +1,2 % en celdas, tirones iguales. Meshes y Textures, sin medir. Prioridad baja.
- **Ultimate Edition ESM Fixes Remastered (Nexus 92289):** los parches corresponden a los archivos usados (todas las sumas bien) y `esm` lee los corregidos (`cell_offsets_real` pasa). Total: 428 MB.
  - A favor: ningún registro comprimido. En `FalloutNV.esm` eran 33.179, de ellos 29.363 de terreno: podría bajar tirones al cambiar de celda.
  - En contra: unos 2.450 actores más siempre cargados sólo en `FalloutNV.esm` (2.109 criaturas y 330 personajes). Costo en memoria y CPU, sin medir.
  - Partidas: cambia miles de registros y quita 106 objetos de Old World Blues. Probar con una copia, sin guardar encima.
- **Prueba:** b260, mismo recorrido al aire libre con el mod apagado y encendido; FPS, tirones y memoria.
