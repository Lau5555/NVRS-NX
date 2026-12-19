# Registro de sincronización con las bases

## Integración experimental b174 · Codex · 19/12/2026

Codex integró 126 commits de `phaseone/main` hasta `b92c6f083` sobre b173
en `76e05177f`. Rama local `local/switch-phase-b174` en `~/fnv/repos/nv-switch-b174`,
remota `switch-b174`. Sin PR abiertos adicionales. La
[build b174](https://github.com/Lau5555/NVRS-NX/actions/runs/50438861471) pasó.
Codex verificó el ELF y NRO con SHA256SUMS en `~/fnv/nro/b174/`. No se instaló.
El merge no cambió `vorbisfile.rs` ni `real_threads.rs`.

En la rama independiente `phase/integracion`, Codex aplicó el ajuste de upstream
`d29cbafca` como `6edfdaa79` para limitar a dos trabajos la compilación de pruebas
en Windows. [CI](https://github.com/Lau5555/NVRS-NX/actions/runs/50434961519)
volvió a fallar en workspace. Falta revisar la causa de esta ejecución.
[Other systems](https://github.com/Lau5555/NVRS-NX/actions/runs/50434961524) pasó.

La rama `switch-rebase` arranca como el árbol entero de **phaseone main** y le injerta encima sólo lo del port
(`switch/inventario.md`). Método y reglas: `switch/reglas.md`.

## Bases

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
