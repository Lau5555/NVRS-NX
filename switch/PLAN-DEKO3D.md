# Plan 6b: render de nv-rs directo sobre deko3d (sin wgpu ni naga en la Switch)

> **Documento histórico.** El estado vigente está en [relevo/README.md](relevo/README.md).

Estado: **en curso desde el 16/12** (pedido del usuario: "hacelo completo, como sea mejor"). Reemplaza la
propuesta anterior del mismo día.

## Dónde estamos

**16/12:** las etapas del 6b están en los bloques 70–75 y la medición en 76–77 (recorrido desde el juego,
`perf.txt` abierto una vez); el 78 agrega prioridades de hilos y 79–83 reescrituras chicas del hilo principal. Todo sin medir: lo decide
`scripts/sesion-6b.sh` con el NRO del 83.

```text
HOY (B)
juego ─► dibujo nativo + D3D9 emulado (engine-platform) ─► d3d9-stream (hilo de render)
      ─► d3d9-wgpu: semántica D3D9 (42k líneas) ─► API wgpu (despacho dinámico, `custom`)
      ─► wgpu-dk: graba `Vec<Comando>` ─► al enviar: deko3d
shaders: SM3 ─► WGSL (sm/wgsl.rs) ─► naga (parse + validación) ─► GLSL 450 ─► uam 1.1.0 de serie ─► DKSH (caché SD)
```

Medido: el hilo de render está ocupado 9–14 ms por frame y **no es el freno** (el principal sí). El GPU ~24 ms
en el mundo; el Pip-Boy **sí está limitado por el GPU** (un desenfoque de ~60 ms). La luz de escena (oclusión
ambiental) está apagada en la Switch porque naga no deja leer profundidad en GLSL.

## Decisión de arquitectura

Lo que hay que conservar es la **semántica de D3D9** (estados, formatos, conversiones de shaders, consultas, los
casos raros del juego): son 42k líneas de `d3d9-wgpu` que upstream sigue corrigiendo. Reescribirlas para deko3d
daría años de divergencia y no movería el freno. Lo que sobra son **las capas entre esa semántica y la GPU**:
la API de wgpu con despacho dinámico, la grabación intermedia de `wgpu-dk`, WGSL y naga.

Por eso el 6b se hace así (el modelo de renut/banjo-nx: un backend fino que escribe las palabras de comando de
deko3d, shaders en GLSL compilados por un uam con pases propios, caché DKSH armada en la PC):

```text
META
juego ─► dibujo nativo ─► d3d9-stream ─► d3d9-wgpu (semántica D3D9, sin cambios de upstream)
      ─► wgpu-nx: fachada estática con la forma de la API de wgpu, escrita directo sobre deko3d
         (cada `set_*`/`draw` escribe en el DkCmdBuf; sin dyn, sin Vec intermedio)
shaders: SM3 ─► GLSL directo (sm/glsl.rs) ─► uam de renut (parches + pases) ─► DKSH (caché precompilada)
```

`d3d9-wgpu` se compila en Horizon contra `wgpu = { package = "wgpu-nx" }` (el mismo truco que hoy usa
`wgpu_deko3d = { package = "wgpu-dk" }`): el código de upstream no cambia y sus arreglos siguen entrando.

## Etapas (un bloque o más cada una, interruptor y capturas en cada medición)

| Etapa | Qué | Gana | Riesgo |
|---|---|---|---|
| **E1** | uam de renut-nx: frontend residente (−20 % de compilación medido por ellos) y los pases de banjo-nx detrás de `NVSW_UAM_FLAGS` (1 PRMT, 2 offsets, 4 desplazamientos, 8 caché de interpolación, 16 elección por shader, 256 uniones uniformes). Los arreglos de corrección (planificación determinista, stall 2, sin dual issue) ya estaban en nuestro `console-library.patch`. Compilado en el CI desde `switch/deko3d/uam-renut`; flags en la clave de la caché DKSH | compilación; GPU según flags (medir) | bajo: con flags 0 el código sale como el de serie |
| **E2a** (hecho, bloque 71) | Caché previa a naga: cada etapa (DKSH + texturas combinadas) guardada por huella del WGSL, entrada, etapa, mapa de ranuras, traductor (`shaders.rs` + versión de naga), uam y flags; el módulo naga se parsea recién en un fallo. Antes, aun con el DKSH en la SD, cada programa pasaba por parseo, validación y escritura de GLSL. `NVSW_SHADER_PREVIA=0` vuelve a lo anterior | tirones al entrar en zonas y al cargar | bajo |
| **E2b** (hecho, bloque 72) | Luz de escena (oclusión ambiental) posible en la consola: antes de naga, una `texture_depth_2d`/`_multisampled_2d` usada sólo con `textureLoad`/`textureDimensions`/`textureNumSamples` pasa a textura float y sus cargas toman `.x` (el hardware lee la profundidad con un `sampler2D` común). `scene_light::possible` le pregunta a wgpu-dk con sus seis programas (`llega_a_glsl`) sin armar pipelines. Verificado en la PC con los shaders reales: sin la reescritura fallan 4 de 6 con el error de siempre, con ella pasan los 6. Sigue siendo opcional (`NV_AO=1` o el ini); `NVSW_PROFUNDIDAD_FLOAT=0` la apaga | imagen (con costo de GPU, medir) | bajo-medio |
| **E2** | GLSL directo: `sm/glsl.rs` al lado de `sm/wgsl.rs` (mismo IR del SM3) y `ShaderSource::Glsl` en `wgpu-dk`. Los efectos propios que leen profundidad (luz de escena) con GLSL escrito a mano | luz de escena encendida, sin naga en los shaders del juego | medio: los bindings los fija el emisor |
| **E4a** (hecho, bloque 73) | Grupos de ligado preparados al crearlos: entradas en orden de binding y cuáles son dinámicas. Antes, cada dibujo con un grupo cambiado armaba un `Vec`, lo ordenaba y recorría la disposición por cada buffer; `recurso()` busca binario | hilo de render | bajo |
| **E4b** (hecho, bloque 74) | `dkp_bind` por diferencias dentro de una pasada: no reescribe los estados (shaders, rasterizado, mezcla, profundidad, vértices, reinicio de primitiva, sesgo) iguales a los del pipeline anterior; el mismo pipeline otra vez no escribe nada. Se olvida en cada pasada y cada corte de segmento. Contadores en el log de envíos. `NVSW_BIND_DIFF=0` vuelve a escribir todo | GPU (frente de comandos) y hilo de render | bajo |
| **E4c** (bloque 75, a pedido) | Dos interruptores para el GPU del Pip-Boy (un dibujo de desenfoque de 60 ms que debería costar 1–2 ms): `NVSW_COMPRESION=1` pone compresión del hardware en los render targets (como la swapchain y los ejemplos de deko3d; sin validar con copias, por eso apagado) y `NVSW_ANISO_MAX=N` topa la anisotropía. Ya estaban: barreras por riesgo fusionadas, Z24S8 para D24S8. No aplica: constantes empujadas (d3d9-wgpu no usa inmediatos al dibujar; las constantes van por el anillo). El shader del desenfoque no aparece en los `.sdp` con la forma anotada (s0 ×9 + 3 muestreadores; escaneados los 8.160 pixel shaders) y el port no compila HLSL: origen sin resolver, verlo en la consola (`tiempos.rs` vuelca su WGSL) | GPU (medir) | bajo (apagados) |
| **E3** | `wgpu-nx`: la fachada. Tipos y métodos que usa `d3d9-wgpu` (~25 objetos, ~60 métodos; descriptores y enums de `wgpu-types` tal cual), sobre los objetos de `wgpu-dk` sin traits; las pasadas escriben el DkCmdBuf al vuelo. Sale el crate `wgpu` del NRO | hilo de render (despacho y doble grabación) | alto: todo el render pasa por acá; el camino de hoy queda detrás de `NV_WGPU_NX=0` hasta igualar capturas |
| **E3: decisión (16/12)** | **Postergada con criterio de entrada.** Con `custom`, wgpu no usa wgpu-core: cada llamada es un `match` + una llamada dinámica (ns), y la doble grabación de wgpu-dk cuesta ~0,1–0,3 µs por dibujo ≈ 0,3 ms por frame en un hilo que tiene ~10 ms libres. La fachada son ~25 tipos y ~60 métodos y no tiene interruptor en ejecución (haría falta otro NRO). Se retoma si, con el principal arreglado, el hilo de render pasa a ser el freno (perfil: >5 % en `wgpu::`/`wgpu_dk::objetos`) | — | — |
| **E4** | Lo de deko3d (renut §4–5): constantes empujadas (`dkCmdBufPushConstants` por grupos de 64 B que cambiaron), memos con clave exacta (pipelines, ligados, framebuffers), barreras fusionadas, profundidad Z24S8, entrega de profundidad sin copia, caché DKSH armada en la PC desde la lista de pipelines de la consola | hilo de render y GPU, sin tirones | medio, cada uno con su interruptor |
| **E5** | Limpieza: naga y wgpu fuera del NRO, documentación, créditos (renut / masterspike52, banjo-nx, uam: zlib/MIT/MPL) | — | — |

## Reglas

1. **No tocar `d3d9-wgpu`** salvo agregados chicos y aislados (`sm/glsl.rs`, `cfg(target_os = "horizon")`), para
   seguir trayendo upstream sin conflictos.
2. **Cada etapa con interruptor** y el camino anterior de respaldo hasta que las capturas den igual (escena fija,
   recorrido, menús, Pip-Boy, carga, video).
3. **Sin consola, sin ráfagas**: el código avanza en la PC y el CI; la consola mide cuando el usuario la libera.
4. Lo de renut se toma con su licencia y se acredita (uam: zlib para lo propio, MIT `mesa-imported/`, MPL-2.0 los
   parches de SwitchWakerHD; los pases de banjo-nx: MIT).

## Qué esperar

- FPS en el mundo: poco (el freno es el principal). En el Pip-Boy y escenas pesadas de GPU: lo que dé E1 (renut midió
  25–42 % menos de GPU en sus escenas pesadas con sus pases, en shaders de otra forma).
- Imagen: la luz de escena encendida (E2), menos manchas si las había (E1, parches 7–8).
- Tirones: menos compilación en juego (E1 frontend residente, E4 caché precompilada).
- Un hilo de render más liviano (E3–E4), que deja margen cuando el principal baje.
