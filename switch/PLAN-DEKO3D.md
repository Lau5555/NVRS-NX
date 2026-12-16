# Plan: render de nv-rs directo sobre deko3d (sin Direct3D 9 ni wgpu en la Switch)

Estado: propuesto el 16/12. **En espera** (16/12, tarde): el usuario eligió priorizar el hilo principal (lo
único que hoy sube FPS); este plan aliviana el hilo de render, que no es el freno. Fase 0 hecha: phaseone
(`6f23f73a2`, 15/12) y slaterain (`f03e427e4`, 12/12) ya están enteros en la rama y ninguno empezó un backend
propio. `crates/d3d9-deko3d` quedó sólo en la rama vieja `switch-phase` (no se injertó en el rebase).
Meta del proyecto: 30 FPS sin overclock. Este plan no llega solo a 30: le saca a la Switch las capas
que no hacen falta y abre optimizaciones que sólo da deko3d. El cuello sigue siendo el hilo principal.

## Dónde estamos

```text
HOY (B, NV_NATIVE_DRAW=1)
juego traducido (engine-gamebryo, engine-bs)              hilo principal
  ├─ dibujo nativo (engine-core/native_draw) ──► Cmd::Packets ─┐
  └─ API D3D9 emulada (engine-platform/d3d9device) ──► Cmd ────┤   (recursos, presentación, resto)
                                                               ▼
d3d9-stream (cola) ─► d3d9-wgpu (device.rs 15k, shaders → WGSL)    hilo de render
                   ─► API wgpu ─► wgpu-dk (WGSL → GLSL, deko3d) ─► GPU

META
juego traducido ─► dibujo nativo (todas las pasadas + recursos + presentación) ─► Cmd::Packets
                ─► d3d9-stream ─► backend deko3d directo (d3d9-deko3d) ─► GPU
```

- Upstream ya tiene su plan "dx9-removal" (etapas 0–6). Las secciones nativas cubren **todas las
  pasadas** (`native_draw::Pass`: Half, ShadowMaps, Water, FirstPerson, Scene, ImageSpace, Menu,
  Interface, Movie). Quedan los recursos (etapa 4, PR 4.1–4.4 con interruptores), la presentación
  (5) y el borrado del lado D3D9 (6).
- Lo propio del port es sólo `wgpu-dk`. `d3d9-deko3d` tiene las etapas 2 (contador) y 3.1 (pantalla
  de color); la 3, el dibujo real, nunca se hizo.
- Medido: la emulación de D3D9 pesaba 10–15 % del hilo principal (9,6 → 10,9 FPS con el dibujo
  nativo). El hilo de render (d3d9-wgpu + wgpu-dk) está ocupado 9–14 ms por frame y no es el freno hoy.

## Principios

1. **No tocar el núcleo de upstream** (engine-gamebryo, engine-bs, native_draw): seguir sus etapas y
   traer sus PR. Todo lo de la Switch vive en crates propios (`d3d9-deko3d`) o detrás de `cfg(horizon)`.
2. **Un paso por bloque**, con interruptor de entorno, capturas y FPS en cada medición. Comparación
   contra el camino actual con la misma partida.
3. **Reusar antes que reescribir**: el conversor de shaders (`d3d9-wgpu/src/sm`), los formatos
   (`format.rs`), la traducción de estados de los paquetes (`device/packet.rs`, `device/native.rs`)
   y la caché de shaders de `wgpu-dk` se adaptan, no se rehacen.

## Fases

### Fase 0 — requisitos y línea base (1–2 bloques)
- **Antes de empezar (pedido del usuario, 16/12):** revisar el estado del fork phaseone (`phase-1ne/nv-rs`) y
  de slaterain. Qué etapas de "dx9-removal" ya entraron (recursos nativos 4.x, presentación 5, borrado del lado
  D3D9 6), qué ramas de dibujo o backend nuevas hay y si alguien empezó un backend propio. Sincronizar antes
  (todos los commits) y ajustar las fases de este plan a lo que ya hicieron.
- Terminar el 59 y `NV_DRAW_KEEP`.
- Perfil de la escena fija con el mejor entorno: el reparto del hilo principal (juego / armado del
  dibujo / emulación D3D9 / grabación) y del hilo de render (d3d9-wgpu / wgpu-dk / deko3d).
- `NV_NATIVE_DRAW_STATS=1`: qué comandos D3D9 siguen llegando por frame y de dónde.
- **Puerta:** números de base y la lista exacta de lo que todavía va por D3D9.

### Fase 1 — todo nativo en el hilo principal, con el backend de hoy (2–4 bloques)
- Encender lo de upstream que ya existe: recursos nativos (PR 4.1–4.4, `NV_NATIVE_TEXTURES` y
  compañía) y medir uno por uno.
- Si upstream no terminó la etapa 4 o la 5, adaptar lo justo para Horizon. Si se puede, mandarlo
  como PR a upstream.
- **Puerta:** 0 comandos D3D9 por frame en el mundo, imagen igual en las capturas y FPS ≥ base.
- Ganancia esperada: la parte de D3D9 que queda en el principal, unos pocos %.

### Fase 2 — backend deko3d directo para los paquetes (el grueso, 6–10 bloques)
`d3d9-deko3d` etapa 3: consume `Cmd::Packets` (`d3d9_stream::native::entries`) y dibuja con deko3d,
sin wgpu.
- 2a. **Recursos y presentación**: texturas, buffers, shaders, declaraciones, destinos de render y
  swapchain, sobre la memoria y la presentación que ya resuelve `wgpu-dk` (`memoria.rs`, `dk.rs`).
- 2b. **Estado y dibujo**: la entrada de cada paquete (`RenderStates`, `StageStates`, `Textures`,
  `Shader`, `Constants`, `Draw*`, `Target`, `Clear`, `StretchRect`, `QueryIssue`) a estado de deko3d
  (`DkCmdBuf`), con la traducción de `device/packet.rs`.
- 2c. **Shaders**: SM3 del juego → (conversor de d3d9-wgpu) → GLSL → DKSH, con la caché de la SD.
  Si se puede, generar el GLSL directo sin pasar por WGSL, lo que abre la lectura de profundidad
  que hoy bloquea naga (la luz de escena).
- Convivencia: `NV_D3D9_DEKO3D=1` elige el backend nuevo; el actual queda de respaldo hasta la fase 4.
- **Puerta:** las capturas iguales en la escena fija, menús, Pip-Boy, carga y video. Hilo de render
  por debajo del actual.
- Ganancia esperada: hilo de render más liviano (sin wgpu ni el modelo D3D9 del lado del render) y
  menos latencia. Al principal le da poco directamente.

### Fase 3 — lo que sólo da deko3d (3–6 bloques)
- **Listas de comandos guardadas**: los registros que `NV_DRAW_KEEP` repite pasan a listas de deko3d
  grabadas una vez y reenviadas (`DkCmdList`) mientras no cambian. Ahorra en los dos hilos.
- Buffers de constantes persistentes en memoria compartida CPU/GPU, sin copias por dibujo.
- Descriptores de texturas y samplers fijos por recurso, no armados en cada dibujo.
- Shaders precompilados en la SD (lista de pipelines del juego), sin compilar en el primer uso: se
  van los tirones de 400 ms.
- **Puerta:** FPS y peores frames contra la fase 2, con capturas.

### Fase 4 — limpieza (1–2 bloques)
- Sacar `d3d9-wgpu` y `wgpu-dk` del NRO de la Switch (siguen en el repo para la PC y upstream).
- Archivar el código de respaldo y documentar en `AGENTS.md`.

## Riesgos

- **Deriva de upstream**: la etapa 4/5 de upstream puede cambiar el formato de los paquetes. Por eso
  la fase 2 consume `d3d9_stream::native` tal cual y se adapta con cada base nueva.
- **Corrección**: d3d9-wgpu tiene años de casos raros (formatos, estados, consultas). Los paquetes
  de upstream ya traen tests (`d3d9-wgpu/tests/packets`): correrlos contra el backend nuevo en la PC
  con un modo nulo/contador antes de ir a la consola.
- **Tiempo**: 13–24 bloques en total. La fase 2 es la más larga.
- **Ganancia**: el principal baja poco por este plan (la emulación D3D9 ya se fue casi toda con el
  dibujo nativo). Lo grande para los 30 FPS sigue siendo sacar trabajo del principal
  (`NV_DRAW_KEEP`, hilo de dibujo con unión tardía, `draw-late` de upstream). La fase 3 es donde los
  dos caminos se juntan.
