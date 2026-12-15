# Plan: sacar trabajo del hilo principal (15/12)

## Dónde estamos

- Escena fija, relojes de fábrica: **10,9 FPS / 92 ms** por frame (bloque 36).
- El hilo principal está ocupado ~94 % del tiempo. Los demás hilos casi no trabajan: IA ~2,5 %,
  render ~4 %, sonido ~4 %. Los núcleos 1 y 2 están libres.
- Del frame del principal (inclusivo, perfil del 32):

  | Parte | Peso |
  |---|---|
  | Dibujo del mundo (`world_pass`/`render_pass`) | ~43 % |
  | Culling (`bs_process`) | ~31 % (se solapa en parte con lo anterior) |
  | `run_main` (lógica) | ~17 % |
  | Actualización de la escena (`update_downward`) | ~14 % |
  | Scripts | ~7 % |
  | Espera a los hilos de IA | ~5 % |

- El perfil es plano: ninguna función pasa 1,5 %. Reescribir funciones de a una da poco
  (estimado 12–13 FPS como techo). Para multiplicar hay que **mover bloques enteros a otros núcleos**.

## Lo que ya existe en la base y por qué hoy pierde

**Hilo de dibujo** (`NV_DRAW_THREAD`, `engine_core::draw_thread`, `engine_typed::draw::capture`):

- En el corte, el principal copia los objetos que el dibujo lee (el «paquete»). El ayudante dibuja
  el mundo leyendo por el paquete, y el principal sigue con la cola del frame.
- Medido en Switch: 7,4 FPS en la base nueva (sin el hilo 9,6). En la base vieja (bloque 12) el
  trabajo costaba **~50–56 ms en el ayudante contra ~29–31 ms en el principal**, y el principal se
  unía **enseguida**:
  - en `00b63a90` (la cuenta del grupo de refracción del acumulador);
  - o, sin esa espera, en `00875110` (el resto del dibujo del frame: primera persona, etc.).
- Dos problemas:
  1. **Uniones tempranas**: lo que viene después del mundo usa el acumulador, así que no hay
     solapamiento.
  2. **Leer por el paquete es caro**: cada lectura busca la copia del objeto y una función que
     recibe un puntero arma una imagen en la pila. Casi duplica el costo.

**Culling en paralelo** (`NV_PAR_RENDER`): con 1–2 ayudantes queda en 9,4–10,1 FPS (sin ganancia),
aunque baja el peor frame de ~310 a ~190 ms.

## El plan, por fases

Cada fase es un bloque o más, con su medición en la escena fija y en el perfil. Lo que no gana se
apaga.

### Fase 0 — Ver qué pasa (sin cambiar el comportamiento)

1. Los contadores del hilo de dibujo (espera del principal en cada punto de unión, tiempo del
   trabajo, tiempo del corte, aciertos y fallos del paquete) van a un archivo de la SD. Hoy van a
   stderr, que no llega.
2. Perfil del host con `NVSW_PERFIL_COMPLETO=5,<hilo nv-draw>` con el hilo de dibujo encendido:
   cuánto del trabajo del ayudante es el lookup del paquete y cuánto es el dibujo.
3. Lo mismo para `NV_PAR_RENDER`: cuánto tarda cada tarea, cuánto espera el principal y cuánto
   cuesta el registro de lo que los ayudantes «anotan» y el principal vuelve a correr.

**Salida:** el número de cada costo, para elegir entre las fases 1 y 2 con datos.

### Fase 1 — Que el paquete cueste lo mismo que leer la memoria

- Reemplazar la búsqueda por objeto por una tabla directa dirección→copia (páginas copiadas), con
  el mismo camino sin tabla que el bloque 36 en lo que no se copió.
- Las imágenes en la pila de objetos copiados, una sola vez por corte, no una por llamada.
- **Meta:** el trabajo del ayudante ≤ 1,2 × el mismo dibujo en el principal.

### Fase 2 — Que el principal no se una enseguida

- Pasar al trabajo del ayudante lo que sigue al mundo y usa el acumulador: la cuenta de refracción
  (`00b63a90`) y el resto del dibujo del frame (`00875110`: primera persona, menús 3D, agua y
  reflejos si van detrás).
- La unión queda en el próximo `Main::OnIdle` (como prevé el diseño de nv-rs), salvo en los
  frames «serie» que ya están definidos (V.A.T.S., carga, guardado…).
- **Meta:** principal ≈ 92 ms − el dibujo (~40 ms) → **~50–55 ms (18–20 FPS)**, con el ayudante en
  paralelo.

### Fase 3 — Culling en los núcleos libres

- Con los números de la fase 0, ajustar el reparto de `NV_PAR_RENDER`: tareas más grandes,
  ayudantes fijos en los núcleos 1 y 2, y menos registro que reproducir en el principal.
- Si el culling queda dentro del trabajo del ayudante de dibujo (fase 2), se paraleliza ahí.
- **Meta:** sacar 10–15 ms más del principal.

### Fase 4 — Lo que queda en el principal, función por función

- Con el dibujo fuera, el perfil del principal cambia: lógica, escena, scripts. Ahí vuelven a
  servir los bloques de reescritura (registros, `with_stack`, código más chico como en el 36–38).
- **Meta:** principal < 33 ms.

## Fase 0: resultados (15/12)

- `draw.txt` (corrida sobre el 33): el trabajo del ayudante tarda **~68 ms por frame**; el principal
  espera ~69 ms en `00b63a90` en los 1.200 frames. Cero solapamiento.
- Perfil de todos los hilos con el hilo de dibujo (sobre el 37, 7,7 FPS): el ayudante es el hilo 37,
  ocupado 50 %; el principal sólo 40 % (el resto espera). El trabajo del ayudante:

  | Parte | % |
  |---|---|
  | Dibujo del juego (el mismo código que en el principal) | 53 |
  | Modelo D3D9: con el hilo de dibujo no hay dibujo nativo | **15** |
  | Otros | 10 |
  | Paquete / estado propio (`OwnView::read_into`…) | **8** |
  | Maquinaria de nv-rs | 5,5 |
  | Memoria por la tabla (`load_checked`/`store_checked`: las direcciones del ayudante caen fuera de la ventana baja) | **4,4** |
  | libc | 3 |

  ~27 % es costo propio del ayudante: sin él, el trabajo bajaría a ~45–50 ms.
- **Por qué el principal se une enseguida** (`fn_008706b0`, `main_p2.rs`): justo después del mundo
  vienen la cuenta de refracción (`00b63a90`), las normales de refracción (`00874920`), la primera
  persona y sus destinos, y el resto del dibujo (`00875110`). Todo usa el acumulador del mundo.

## Fase 2, corregida

Unirse en el próximo `OnIdle` sólo solaparía la cola del frame (interfaz, present), que es chica. El
solapamiento que sirve es con **la lógica del frame siguiente**:

1. El trabajo del ayudante es todo el dibujo del frame N (mundo + refracción + primera persona + el
   resto de `00875110`), no sólo el mundo.
2. La unión se mueve al principio del culling del frame N+1: el culling vuelve a llenar el
   acumulador que el dibujo usa. Entre el corte y esa unión, el principal corre la cola de N y la
   lógica de N+1 (`run_main`, scripts, escena: ~40–50 ms).
3. El paquete tiene que cubrir lo que la lógica de N+1 cambia y el dibujo de N lee (objetos,
   transformaciones, luces, propiedades de shader, búferes de geometría), no sólo lo que cambia la
   cola. Es el modelo de NVForever («todo el frame desfasado un frame»).
4. Antes, lo barato: el dibujo nativo con el hilo de dibujo (−15 %), el camino sin tabla para las
   direcciones del ayudante (−4 %) y el paquete por tabla directa (−8 %).

Techo con esto: max(lógica + culling del principal, dibujo del ayudante) ≈ max(~50, ~45) ms →
**~20 FPS**. Para 30, los dos tienen que bajar de 33 ms (fase 3 y 4).

## Cuánto se puede esperar

| Hasta | Principal | FPS |
|---|---|---|
| Hoy | 92 ms | 10,9 |
| Fase 2 | ~50–55 ms | ~18–20 |
| Fase 3 | ~40–45 ms | ~22–25 |
| Fase 4 | < 33 ms | 30 (si el ayudante de dibujo también baja de 33 ms) |

Los 30 estables piden que **los dos** hilos bajen de 33 ms. Es trabajo largo de motor: el diseño
del hilo de dibujo es de nv-rs y está marcado «experimental, no funciona todavía» en la base.

## Riesgos

- Datos compartidos sin candado entre la cola del frame y el dibujo (objetos que se mueven,
  luces). El paquete existe para eso; cada cosa nueva que entre al trabajo del ayudante necesita su
  copia o su unión.
- La base nueva puede cambiar el diseño (es de nv-rs): conviene seguir `UPSTREAM.txt` antes de
  cada fase.
- El bloqueo intermitente de la carga (`011d5a9c`) sigue ahí y algunas corridas no llegan al mundo.
