# Plan: después de que phaseone termine el port a Rust (16/12)

> **Documento histórico.** El estado vigente está en [relevo/README.md](relevo/README.md).

Supuesto: el fork de phaseone (`phaseone`, `phase-1ne/nv-rs`) termina de pasar **todas** las funciones del juego
a Rust (sin emulación). Este documento dice qué hacer a partir de ahí. Meta sin cambios: **30 FPS estables sin
OC** (ver `PLAN-HILO-PRINCIPAL.md`). Las cifras de ms son estimaciones a partir del perfil del 62
(`~/fnv/medidas/lineas62b`) y de la sesión 6b, no mediciones.

## De dónde se parte (sesión 6b, 16/12, método de renut)

- **Quieto (b86):** 10,9 FPS, ~92 ms por frame, ~940 dibujos. Base 66, 78f y 86 dan lo mismo (ABBA): los
  bloques 70–86 no se notan.
- **Andando (`NVSW_RECORRIDO`, primera persona):** 12,7 / 13,0 FPS, ~77 ms, ~650 dibujos. Prioridades
  `nv-render`/`nv-wgpu-submit` en 2c: 13,0 (sin efecto; quieto tampoco con 2b ni 2c).
- **Perfil del hilo principal:** ninguna función pasa el 1,4 %. Reparto aproximado:

| Qué | % | ms por frame (quieto) |
|---|---|---|
| Armar cada dibujo (estados, texturas, constantes) | ~25 | ~22 |
| Lógica ya nativa | ~18 | ~17 |
| Maquinaria de emulación (`call`/`vcall`, `Store::load`, memoria) | ~14 | ~13 |
| Esperas (`svc*`: render, audio) | ~8 | ~7 |
| Culling, física, audio, menús, otros | ~10 | ~9 |
| Resto, en miles de funciones chicas | ~25 | ~24 |

- Para 30 FPS hay que bajar a 33 ms: **2,3–2,8 veces menos**. Ni sacando el armado de dibujos y media emulación
  se llega (~64 ms, ~15–16 FPS): **los 30 FPS sólo salen repartiendo el trabajo entre los 3 núcleos.**

## Qué cambia con el port completo (y qué no)

- **Cambia:** se va la maquinaria de emulación (~13 ms) y el compilador puede optimizar de punta a punta
  (inlining, LTO, PGO). Estimado: quieto de ~92 a ~70–75 ms (13–14 FPS).
- **No cambia:** sigue en un solo núcleo y armar ~940 dibujos cuesta lo mismo. El port no hace al juego más
  rápido por sí solo: lo hace **optimizable**.

## Pasos, en orden

1. **Rebasar el backend de la Switch sobre su versión** (guía de rebase de renut,
   `docs/rebasing-a-port-prompt.md`). Se queda: `nvswitch`, `wgpu-dk`/deko3d, el arreglo del uam (bloque 86,
   sin `thread_local`), el mando y los scripts de medición. Se tiran los parches del motor que ese port ya
   resuelva (muchos bloques nuestros quedan obsoletos).
2. **Medir la base nueva** (ABBA, calentamiento, sin capturas a mitad) y sacar un perfil nuevo del principal:
   sin emulación aparece el costo real del juego.
3. **Datos nativos.** Si el port mantiene el formato de memoria del juego original (punteros de 32 bits,
   desplazamientos fijos: los `Store::load` que encabezan el perfil), pasar a structs de Rust: mejor caché y sin
   traducir cada lectura.
4. **Repartir entre los 3 núcleos (el paso que lleva a 30).** Guía: el reparto de hilos de la versión de Xbox 360
   (3 núcleos, como los libres de la Switch; ver `fnv_decomp`).
   - Principal: lógica, IA, scripts.
   - Dibujo: culling y armado de dibujos (~25 ms hoy). Es el camino 1, ahora sin estado compartido escondido
     (la causa probable del parpadeo).
   - Tercer núcleo: física (Havok), animación/skinning, audio.
   - Objetivo: el principal en ~35–40 ms y lo demás en paralelo; los últimos ms salen del paso 5.
5. **Sacar la capa D3D9: dibujar directo en deko3d.** Hoy cada dibujo pasa por D3D9 → `d3d9-wgpu` → `wgpu-dk`
   → deko3d. Con el renderer en Rust: estados y shaders precompilados en la build (DKSH, sin compilar en la
   consola ni caché que calentar) y agrupado de dibujos repetidos (instancing). Costo por dibujo de ~25–35 µs a
   pocos µs.
6. **Ajustes propios de la Switch:**
   - NEON para matrices, skinning y culling (`compose_registers`, `inverse_4x4` están en el perfil).
   - Texturas preconvertidas offline al formato nativo de la GPU (sin DXT ni conversión en la consola; cargas
     más rápidas).
   - LTO + PGO con un perfil de juego real (avisar al usuario antes de la release).
   - Resolución dinámica en portátil para cuando mande la GPU.
7. **GPU:** desenfoque del Pip-Boy (`fs255346e1`, ~60 ms por frame) y luz de escena, que pasan a ser el cuello
   cuando la CPU esté resuelta.

## Mientras phaseone no termina

Lo que más sirve es lo que sobrevive al cambio:

1. **Herramientas de medición (fase 0).** Desde el bloque 77 `perf.txt` queda abierto y por FTP no se lee en
   vivo: el modo Pip-Boy de `medir.sh` (y `PERFIL=1`) no separan tramos. Arreglo: segundos desde el arranque en
   cada línea de `perf.txt` y separar después de la corrida. Además, confirmar qué botón abre el Pip-Boy con el
   mapeo actual y fijar un recorrido de referencia nuevo (el de hoy va en primera persona).
2. **Reparto de hilos con `fnv_decomp`:** preparar el paso 4 (qué corre en cada hilo en la 360 y qué datos
   comparten).
3. **deko3d directo:** avanzar el paso 5 del lado del backend.

Las reescrituras del motor actual (paso A del plan del hilo principal, micro-bloques) quedan en segundo plano:
se perderían con el port. Seguir el progreso de phaseone (main y PRs) cada tanto sin portar PRs a medio hacer.
