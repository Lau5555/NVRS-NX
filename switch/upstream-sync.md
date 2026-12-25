# Registro de sincronización con las bases

La rama `switch-rebase` arranca como el árbol entero de **phaseone main** y le injerta encima sólo lo del port
(`switch/inventario.md`). Método y reglas: `switch/reglas.md`.

## Estado del 20/12

La referencia instalada b176 usa phaseone `01e425922`. La serie experimental
b177–b182 usa `c3c8b150c`. b182 incorpora además el PR #70 en una rama
experimental. b183 suma main hasta `f1284d87b`. b184 incorpora los PR hasta
`26ce70f62`. b185 conserva esa base y retira NV_SETUP_CACHE.
Ver [cambios de Codex](CAMBIOS-CODEX.md). Los resultados de consola figuran en
[el plan del hilo principal](PLAN-HILO-PRINCIPAL.md).

## Revisión antes de integrar (regla del 22/12)

`git merge --no-commit` en una rama nueva y, antes del commit:

1. **Código nuestro tapado.** Una función que cambiamos en `crates/engine-*/src/units/` deja de correr cuando
   Phase la trae nativa en `engine-typed`, sin conflicto de git. Por cada archivo de `units/` del inventario,
   buscar su dirección y sus constantes en `engine-typed` y repetir ahí el cambio.
2. **Símbolos movidos** que usa nuestro código (git no los marca).
3. **Uniones del hilo de dibujo**: todo `draw_thread::finish_at` de una traducción tiene que estar en su nativa.
4. **Costo**: cruzar las funciones tocadas con el último perfil del hilo principal.
5. Arreglos del `.ini`, direcciones interceptadas (`overridable.tsv`), dependencias y tamaño del NRO.

## b209 — Phase `bf261ed7d` → `06c427623` (22/12)

284 commits, 2.871 archivos; +577.000 líneas, de ellas unas 127.000 de pruebas. 3.075 direcciones nativas nuevas.

| Punto | Resultado |
|---|---|
| Conflictos | 1, `mem.rs`: un contador sólo de pruebas. Quedan las dos partes |
| Símbolos | `approx_equal` pasó a `typed::shared`; adaptado en `topic_order::buscar_lugar` (bloque 107) |
| Tapado, ya antes | Tabla de textos (`009ff970`, bloque 82): nativa en `dispatch/tile_graph.rs` desde `ad1128971`, en nuestras builds desde b194, con las letras de Xbox. Letras de la Switch repuestas |
| Tapado, nuevo | Aviso de acción del HUD (bloque 83): nativo en `interface/hud_main_menu.rs`. Repuesto |
| Hilo de dibujo | Ninguna unión perdida |
| Costo | Las funciones tocadas suman 1,9 ms propios de los 75,8 ms de b207; las traducciones, 1,2 ms. No se espera un cambio grande de FPS |
| Redondeo | Phase redondea cada paso como el exe. En la culling y las cajas (~0,6 ms) puede costar algo |
| Cierre al cambiar de zona | Phase corrige una cuenta de referencias sin protección entre hilos (`182cd13fd`, datos de celda 3D y Havok). Puede tener relación con nuestro `_purecall`; sin comprobar |
| Dependencias | Sin cambios |

`engine-core`: 351 pruebas pasan y fallan las mismas 2 de `typed` que en b208.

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

- [Horizon 50479885532](https://github.com/Lau5555/NewVegas-nx/actions/runs/50479885532)
  pasó. Se despachó el workflow desde switch-b174 con ref de código
  `45b006d91555f965bbc4c92975130fd34d93427f` y tres trabajos para reutilizar
  la imagen de herramientas. El intento en frío había recibido HTTP 403 de devkitPro.
  ELF y NRO verificados en `~/fnv/nro/b175/`.
- [CI workspace 50480478563](https://github.com/Lau5555/NewVegas-nx/actions/runs/50480478563)
  corre en la rama aislada ci/workspace-b175 con base 01e425922 y pruebas
  independientes de timing.rs. No incluye la integración de Horizon. El fallo anterior
  de phase/integracion afectaba main_sdm y nif_image_reader de typed_nimain.

### b176 · 19/12

Se mantiene phaseone 01e425922 y la base b175 45b006d91. El cambio de ejecución
es exclusivo de Horizon. Usar el workflow switch-build desde switch-b174 con
el SHA completo de b176 en ref para reutilizar la caché de la imagen.

[Compilación Horizon de b176](https://github.com/Lau5555/NewVegas-nx/actions/runs/50487519951)
en verde con 61178d6d1. La [CI workspace independiente](https://github.com/Lau5555/NewVegas-nx/actions/runs/50480478563)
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

[CI Horizon](https://github.com/Lau5555/NewVegas-nx/actions/runs/50510728316)
compiló 1a8dc795c con tres trabajos. SHA-256 de nvswitch-b.nro
f94d91c44ba0963d08dd584f5608b6acc8eea5cc6d9fe926cb9ad4056291dec5.
Conservar b177-native como experimento por la regresión medida en consola.
El [workspace de upstream](https://github.com/phase-1ne/nv-rs/actions/runs/50492189494/job/155797201970)
terminó con error durante Havok sin identificar un test fallido. La repetición
independiente en el fork quedó pendiente por bloqueo del envío de la rama de CI.

### b182 · 19/12 · revisión de phaseone

main sigue en c3c8b150c, ya integrado completo desde b177. Se incorpora
en la rama experimental b182-native el [PR #70](https://github.com/phase-1ne/nv-rs/pull/70)
abierto, SHA b18303074a065910fbb02385108f6b5e8e1b2e58 sobre 01e425922.
Sus 13 commits entraron sin conflictos. Los 31 archivos afectados coinciden
con el PR. Corrige precisión x87, interpolación, contactos, apoyo de los pies
y los indicadores de movimiento. Incluye pruebas de Havok. Pasaron el
[workspace del PR](https://github.com/phase-1ne/nv-rs/actions/runs/50494605353/job/155804776474)
y las cuatro partes de pruebas del motor. El trabajo adicional de Ubuntu
figura cancelado. Al sincronizar main revisar si se integró con otro SHA.

- [#56](https://github.com/phase-1ne/nv-rs/pull/56) tiene conflictos y
  correcciones solicitadas en la revisión de a62bbee98. No incorporar aún.
- [#69](https://github.com/phase-1ne/nv-rs/pull/69) (62353f845) trae 843
  conversiones Havok. El workspace y las cuatro partes de motor fallaron.
- Los PR encadenados #64, #66, #67 y #68 añaden colas, tareas, archivos y
  plataforma a la base de #63. Falló el workspace de cada uno. Esperar
  correcciones antes de cambiar carga, caché y trabajadores en Horizon.
- #43 continúa en 2969faec4. #65 se cerró sin fusión como PR.

Comprobaciones adicionales del 19/12. Git confirma que las puntas de #58
a #63 son ancestros del port. El [PR #21](https://github.com/phase-1ne/nv-rs/pull/21)
continúa en borrador en 97d222ec5, con conflictos. Mantener la decisión del 16/12.
El [workspace de #69](https://github.com/phase-1ne/nv-rs/actions/runs/50520318418/job/155884180739)
registró ocho fallos de comprobación de typed_call! en tres conjuntos de
pruebas de Havok. El [workspace de #68](https://github.com/phase-1ne/nv-rs/actions/runs/50457292279/job/155692007855)
perdió comunicación con el runner. Esa interrupción no identifica un fallo
del código.

[CI del port](https://github.com/Lau5555/NewVegas-nx/actions/runs/50548806099)
compiló fc51b2fd378395cfee47593630037195db9e2d4c. NRO y ELF verificados
contra SHA256SUMS en la PC. NRO SHA-256
`7ecb44038761af37a62b1f4b1e20c4342e082fda7c66a9a9b062f562af175ec9`.
El ELF conserva __syscall_thread_detach. El workspace verde corresponde
al PR original. La rama integrada pasó la compilación de Horizon.

### b183 · 20/12 · main de phaseone

Base b182 con el PR #70. Integración completa hasta f1284d87b, dos commits
sin conflictos. #71 actualiza el progreso y f1284d87b conserva la caché
activa de FaceGen de cada hilo cuando otros hilos crean motores.

### b184 · 20/12 · cadena experimental hasta #92

Sobre b183, 101 commits de 93d41548d a 26ce70f62, incluidos #64, #66–68
y #72–92. Se ensaya la cadena completa por indicación del usuario.
Los PR siguen abiertos. No incluye #21, #43, #56 ni #69.
Con main limpio hay cinco rutas en conflicto y con Switch otras dos.
En main/unit se mantiene finish_at antes de deferred::trim nativo.
En shader/mod conviven setup_cache y los módulos nuevos. En debug_text
se conserva x87_quiet antes del despacho nativo y ambas pruebas de texto
flotante. En ragdoll_motion se retiran dos constantes ya sin usos. En
menu_tiles se compara la llamada por dirección a 00a01000. En typed_shader
se agregan los módulos de pruebas de las dos ramas.

### b185 · 20/12 · limpieza del port

Se mantiene la base de b184. Ver [inventario](inventario.md) para el retiro
de la caché de b17. Compilaciones de Horizon con tres trabajos, en serie.
Los NRO y ELF se comprobaron contra los SHA-256 de cada artefacto.

| Bloque | Commit | CI | SHA-256 del NRO |
|---|---|---|---|
| b183 | `c2a6f7982` | 50582385804 | `d42e6a8e5edde24521b9b769ea25dbc17667a73f85bcc2b54473fa8501e3fc73` |
| b184 | `30f2fc987` | 50584288404 | `9cda6059ff013544807ee0fcd96b170cbf595c049316bb8f6eac50fcf9516ad8` |
| b185 | `10af2aa64` | 50586877128 | `0261b36b596592ab30e4a8340ba0640b02df2a7474ebee12dbef5801e948bc15` |

### b187 · 20/12 · main de Phase hasta `5460d5371`

139 commits que faltaban en b185. El historial ya incluye el #70 y la
cadena hasta #100. Se integró main completo. Las pruebas typed_shader y
typed_dispatch/debug_text quedan idénticas a main, que ya cubre attach_text.
Se mantienen los puntos de sincronización de Horizon al despachar las
nuevas llamadas nativas a grupos de pasadas, texturas y lotes.
El #43 (`2969faec`) y el borrador #21 (`97d222ec`) siguen fuera de main.
Slaterain permanece en `f03e427e4`. El diagnóstico b186 usó el NRO b185.
Por indicación del usuario se posterga optimizar las sombras solares y
se compara el juego base sin ellas, sólo durante las pruebas.

[CI Horizon b187](https://github.com/Lau5555/NewVegas-nx/actions/runs/50620479352)
aprobada en `edced2b79`. SHA-256 del NRO
`130fa4bf18bf9a9e9673881c3b36cfa2e89fcb11211bb132104c7ab95c00fcfc`.
Se verificaron los dos artefactos y el símbolo de limpieza de hilos.

### Revisión de cierre del 20/12

La [CI de Phase](https://github.com/phase-1ne/nv-rs/actions/runs/50618706947)
pasó en 5460d5371. El código de #93–100 está en el historial de main aunque
los PR aparecían abiertos. #43 y #56 seguían en conflicto.

El [PR #101](https://github.com/phase-1ne/nv-rs/pull/101) de Havok apareció
durante las pruebas. Se revisó aparte en `d6f2cad61`, 25 commits y 197
archivos. Incluye correcciones de redondeo, contactos y el paso de la
palabra completa de flags en la eliminación de colisiones con phantoms.
Pasaron los cuatro grupos de pruebas de engine. El [trabajo de Ubuntu](https://github.com/phase-1ne/nv-rs/actions/runs/50622475707/job/156202992796)
recibió señal de apagado del runner y salió con 143. No demuestra un fallo
del motor. No se incluyó en b187 ni en b188. Revisar al sincronizar main.

[CI b188](https://github.com/Lau5555/NewVegas-nx/actions/runs/50623602543)
aprobada en `d1433665b`. SHA-256 del NRO
`d7047a8dae3f1cbfa074286413071f306582b5988673ff62dc225f1988d7e9aa`.
El ensayo de direcciones queda en la rama experimental. Se retoma b187.

### b189–b190 · 20/12 · preparación de dibujo

Ambas usan Phase 5460d5371. [b189](https://github.com/Lau5555/NewVegas-nx/actions/runs/50633516395)
`0bd1e1a18` añade contadores de reutilización a NV_SETUP_TIME. Dos pruebas
aisladas pasaron. Se verificó el NRO de la ruta B en la SD, SHA-256
`d6cf82e2326b730bdd56c0fee30acb8c09646d6c22f290aa47bc95336471205c`.
[b190](https://github.com/Lau5555/NewVegas-nx/actions/runs/50658498086/attempts/2)
`8aae8ed89` compara registros float antes de construir paquetes pequeños.
Pasaron las 82 pruebas de d3d9-stream en PC con --release e incluyendo
las dos de rendimiento. Ver [método y límites](PLAN-HILO-PRINCIPAL.md).

### b191 · 20/12 · integración de Phase 6436b89ff

GPT Astra integró en [b191](https://github.com/Lau5555/NewVegas-nx/actions/runs/50670829552)
(`2cbaa11c1`) los 28 commits de 5460d5371..6436b89ff, incluido el
[PR #101](https://github.com/phase-1ne/nv-rs/pull/101) en cbd078dff.
f41c1e4f0 corrige el orden de lectura de datos del jacobiano y de los
callbacks y amplía las pruebas de colisiones. 6436b89ff conserva los
ticks enteros de 64 bits hasta la división x87 de hkStopwatch y completa
la prueba de impacto. Los 198 archivos afectados quedaron idénticos a
Phase en engine-havok, engine-typed/src/havok y engine/tests.
No se presupone una ganancia de FPS. Verificar colisiones, pendientes y
animaciones en hardware por separado del ensayo del grabador de b190.

#### Artefactos verificados por GPT Astra · 20/12/2026

SHA-256 de `nvswitch-b.nro` en la PC, antes de las pruebas de consola.

| Carpeta | SHA-256 |
|---|---|
| `~/fnv/nro/b190/` | `efade645062c05d2f39a9e253e8d6812dc3861b85432e8d16bfa0d63e4e6f554` |
| `~/fnv/nro/b191/` | `266f79d8a43c4f171978b17a9d65a1af38fbc8e214de15a500932930426e0c6b` |

### b192 y b193 · 20/12/2026 · GPT Astra

- b192 (`3a8abfdea`) registra el modo y los contadores existentes de
  culling en Horizon sobre `6436b89ff`. No afecta la selección de modo.
- b193 integra el rango completo `6436b89ff..746934025` de Phase
  (7 commits, 258 archivos). Incluye la integración de 86 funciones de
  NiStream en `0f32c5bf0` ([#43](https://github.com/phase-1ne/nv-rs/pull/43)),
  correcciones de comparaciones y pruebas del mapa de carga del renderizador.
  No hay conflictos ni diferencias locales en los archivos de ese rango.
  La CI de escritorio de Phase reduce paralelismo. La compilación de
  Switch sigue usando el flujo del workspace con tres trabajos.
- #103 está en borrador y queda fuera del rango integrado. b176 sigue
  como referencia en hardware. El usuario pidió actualizar sólo el repo.

### b194 · 21/12/2026 · sincronización completa de Phase

GitHub muestra `phase-1ne/nv-rs` main en `7ce9e2e63`, 69 commits por delante
de `746934025` y sin divergencia. Integré la punta completa en el merge
`c25bb9f8c` de `local/switch-phase-b194`; son 477 archivos afectados por los
cambios de upstream. El PR #104 ya estaba fusionado en esta punta: convierte
96 funciones de pathing, terreno distante, main e interfaz y enruta sus
llamadas registradas. La serie también trae la familia tipada de XControls
y su polling del dispositivo, pertinente al análisis de input, pero todavía
sin evidencia de menor latencia en Switch.

Hubo un conflicto en `crates/engine-typed/src/render/passes.rs`. Ganó el
archivo de Phase como requieren las reglas. Esto retira el fast path local
de distancia y su test de equivalencia; no inferir que el cambio sea más
rápido. Medirlo dentro de la comparación b193/b194.

Fuera de la sincronización: #105 está abierto (100 funciones unplaced-a-009),
#103 sigue en borrador (paquete de conversiones) y #69 sigue abierto para
843 funciones de Havok. También sigue abierta la cadena de render #74–#100.
No portar sus cabezas por separado; esperar a que entren en main y sincronizar
la base completa en el siguiente bloque.

CI compiló b193 y b194 correctamente en el workflow
[`switch-build.yml`](../.github/workflows/switch-build.yml), `-j 3`, una por
vez. [b193 CI](https://github.com/Lau5555/NewVegas-nx/actions/runs/50737379872) ·
[b194 CI](https://github.com/Lau5555/NewVegas-nx/actions/runs/50740750611).
El NRO b194 mide 170300556 bytes; SHA-256
`5f5b6a70aeb9cb1059fcf13a94e846207c62418b40fef67fddb52979ab4ef021`.
NRO, ELF y `SHA256SUMS` están preparados en `~/fnv/nro/b194/`;
b193 está en `~/fnv/nro/b193/`. No hay publicación ni instalación
nueva. Siguiente paso: Freebuff mide ABBA b193/b194 y registra `pad173`, sin
Status Monitor y con b176 como ruta estable de restauración.

## b195–b197 · 21/12/2026 · GPT Astra

b195 y b196 usan la misma base de Phase que b194. Verifiqué los SHA-256
del ELF y del NRO de ambas compilaciones en la PC.

| Build | Código | CI Workspace | SHA-256 del NRO |
|---|---|---|---|
| b195 | `d5e496438` | [50749458940](https://github.com/Lau5555/NewVegas-nx/actions/runs/50749458940) | `9864e05a81801fbf6a88fef8068408508d5790a69149e92cc864a4110b66b112` |
| b196 | `dae903011` | [50753005610](https://github.com/Lau5555/NewVegas-nx/actions/runs/50753005610) | `9e90717c5e56985db8f1e8dd8e3d10b32c44b0894035787c1149f04686805bf1` |

### Integración de b197

El commit `bdb5f22ad` en `local/switch-phase-b197` incorpora el intervalo
[7ce9e2e63…bf261ed7d](https://github.com/phase-1ne/nv-rs/compare/7ce9e2e63...bf261ed7d)
completo. Son 184 commits y 935 archivos de Phase, entre ellos 354 archivos
de pruebas en crates/engine/tests. El [PR #105](https://github.com/phase-1ne/nv-rs/pull/105)
entró en main. No se tomaron puntas de #103, #69 ni de la cadena de render.
La modificación del workflow de Linux de Phase queda separada del flujo de Switch.

Se resolvieron tres conflictos en crates/engine-typed/src.

- `dispatch/math.rs` conserva el acceso en bloque y el cálculo en registros
  del port. Usa las operaciones x87 de Phase para producto escalar, escala e
  inversa. La suma de traslación respeta el redondeo dirigido y valores no finitos.
- `render/stage.rs` llama a la nueva función nativa de creación de datos
  de textura. El port devuelve la marca de creación como booleano local.
  Phase comparte la lectura anticipada entre las rutas de carga mediante
  `native_draw::read_first`. No se cambió la configuración de texturas.
- `setup/pass.rs` usa la llamada tipada de Phase cuando la consulta de
  visibilidad se ejecuta en el acto. El hilo de dibujo conserva la opción
  de diferirla al siguiente OnIdle del bloque 153.

[CI de b197](https://github.com/Lau5555/NewVegas-nx/actions/runs/50807058528)
terminó correctamente en 31 min 48 s con `switch-b174`, `jobs=3` y
`uam=renut`. Comprobé el nombre «nv-rs switch B» y la versión 0.197
en el NACP del NRO. Verifiqué ambos archivos contra SHA256SUMS en
`~/fnv/nro/b197/`.

| Archivo | Bytes | SHA-256 |
|---|---:|---|
| nvswitch-b.nro | 173114508 | `68c2e8eaf19c1a4e9372ab87ff91e3e071025d10bbdb349e9d7acd2e27db75d0` |
| nvhost-b197.elf | 759032760 | `20c3689df6735bd5b63739436f8f47fc2bed1f8ea5421f5a6eb8f28311d6205a` |

Queda pendiente probar en consola. Sin publicación de binarios.

## b198

La rama `local/switch-phase-b198` compila el código `fc92c9726` basado
en b197. El [primer intento](https://github.com/Lau5555/NewVegas-nx/actions/runs/50816496598)
perdió contacto con la máquina de CI a los 51 minutos en la compilación
de nvhost. El [segundo intento](https://github.com/Lau5555/NewVegas-nx/actions/runs/50849599477)
usa el mismo commit con `jobs=2` y `uam=renut` desde `switch-b174`.

La segunda CI terminó correctamente en 45 min 11 s. GPT Astra verificó
los SHA-256 en `~/fnv/nro/b198/`, la versión interna 0.198 y la copia
del NRO en la SD externa de la PC. Sin instalación ni prueba de b198
en consola. No se publicó una versión.

| Archivo | Bytes | SHA-256 |
|---|---:|---|
| nvswitch-b.nro | 173126796 | `1dd2547dec6ca1dbc1cbc13ad13086e5d3a425f0f4da7e51ad708626e4ef2e02` |
| nvhost-b198.elf | 759081912 | `a03ff66f2ef4a3b523002ac48b4c13333181f0c3ca0444e01985bd55a5bab775` |

### Revisión de Phase del 21/12 a las 14:08 ART

`git fetch phaseone main` confirmó `bf261ed7d`, sin avances sobre b197.
El último PR por número sigue siendo #105, integrado. El [borrador
#103](https://github.com/phase-1ne/nv-rs/pull/103) llegó a `b5e0ed6b4`
con conflictos declarados por GitHub. Nueve commits de su rama tienen
fecha posterior a la de la base. Seis cubren colisiones, impactos y
ViewCaster. Los otros tres son `03f99479c` (movimiento del jugador,
patrullas y fogonazos), `5d3785d18` (efectos temporales) y `b5e0ed6b4`
(ProcessArray::AddActor). Revisar para pruebas de combate tras resolver
los conflictos. No se integraron en b198. #69 sigue abierto y #21
permanece en borrador.

## b199 · revisión de Phase del 21/12 a las 15:20 ART · Claude

`git fetch phaseone` confirmó `main` en `bf261ed7d`, sin merges nuevos desde
b197. slaterain sigue en `f03e427e4` (12/12), ya contenido en Phase. Las ramas
nuevas `review-gamebryo-landed` y `review-havok-landed` ya están en `main`.
#103 sumó `03f99479c`, `5d3785d18` y `b5e0ed6b4` y sigue en borrador con
conflictos. #69 incorporó un `main` anterior (`7ce9e2e63`) y sigue con
conflictos. b199 usa la misma base que b197 y b198.

A las 15:45 ART #103 recibió `4bbdb6821` (forms-016, 29 funciones de
radio, fórmulas, valores de actores, combate e inventario). Sigue en
borrador y con conflictos. `main` no cambió. No se integra.

### CI de b199

El [primer intento](https://github.com/Lau5555/NewVegas-nx/actions/runs/50871656551)
con `69665ab85`, `jobs=2` y `uam=renut` perdió contacto con la máquina de CI a
los 47 min de compilar nvhost, como el primer intento de b198. El
[reintento](https://github.com/Lau5555/NewVegas-nx/actions/runs/50881651578) con
el mismo commit y la misma configuración terminó bien. Verifiqué los SHA-256
en `~/fnv/nro/b199/`, la versión 0.199 del NRO y las cadenas `[pipe199]` y
`uam_espera` en el ELF. La SD externa no estaba montada. Sin instalación ni
publicación.

| Archivo | Bytes | SHA-256 |
|---|---:|---|
| nvswitch-b.nro | 173126796 | `5ce75b0c0b589228e5b4e5349e76c47f48f7623972013c8ba93782b02b7c5a17` |
| nvhost-b199.elf | 759104832 | `c9c1a2e3cb84d3ea9bf5f1bd4fc20966b55b1ee847237e8c14298d59f9e32133` |

### CI de b200

El [run 50902682174](https://github.com/Lau5555/NewVegas-nx/actions/runs/50902682174)
con `8a833e00f`, `jobs=2` y `uam=renut` terminó bien en unos 30 min. Verifiqué
los SHA-256 en `~/fnv/nro/b200/`, la versión 0.200 del NRO y las cadenas
`SD aparte` y `nv-shader-sd` en el ELF. Copia en la SD externa como
`NVRS-NX-b200.nro`.

| Archivo | Bytes | SHA-256 |
|---|---:|---|
| nvswitch-b.nro | 173155468 | `01959b4121b28a3d3d9e0eb6f9a009c86e7547795b7dad2e49ba225f9628b0f8` |
| nvhost-b200.elf | 759348624 | `d98cc9fdcf3c271755608882fd44cb27bcb80124dbda20071fd14bc264dfd3b5` |

### Revisión de Phase · 21/12 22:00

`main` sigue en `bf261ed7d` sin commits nuevos. Su README dice que hay 35.145
funciones nativas de 47.770 (74 %), pero ese número está desactualizado:
hay 44.446 direcciones con la marca `Typed from` (93 %). Lo que llama «casi terminado» es el
reparto: ya no quedan funciones sin dueño.

- #106 reclama las últimas 412 funciones sin reservar: 136 se portan desde
  slaterain#1522 y 276 están repartidas en 80 lotes.
- #103 salió de borrador con head final `2a9d4ceaf` (+128.147 líneas, 939
  archivos, conflictos con main). Bipboop-beep cedió a 5omeOtherGuy todo lo
  que le quedaba de #35. Orden anunciado de integración: #69 (843 funciones
  de Havok, con conflictos), #103 y los lotes de #106.
- #102 (Unplaced A y B, 1020 funciones) sigue en pruebas locales. #104 y
  #105 ya entraron.

Nada para integrar: entra cuando llegue a `main`. Cuando lleguen #69 y
#103, conviene hacer una build propia de sincronización y repetir `check` y
ABBA, porque cambian la lógica de AI y de Havok.

### CI de b201

El [run 50950586671](https://github.com/Lau5555/NewVegas-nx/actions/runs/50950586671)
con `7aa472d34`, `jobs=2` y `uam=renut` terminó bien. Verifiqué los SHA-256 en
`~/fnv/nro/b201/`, la versión 0.201 y las cadenas `stick201`, `jug_edad_med`
y `b201: perfilador` en el ELF. Sin instalar: la consola tenía 5 % de batería.
SHA-256 del NRO:
`f90892ab81c7c4cb1275dabeabb95350b285b8d0ea64b08286726aa519e46b05`.

## Estado al 25/12/2026

- Phase trabaja ahora en `mojave-ci`: revisado hasta `b4d2d8fff`. El detalle está en [PLAN-HILO-PRINCIPAL.md](PLAN-HILO-PRINCIPAL.md); buscar `b4d2d8fff`.
- Sin decidir: `d7a16b1e3` y `fb6410999`.
- Phase recibió nuestra lista de problemas y pasa por su cuenta dos de nuestras mejoras. No preparar PR sin que el usuario lo pida.
- No integrar ramas sin mezclar sin que el usuario lo decida; entre ellas `9cc998932` (`NV_BORDER_HAVOK`).
