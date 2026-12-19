# Registro de sincronización con las bases

La rama `switch-rebase` arranca como el árbol entero de **phaseone main** y le injerta encima sólo lo del port
(`switch/inventario.md`). Método y reglas: `switch/reglas.md`.

## Estado del 19/12

La referencia instalada b176 usa phaseone `01e425922`. La serie experimental
b177–b179 usa `c3c8b150c`. Los resultados de consola figuran en
[el plan del hilo principal](PLAN-HILO-PRINCIPAL.md).

## Bases históricas del 15/12

| Base | Remoto | Commit | Fecha | Notas |
|---|---|---|---|---|
| **phaseone** (`phase-1ne/nv-rs`, fork de la comunidad) | `phaseone` | `6f23f73a2` (main) | 15/12/2026 | 74 % de las funciones nativas (35.145 de 47.770, su README); 27 lotes integrados |
| **slaterain** (`slaterain/nv-rs`, upstream) | `upstream` | `f03e427e4` (main) | 12/12/2026 | contenido entero en phaseone main (1.285 adelante, 0 atrás) |

Base anterior del port (`switch-phase`): phaseone `8da4958c0` (14/12), importada de un zip, sin historia común en
git. De ahí hasta `6f23f73a2` entraron 342 commits (716 archivos).

## Cómo sincronizar la próxima vez

1. `git fetch phaseone main` y `git fetch upstream main`.
2. Si slaterain main tiene commits que phaseone main todavía no tiene: anotarlos acá y esperar a que entren a
   phaseone (la base es phaseone; slaterain llega a través de ella), salvo un arreglo que la Switch necesite ya.
3. `git merge phaseone/main` en `switch-rebase` (desde ahora sí hay historia común): **todos los commits**, sin
   elegir. Conflicto: gana la forma de phaseone y se vuelven a poner sólo nuestras líneas.
4. Prueba de cierre: `git diff --name-only phaseone/main HEAD` tiene que dar sólo archivos de
   `switch/inventario.md` (los injertos). Un archivo de la base que difiera sin motivo es un error.
5. Build en el CI, medición en la consola contra la build anterior (ABBA, capturas). Anotar acá la base nueva.

## Prueba de cierre de esta sincronización (16/12)

`git diff --name-only phaseone/main switch-rebase` = **639 archivos, exactamente los injertos** (la lista de
`8da4958c0..switch-phase` menos `crates/d3d9-deko3d`). Ningún archivo de phaseone queda más viejo o falta.
`Cargo.lock` lleva nuestras dependencias de la Switch (el CI lo completa al compilar).

## Ramas sin integrar evaluadas

| Rama | Base | Qué trae | Estado |
|---|---|---|---|
| `perf/full-pipeline-opt` | phaseone | matemática rápida (point3_dot, NiTransform), culling en paralelo, empaquetado de quads, orden de profundidad | **integrada** (bloque 62; neutra en la escena fija) |
| `claude/draw-b1` → `NV_DRAW_KEEP` | slaterain | registros de dibujo guardados y repetidos | no se injerta: es la línea vieja de `NV_DRAW_ITEMS`, que ya está en la base |
| `claude/draw-late` | slaterain | unión tardía del hilo de dibujo con el estado propio de listas y acumuladores | **fusionada** (bloque 63, `NV_DRAW_THREAD_LATE`); camino 1 en pausa |
| `claude/hand-back-off-main` | slaterain | liberaciones del principal en otro hilo | menor (mueve trabajo) |
| `fix-exit-crash-30` | phaseone | esperar la última presentación antes de salir | revisar si aplica a la Switch |

## Revisión 16/12

`git fetch` de las dos bases: sin commits nuevos (slaterain `f03e427e4`, phaseone `6f23f73a2`). La rama de trabajo
es `switch-b63` (bloques 63–69 encima de `switch-rebase`). El usuario espera que las próximas actualizaciones de
nv-rs resuelvan los hilos (hilo de dibujo): al llegar, sincronizar primero y volver a medir el solapamiento.

## Integraciones del 19/12

- b174 (76e05177f) incorpora phaseone/main hasta b92c6f083. CI 50438861471 pasó.
- b175 (switch-b175) incorpora los 66 commits siguientes hasta 01e425922, sin conflictos
  ni exclusiones. Incluye Havok (#38), Core y Gamebryo (#54), el arreglo de equipo
  faltante (#31) y rutinas nativas de archivos y texturas. En AArch64 el contador
  de Havok usa el reloj monotónico de Rust. Se conserva el backend de la Switch.

### Verificación b175

- [Horizon 50479885532](https://github.com/Lau5555/NVRS-NX/actions/runs/50479885532)
  pasó. Se despachó el workflow desde switch-b174 con ref de código
  `45b006d91555f965bbc4c92975130fd34d93427f` y tres trabajos para reutilizar
  la imagen de herramientas. El intento en frío había recibido HTTP 403 de devkitPro.
  ELF y NRO verificados en `~/fnv/nro/b175/`.
- [CI workspace 50480478563](https://github.com/Lau5555/NVRS-NX/actions/runs/50480478563)
  corre en la rama aislada ci/workspace-b175 con base 01e425922 y pruebas
  independientes de timing.rs. No incluye la integración de Horizon. El fallo anterior
  de phase/integracion afectaba main_sdm y nif_image_reader de typed_nimain.

### b176 · 19/12

Se mantiene phaseone 01e425922 y la base b175 45b006d91. El cambio de ejecución
es exclusivo de Horizon. Usar el workflow switch-build desde switch-b174 con
el SHA completo de b176 en ref para reutilizar la caché de la imagen.

[Compilación Horizon de b176](https://github.com/Lau5555/NVRS-NX/actions/runs/50487519951)
en verde con 61178d6d1. La [CI workspace independiente](https://github.com/Lau5555/NVRS-NX/actions/runs/50480478563)
también terminó en verde con la base nativa y las pruebas de contadores de b175.
No compila el código exclusivo de Horizon. Las dos pruebas de concurrencia de
detached.rs pasaron en la PC y se verificó el cierre real en la Switch.

### b177 · 19/12

Integración completa de 01e425922..c3c8b150c sobre 99792616d. Los archivos
que difieren frente a phaseone coinciden con los 1044 de b176. Se resolvieron
dos conflictos en engine-typed. En render/passes.rs se mantuvo el cálculo de
distancia del port y se usaron ensure_depth_map y add_depth_map_pass nativos
también al final de render_passes. En shader/mod.rs se conservaron setup_cache,
reloads y shader_data. El host mantiene la recuperación de hilos del bloque 176.

El [PR #43 de NiStream](https://github.com/phase-1ne/nv-rs/pull/43)
(2969faec4) seguía abierto con conflictos el 19/12 y quedó fuera de b177.
[El mantenedor asumió los arreglos](https://github.com/phase-1ne/nv-rs/pull/43#issuecomment-7870844352).
Al revisar su integración futura, comprobar que load_stream vuelve a leer
m_uiLoad tras la llamada virtual. La prueba con tamaños [4, 4] no distingue
los índices. También queda comprobar que la prueba de load_header alcanza
la conversión de 10.0.1.2 a 10.0.1.1.

[CI Horizon](https://github.com/Lau5555/NVRS-NX/actions/runs/50510728316)
compiló 1a8dc795c con tres trabajos. SHA-256 de nvswitch-b.nro
f94d91c44ba0963d08dd584f5608b6acc8eea5cc6d9fe926cb9ad4056291dec5.
Conservar b177-native como experimento por la regresión medida en consola.
El [workspace de upstream](https://github.com/phase-1ne/nv-rs/actions/runs/50492189494/job/155797201970)
terminó con error durante Havok sin identificar un test fallido. La repetición
independiente en el fork quedó pendiente por bloqueo del envío de la rama de CI.
