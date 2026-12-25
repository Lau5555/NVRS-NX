# Los problemas más grandes de NVRS-NX · 24/12/2026

Para un agente que llega de cero. Port de nv-rs (Fallout: New Vegas en Rust) a una **Switch Lite** con deko3d. **Meta: 30 FPS estables con los
relojes de fábrica y calidad de PC** (perfil `medium.ini`). No se ganan cuadros bajando gráficos. Reglas y mapa del proyecto: [README.md](README.md).

**Versión publicada: b252**, a medio medir. La **b253** está escrita, sin compilar ni publicar: sus cambios se nombran abajo para no repetirlos.
Todos los ms son por cuadro. Los renglones inclusivos se solapan: no se suman.

## Dónde estamos

| Escena | FPS | Build | Qué manda |
|---|---:|---|---|
| Al aire libre, celdas | 26,6 | b241 | Hilo principal |
| Casino, cruzando / quieto | 20 / 23,9 | b241 | Hilo principal |
| Salón de Goodsprings / interiores pesados, quieto | 18 | b251 | GPU |
| Pelea chica en Goodsprings | 7 a 11 | b252 | Hilo principal |
| Pelea grande (16 enemigos) | 4 a 5 | b252 | Física, IA y sonido |
| Partida real de 22 min, de noche | 17,9 de media | b251 | Mezcla |

Las peleas no salen iguales de una pasada a otra: una diferencia menor al 10 % con dos pasadas no dice nada.

## 1. Peleas: 4 a 11 FPS (el más grande)

Perfil de una pelea con la b250, 227 ms por cuadro con el perfilador puesto ([perfiles/b250-pelea-principal.txt](perfiles/b250-pelea-principal.txt)):

| Parte | ms | Estado |
|---|---:|---|
| El principal **quieto**, esperando a los hilos 31 y 32 (IA y física) | 80 | **Abierto** |
| Sonido (`bs_audio_manager_update`) | 39 | Atacado en la b253, sin medir |
| Escena (`update_downward`) | 33 | Abierto |
| Dibujo del mundo (`world_frame`) | 27 | Casi todo por plantillas desde la b247 |
| Marcas de impactos (`projected_with_found_slot`) | 17 | Atacado en parte en la b253 |
| Animación de personajes (`parallel_update_animation_scenegraph`) | 15 | Abierto |
| Scripts (`script_run`) | 8 | Abierto |

**Qué decide la duración del cuadro.** El principal larga los hilos 31 y 32 (`008c78c0`), dibuja y actualiza el sonido **mientras ellos trabajan**, y después los
espera. En la pelea grande el cuadro dura lo del hilo 32 (146 ms) más lo que el principal hace antes de largarlo y después de esperarlo (unos 81):

- **Ahorrar en el sonido o el dibujo no acorta la pelea grande:** sólo alarga la espera. En la chica, con menos física, sí se nota.
- **Lo que cuenta:** la física del 32, y del principal `main_update_non_render_safe_ai_tasks` (40 ms, después de la espera: huesos 15, proyectiles e impactos 13), jugador
  (11), scripts (8) y lo anterior al largado.
- La espera la agrega un arreglo de nv-rs (`NV_SCRIPTS_AFTER_AI_TASKS`, `crates/host/src/fixes.rs`): el juego original corre los scripts a la vez que la IA. **No quitarlo:**
  sin él un script puede chocar con el paso de física y colgar el juego.

**La clave es la física.** El hilo 32 gasta 126 ms en Havok (choques 72, integrar 55) y el 31 está quieto 215 de 227. Con menos de 20 FPS el juego da siempre
3 pasos de física por cuadro, de unos 42 ms cada uno.

- `NVSW_FISICA_PASOS=2` (b252): giro en la pelea grande 5,1 → 7,1 FPS, granadas 4,3–4,8 → 5,6–6,9, tiroteo 4,3 → 4,7. **Tiene un costo:** por debajo de 30 FPS,
  cuerpos y objetos avanzan hasta un tercio menos por cuadro. Está apagado; lo decide el usuario.
- `NVSW_FISICA_HILOS=1` (b253, apagado, sin medir): la simulación en varios hilos que Havok ya trae, con los avisos de choque bajo un candado.
- **Descartado con medidas:** `HAVOK:fMaxTime=0.0333` (−11 a −23 %) y repartir animaciones con `bTaskletActorSceneGraphUpdates` (sin ganancia clara).
- **Descartado por el usuario:** animar menos seguido a los personajes lejanos.

**Qué haría falta:**
1. Abaratar un paso de Havok. Código: `crates/engine-typed/src/havok/` y `crates/engine-havok/src/units/`. El resumen del perfil del hilo 32
   (b252) está en `switch/PLAN-HILO-PRINCIPAL.md`: muchas funciones chicas, la mayor 2,7 %.
2. Adelantar a la espera algo de lo que el principal hace después, si se demuestra que no toca lo mismo que los hilos 31 y 32.
3. Escena y animación: buscar trabajo repetido por hueso y por objeto quieto.

## 2. El hilo principal hace casi todo, también fuera de las peleas

Tres núcleos disponibles y uno solo ocupado de verdad. En la b241, el casino gasta 22,8 ms en dibujar, 14,4 en la escena y 14,0 en decidir qué se ve, de un
cuadro de 50. El perfil propio es plano: ninguna función pasa del 2 %, así que **no hay una función mágica para optimizar**.

- `NV_PAR_BONES` no ganó. `NV_PAR_RENDER=1` baja a 2–3 FPS: muy probable, un aviso escrito a la SD en cada reparto (arreglo para la b254, sin comprobar; ver el final de `../PLAN-HILO-PRINCIPAL.md`).
- **Sin intentar:** preparar un cuadro mientras se dibuja el anterior. Es lo que más podría dar y lo más riesgoso.
- El cuarto núcleo necesita un NPDM propio. No está pedido: consultar antes.
- PGO queda para cuando una build pase todas las pruebas, con permiso del usuario.

## 3. Tirones

De peor a menor, en partidas reales:

| Tirón | Qué se sabe | Estado |
|---|---|---|
| 1,0, 1,5 y 1,9 s con el hilo de dibujo en «trabajo propio» | **Sin causa conocida** | La b253 anota el comando más largo |
| Hasta 2 s leyendo de la SD | Todas las lecturas compartían un candado; una de 30 KB tardó 1,45 s | b253: un candado por archivo |
| 1,1 y 2,3 s al guardar | Dos casos | Abierto, sin investigar |
| ~0,5 s cuando se arma una cara | El principal espera a otro hilo que lee la SD | b253: deja las cargas para el cuadro siguiente |
| ~250 ms cuando aparece un personaje | Su camino se calcula en el momento | Abierto |
| 100 a 300 ms al cruzar celdas | Cargas y texturas | Abierto |

El principal lee de la SD a 11 KB/ms cuando está solo y a 5,5 si otros hilos leen más de 1 MB. Sólo 582 de 17.860 tirones guardados tienen lecturas suyas: arreglar la
SD quita algunos de los largos, no sube los FPS.

## 4. Cosas que aparecen de golpe (pop-in)

- En la partida real las cargas se amontonaron 58 veces: hasta 450 por terminar y 35 s en vaciarse. El principal termina de 1 a 3 ms de cargas **por cuadro**, así que
  a 16 FPS avanza mucho menos que a 60. En la ruta de prueba eso no pasa: **no sirve para medirlo**.
- `NVSW_CARGA_RITMO=1` reparte según lo que dura el cuadro. Apagado; en medición con la b252.
- El fundido del juego funciona igual que el traducido: el problema no sale de ahí.

## 5. Mando: unos 200 ms de retraso en el salón

- Son 2,2 a 2,7 cuadros a cualquier velocidad: **si suben los FPS, baja solo**. En el salón manda la cola de la GPU, no la lectura del mando.
- Encendidos: `NVSW_STICK_FRESCO` (−20 a −30 ms) y `NVSW_RITMO_GPU=1` (cuadros parejos, pero suma unos 20 ms). `NVSW_RITMO_GPU=propio`, en medición.
- Dos imágenes en vez de tres: descartado, pierde 12 a 17 % de FPS.

## 6. Memoria

- 3011 MiB para el juego; 1056 son la ventana del exe, apartada entera al arrancar. Achicarla a 768 MiB terminó en un cierre (b143).
- Una partida de 24 minutos se cerró sin memoria (b241). **Lo probable, sin comprobar, es fragmentación:** había 568 MiB libres y falló un pedido de 9,5 MB.
- Ya hecho: una sola copia de cada sonido (b249) y texturas releídas de la GPU en vez de guardadas dos veces (b252, +150 MiB libres).
- **Falta:** una sesión de una hora cambiando de zona, y anotar el pedazo libre más grande.

## 7. Defectos a la vista

- Paredes de roca estiradas en la presa: la b253 trae un posible arreglo (`NVSW_REPETICION`), sin comprobar.
- Mancha gris en el terreno lejano: no se volvió a ver desde la b249, pero falta mirar la orilla del lago.

## Por dónde empezar sin consola

1. Leer `havok/` buscando copias, búsquedas lineales y trabajo repetido por par de choque (punto 1).
2. Hacer que el principal también camine tareas en `NV_PAR_RENDER` (`caller_swap` se niega desde el 20/12).
3. Diseñar, sin escribir código todavía, un cuadro solapado: qué datos comparten el principal y el dibujo (punto 2).
4. Seguir en el código el camino de un guardado y ver qué escribe el hilo principal (punto 3).

**Antes de proponer algo:** buscarlo en `../PLAN-HILO-PRINCIPAL.md`, donde está lo descartado y por qué. **Al entregar:** separar lo medido de lo supuesto, trabajar en
una rama propia, y no compilar otra build mientras la anterior no esté probada entera. La consola la presta el usuario: pedirla siempre.
