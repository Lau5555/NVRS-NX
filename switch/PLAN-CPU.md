# Plan: reescribir funciones para bajar el CPU del hilo principal (nv-rs switch B)

14/12/2026, sobre la 0.29 (nv-rs `8da4958c`). Datos: escena fija a 1280x720, **9,7 FPS / 103–106 ms
por frame, todo lógica** (el render ocupa ~8 ms), y el perfil del host de 90 s en el mundo
(`NVSW_PERFIL_HOST=1`, hilo 5, cortes B − A sin recorte; ELF `~/fnv/nro/nvhost-b29.elf`).

## Dónde se va el hilo principal (tiempo propio, hilo 5 = 100 %)

| Grupo | % | Funciones principales |
|---|---|---|
| Maquinaria de nv-rs | **19,6** | `with_stack` 7,9 · `call` 2,8 · `Store::load` 1,7 · `vcall` 1,3 · `push_frame` 0,7 · `call_next` 0,6 · `zero_raw` 0,6 · `x87_dot3_store32` 0,7 |
| Sin símbolo (`??`) | 7,2 | sin resolver (fuera del ELF: núcleo/svc o código generado) |
| Estados de render | ~6 | `texture_data_values` 0,9 · `stage::apply` 0,8 · `set_render_state` 0,7 · `set_stage_state` / `apply_stage_states` 0,6 c/u · `apply_sampler_states`, `set_alpha_*`, `set_sampler_state`, `set_blend`, `set_texture` ~0,4 c/u |
| Grabación por dibujo | ~4,6 | `prepare_streams` 0,9 · `draw_packed` 0,8 · `Recorder::emit` 0,7 · `set_constants_with` 0,6 · `direct_binding/stream_source/texture` ~1,2 |
| Culling | ~4,1 | `plane_distance` 1,4 · `read_children_ahead` 0,7 · `bound_update`, `do_culling`, `fade::decide`, `merge`, `update_children` ~0,4 c/u |
| Lotes y acumulador | ~4 | `set_world_transform` 1,2 · `render_standard` 1,1 · `render_group` 0,9 · `render_next_alpha` 0,8 · `process_commands`, `make_matrix`, `compare_by_depth` ~0,5 c/u |
| std genérico | ~1,7 | `RandomState::hash_one` (SipHash) 0,8 · iteradores `FilterMap`/`try_from_fn` ~0,9 |
| Audio en el principal | 0,8 | `dsound::cursors_at` |
| Esperas / candados | 0,4 | el principal casi no espera: **está calculando** |

Ninguna función pasa del 3 % salvo `with_stack`. Igual que en los bloques 13–19: el costo está
repartido, así que el plan son **grupos** de funciones, no una sola.

## Hallazgo 1 (lo primero): los caminos en registros de los bloques 21–24 no se toman

`with_stack` volvió a 7,9 % (en el bloque 23 «casi desapareció»). Lo que más pesa son justamente las
funciones que ya se habían pasado a registros:

| Instancia de `with_stack` | % |
|---|---|
| `math::compose` | 1,24 |
| `math::invert_non_uniform` | 0,63 |
| `culling::update::update_world_transform` | 0,48 |
| `math::inverse_4x4` | 0,45 |
| `math::transpose` | 0,29 |

El código de los bloques 21–24 sigue en el árbol (`compose_registers`, `apply_registers`…), pero el
cuerpo con marco emulado es el que corre. Entonces `registers_ok(e)` o alguno de los
`typed_direct(...)` que lo custodian (`compose_direct`, `transpose_direct`, `invert_direct`) da
falso con la base nueva. En release, `typed_direct` sólo mira el bit de la familia: alguna familia
(`dispatch`, `pathing` o `engine_core::typed::leaf`) quedó **sin modo directo**, posiblemente porque la
base nueva registra algo encima de una de sus direcciones (`State::replaced` apaga la familia entera).

- **Paso 1a:** al arrancar, loguear qué familias están en directo y, para cada guardia de `math.rs`,
  cuál da falso (una línea en `log.txt`). Sin perfil: una corrida corta hasta el mundo.
- **Paso 1b:** arreglar la causa (la familia o la guardia), no saltear la guardia.
- **Esperado:** volver al nivel del bloque 24. Ahí estas cinco funciones juntas valían +8–10 %
  (11,4 → 12,3). Techo de este paso: unos 3–5 ms por frame más lo que arrastren sus llamadores.
- **Además:** si una familia entera está apagada, también corre emulado todo lo demás de esa familia.
  Eso explicaría parte del salto de `call`/`vcall`/`Store::load`, y la ganancia podría ser mayor.

## Paso 0: medir bien antes de reescribir

1. **Pasar los arreglos de `corrida.py` al repo** (están en la bitácora del bloque 29): `TITULO`
   `05FC7BA04DE58000`, referencias rehechas, IP por variable, la ruta de `Save1_Exterior.fos`.
2. **0.28 contra 0.29 en la misma escena** (la 0.28 se reproduce byte por byte), con el mismo
   `entorno.txt` y el mismo `.ini`. Separa cuánto vino de la base nueva y cuánto del port.
3. **Perfil inclusivo** del hilo 5 (líneas `I` con `NVSW_PERFIL_COMPLETO=5`) para saber qué
   llamadores pagan `call`/`vcall`/`with_stack`. El tiempo propio solo no alcanza para elegir.
4. Cada cambio se mide con **dos corridas de escena fija**. Ruido conocido: ±0,2 FPS.

## Paso 2: el resto de `with_stack` (marcos emulados que quedan)

Por orden de peso: `lighting30::light_set_up` 0,28 · `scene::skin::skin_bound` 0,26 ·
`script_lines::run_lines` 0,26 · `scripts::expression::eval` 0,24 · `defined_constant_now` 0,20 ·
`geometry_update_world_bound` 0,16 · `world_view_work` 0,15 · `set_light_direction` 0,14 ·
`geometry_constants_with` 0,14 · `process_commands` 0,14.

Misma receta que en los bloques 21–24. Los valores se pasan en registros y no se reserva un marco en la
pila emulada. Se mantienen las mismas lecturas antes de escribir, las mismas palabras guardadas y los
mismos pasos del slicer de hilos. El camino rápido sólo se toma con `registers_ok` y con todas las
llamadas en directo. **Esperado: ~1,5–2 %.**

## Paso 3: estados de render y grabación por dibujo (~10 % juntos)

- Los `set_*_state`/`apply_*` pasan cada estado por la memoria emulada y una caché por estado. Hay
  que juntarlos en una sola pasada por dibujo, con una caché nativa de los estados del dispositivo
  (un arreglo en Rust; el estado del juego se escribe igual). Comparar sólo lo que cambió.
- `Recorder::emit` + `set_constants_with` + `direct_*`: emitir un paquete por dibujo con las
  constantes y los bindings juntos en vez de uno por llamada.
- Regla del bloque 11: **nada de caché de dibujos completos** (`NV_DRAW_ITEMS` fue peor en la Switch).
  El ahorro tiene que venir de hacer menos trabajo por dibujo, no de recordarlo.
- **Esperado: ~3–4 %.**

## Paso 4: lo genérico de std y el audio

- `RandomState::hash_one` (SipHash) en el hilo principal. Hay que encontrar los `HashMap` calientes
  (perfil inclusivo) y pasarlos a un hash rápido (FxHash) o a arreglos indexados. ~0,8 %.
- Iteradores `FilterMap`/`flatten`/`try_from_fn` en caminos por dibujo. Reescribirlos como bucles
  simples donde el perfil lo marque. ~0,5–0,9 %.
- `dsound::cursors_at` corre en el principal y bajo el candado: es lo pendiente desde el bloque 18
  (audio fuera del candado, ≤3 ms).

## Paso 5: culling

- `plane_distance` (1,4 %) es emulación x87 exacta: **no se toca** (decidido en el bloque 23).
- `read_children_ahead`, `bound_update`, `merge` y `fade::decide`: candidatos a registros (~1 %).

## Reglas para cada reescritura

1. Mismo resultado bit por bit: mismas lecturas, escrituras y pasos del slicer. Si hay test
   diferencial de nv-rs para la función, tiene que pasar en la PC antes de compilar para la Switch.
2. Guardado con `registers_ok` y `typed_direct` (si un mod o un override toca la función, corre la
   versión original).
3. Un bloque por grupo, con PARCHE nuevo, compilado en GitHub Actions, con dos corridas de escena
   fija y una captura del mundo para comparar la imagen.
4. Lo que no gana nada, pero es correcto y no cuesta, se queda (como el bloque 24). Lo que empeora se
   revierte.

## Qué se puede esperar

| Paso | Ganancia estimada |
|---|---|
| 1 (caminos en registros recuperados) | +8–10 % o más, si había una familia entera apagada |
| 2 (resto de `with_stack`) | +1,5–2 % |
| 3 (estados y grabación) | +3–4 % |
| 4–5 (std, audio, culling) | +2–4 % |

Juntos: de **~9,7 a ~12–13 FPS** en la escena fija. **Con reescribir funciones no se llega a 30**:
el principal tendría que bajar de ~105 a 33 ms. Para eso hace falta el dibujo desfasado un frame
(modelo NVForever, techo medido ~16–20 FPS) y, al final, overclock/LSFG. Este plan baja el piso
para que esos cambios arranquen de más arriba.

## Actualización 16/12 (bloques 61–69, base phaseone `6f23f73a2`)

Perfil de la base con dibujo nativo (`~/fnv/medidas/perfil62b`, ELF `nvhost-b62.elf`, hilo 5): el reparto es el
mismo que arriba. Maquinaria ~10,7 % (`with_stack` 5,5 % = la suma de los cierres inlineados de cada llamador,
≤0,3 % por llamador), `shader` 18 %, `draw` 9,5 %, `render` 6,1 %, culling 4,8 %. Esperas 7,4 % (`present`
esperando al GPU 4,6 %, el candado del audio ~0,3 %). **Ninguna función propia pasa del 1,2 %.**

Hecho:
- **68**: `RandomState::hash_one` (SipHash, ~0,7–0,8 %) fuera de los tres llamadores calientes, sacados del
  desensamblado: `ExtendState::slots` (`TypeId`, cada `ext::<T>()`), `ExtendState::active` (cada `call_next`) y
  `Mem::asked` (cada `malloc`/`free`). Pasan a `AddrMap`. Queda SipHash en mapas de jip/nvse/johnnyguitar (~0,3 %).
- **69**: medidores del armado a archivo (`NV_SETUP_TIME` + `NVSW_SETUP_LOG`) y con tiempo real
  (`NV_DRAW_ITEMS` + `NVSW_ITEMS_LOG`).

Revisado y sin margen: la lectura/escritura de memoria (una rama y una carga desde los bloques 36/39), la
profundidad de la cola de render, `typed_overridden` (filtro de 256 bits; meterlo en línea agranda `.text`, lo
que el 36 mostró que cuesta).

**Lo grande que queda es el costo por dibujo** (`PLAN-HILO-PRINCIPAL.md`, «Estado al 16/12»): 62,6 µs por
dibujo + 33 ms fijos por frame, y con `NV_DRAW_ITEMS=1` 52,4 µs + 43,4 ms. El próximo paso es encontrar los
~10 ms fijos que agregan los registros (perfil del host con y sin ellos).


**Corrección (16/12, sin consola):** ese ajuste no vale. Las 3 ventanas de 387–600 dibujos de cada corrida tiran de la recta; en las de la escena (≥900 dibujos) base 92,0 ms y registros 92,7 ms: iguales. Los 72 µs del «camino común» son una muestra con caché fría (en descanso, 31–38 µs). `NV_DRAW_ITEMS` queda descartado.