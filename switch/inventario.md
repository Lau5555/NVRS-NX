# Inventario del rebase sobre phaseone main (16/12)

> **Documento histórico.** El estado vigente está en [relevo/README.md](relevo/README.md).

Para las modificaciones posteriores al rebase, ver [cambios de Codex b175–b198](CAMBIOS-CODEX.md).

## Actualización del 21/12

- b206/b207 agregan `crates/nvswitch/src/ruta.rs` y `switch/scripts/rutas/`.
- b205 agrega `quiet_target` en `crates/engine-typed/src/shader/state.rs`.
- b204 agrega `State::plain` y `settle` en `crates/engine-core/src/typed/mod.rs`.
- b203 agrega `Space::window` en `crates/engine-core/src/mem.rs` (Horizon).
- b202 agrega `PACKETS` en `crates/engine-core/src/draw_thread.rs`, usado por
  `draw_items.rs`, `draw/capture.rs`, `draw/detach.rs` y `host/draw_thread.rs`,
  y `x87_matrix3_product_store32` en `crates/engine-core/src/x87.rs`.
- b201 agrega `before_main_frame` en `crates/engine-platform/src/xinput.rs`,
  llamado por `nvhost` a través de `crates/host/src/player_move.rs`, y las
  medidas `jug_*` en `crates/d3d9-wgpu/src/pad_timing.rs`.
- b200 cambia `crates/wgpu-dk/src/shader_cache.rs`: hilo `nv-shader-sd`
  para escribir la caché y clave previa con `shaders::TRADUCCION`.
- b199 agrega `crates/wgpu-dk/src/desglose.rs` y pasa el desglose por
  `pipelines.rs`, `shader_cache.rs` y `shaders.rs`. Toma un turno de UAM
  en Rust antes del candado de `dkp_uam.cpp`. Sólo mide.
- b198 usa `engine-platform/src/d3d9device/constant_span.rs` en la ruta
  directa de constantes con `NVSW_CONST_SPAN=check` u `on`. El host expone
  el diagnóstico al latido de nvhost. No modifica la planificación de hilos.
- b197 incorpora Phase `bf261ed7d`. En `engine-typed/src` se adaptan las
  transformaciones en registros de `dispatch/math.rs`, la creación de
  texturas de `render/stage.rs` y la consulta del sol de `setup/pass.rs`.
- b195 conserva los ajustes del panel y separa la carga de preferencias.
- b196 conecta nvhost y el panel con wgpu-dk/src/overlay.rs y native/overlay.h.
  Ver [integración con SaltyNX](RENUT-Y-OVERLAYS.md).

- b192 enlaza los contadores de Phase mediante `crates/host/src/lib.rs`
  y registra modo y cobertura en `crates/nvswitch/src/bin/nvhost.rs`.
- b193 integra #43 sin cambios locales a NiStream. Ver [sincronización](upstream-sync.md).
- b194 integra todos los commits de phaseone/main hasta `7ce9e2e63`, incluido
  #104 y sus funciones nativas para pathing, terreno distante, main e interfaz.
  La base también incorpora la ruta XControls que conviene revisar al medir
  el retraso del mando. Un conflicto en `engine-typed/src/render/passes.rs`
  se resolvió usando Phase; desaparecen el fast path local previo y su test.
  Sin afirmación de mejora hasta medirlo en la Switch.
- Freebuff usa `scripts/perf/medir-swkit.sh` y `scripts/perf/abba_swkit.py`
  para las pruebas con nx-autodev. Ver [procedimiento](FREEBUFF.md).

## Inventario histórico del 16/12

Cada injerto es un commit de `switch-rebase` (un diff de `8da4958c0..switch-phase` aplicado con tres vías; todos
entraron limpios). Lo que no está acá viene de phaseone sin cambios.

## Injertado

| # | Qué | Rutas | Por qué |
|---|---|---|---|
| 1 | Target de Horizon, CI, libc y raw-window-handle de terceros | `aarch64-nintendo-horizon.json`, `.cargo/`, `.github/`, `third_party/` | compilar para la Switch; phaseone no tiene forma propia |
| 2 | Backend de la Switch y workspace | `crates/nvswitch`, `crates/wgpu-dk`, `crates/d3d9-wgpu` (límite de FPS, ventana de Horizon, tiempos de GPU), `Cargo.toml` (miembros, `raw-window-handle` parcheado, `opt-level="s"` del bloque 37), `Cargo.lock` | el binario `nvhost` y el dibujo sobre deko3d |
| 3 | Plataforma de Horizon | `crates/engine-platform` (archivos, audio, mando, ventana, d3d9real), `crates/host`, `crates/ds-mix` (audout), `crates/qos`, `crates/nvse`, `crates/jip`, `crates/johnnyguitar`, `engine-core` (hilos del host, memoria, motor, diagnósticos) | correr en Horizon |
| 4 | Optimizaciones medidas del motor | `engine-typed` (caché de armado `setup_cache`, etapas de render, matemática, culling, lotes y tareas de shaders), `engine-bs`, `engine-fallout-cell/forms/interface` | cada una con su medición en `AGENTS.md` (bloques 19–37) |
| 5 | Hilo de dibujo, bloques 42–59, **apagado por defecto** | `engine-core` (`draw_thread.rs`, `real_threads.rs`, `native_draw.rs`), `engine-typed` (`main`, `setup`, `draw/cut.rs`), `engine-fallout-misc` | fase B; todo detrás de `NV_DRAW_THREAD` y `NVSW_*` |
| 6 | Carpeta `switch/` | bitácora, planes, scripts, perfiles, config | herramientas y registro del port |

## Lo que la base ya tiene en otra forma

Nada de lo injertado tiene forma propia en phaseone: es la Switch o mediciones nuestras. A revisar en cada sync:
si phaseone hace nativa una función que nuestro injerto 4 optimizó a mano, gana la forma de phaseone y se mide.

## Queda atrás

| Qué | Por qué |
|---|---|
| `crates/d3d9-deko3d` | sin uso (nvswitch no depende de él; etapas 2 y 3.1). Archivado en la rama `archivo/d3d9-deko3d` para `PLAN-DEKO3D.md` |
| Historia de `switch-phase` | la rama queda como referencia, sin cambios |

## Revisión b185 · 20/12/2026

Se retiró la caché experimental de matrices de b17. NV_SETUP_CACHE deja de
tener efecto en esta rama. En b17 no se observó mejora con SETUP_CACHE y
SORT_DRAWS juntos. No se atribuye una ganancia a retirar la caché. Con la
caché desactivada el injerto igualmente leía la matriz antes de establecer
world-view. Ahora se respetan la llamada y la lectura posterior de phaseone.
En shader/accumulator.rs y shader/mod.rs se recuperó el contenido de
26ce70f62. En shader/geometry.rs sólo se mantienen los tiempos de diagnóstico.
Se retiró el informe de esa caché en batch.rs, sin alterar NV_SETUP_TIME.

Se conservan las lecturas del paquete en draw/own.rs y la sincronización
en main/unit.rs y shader/tasks.rs. Los nuevos trabajadores del PR #84 no
sustituyen la captura de datos del port ni la unión del hilo de dibujo.
Siguen siendo necesarios el backend wgpu-dk, el host de Horizon, el control
del mando, las adaptaciones de memoria y la recuperación de hilos de b176.
