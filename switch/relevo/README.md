# Relevo para otra sesión · NVRS-NX · 24/12/2026

Port de nv-rs (Fallout: New Vegas en Rust) a Nintendo Switch con deko3d. **Meta: 30 FPS estables con los relojes de fábrica y la calidad de la
versión de PC** (no se ganan cuadros bajando gráficos). Leer esto primero; el resto está en `../`.

## Por dónde seguir leyendo

| Archivo | Qué tiene |
|---|---|
| `../PLAN-HILO-PRINCIPAL.md` | Resumen de estado al principio; después, cada cambio y cada medida por fecha. **Mirar «descartado» antes de proponer algo** |
| `../AGENTS.md`, `../reglas.md` | Reglas de trabajo, trampas conocidas y cómo compilar |
| `../upstream-sync.md` | Qué se integró de Phase y qué revisar antes de integrar |
| `../RENUT-Y-OVERLAYS.md` | Técnicas de otros ports |
| `perfiles/` | Hilo principal de la b241, ms por cuadro (casino y aire libre). Los renglones inclusivos se solapan |

## Estado

- Rama `local/switch-phase-b222`. En la consola: b248 recién instalada, **sin resultados todavía**.
- **b241** (última medida): aire libre 26,6 FPS; casino 20 cruzando y 23,9 quieto; **combate 6,5 a 9** (una pasada, con capturas).
- **b243–b247**: más dibujos por plantilla (luces que se mueven, desvanecidos, esqueletos, reflejos, `Lighting30`). Sin medir.
- **b248**: arranque sin la traba de SaltyNX. **Su arreglo del terreno lejano estaba mal**: los parches siguen (jugada el 24/12). Corregido para la b249.
- **b249, en preparación** (todavía no está en la rama): una sola copia de cada sonido (`Pcm` en `ds-mix/src/mixer.rs`, `dsound.rs`) por el cierre sin memoria de la b241. `ds-mix` pasa sus
  pruebas; sin correr en consola.

## Dónde se va el tiempo

Ms por cuadro del hilo principal, b241:

| | Casino (cuadro de 50) | Aire libre (cuadro de 38) |
|---|---:|---:|
| Dibujar el mundo (`world_frame`) | 22,8 | 10,6 |
| · mandar los dibujos (`render_pass`) | 16,1 | 5,6 |
| Actualizar la escena (`update_downward`) | 14,4 | 8,2 |
| Qué se ve (`bs_process`) | 14,0 | 7,4 |
| Scripts del juego (`frame_scripts`) | 4,1 | 3,2 |
| Sonido (`bs_audio_manager_update`) | 4,4 | – |

- Los renglones se solapan. El perfil propio es plano: ninguna función pasa del 2 %.
- **Al aire libre, `script_run` marca 9 ms, pero casi 6 son el teletransporte (`coc`) de la propia ruta.** No es un costo del juego.
- **Combate:** el hilo de render ocupa unos 14 ms de un cuadro de 135. Lo demás es lógica en el hilo principal. **Falta el perfil.**
- **Interiores pesados** (Big Horn Saloon): ahí también manda la GPU, y el retraso del mando pasa de 65 a 150 ms.

## Lo que más ayudaría

1. **Perfil del combate:** una pelea sostenida en Goodsprings con `NVSW_PERFIL_HOST=1`. En la b241 el hilo principal es el **6**:
   `NVSW_PERFIL_COMPLETO=5,6` y `NVSW_PERFIL_HILO=6`. Después, atacar lo que salga: IA, física, sonido, partículas o animación.
2. **Leer el código** de esas partes en `crates/engine-typed/src/` (`ai`, `havok`, `game_sound`, `audio`, `animation`, `process`) buscando trabajo repetido por
   cuadro, búsquedas lineales y copias. No hace falta consola.
3. **Actualizar la escena y qué se ve:** son 28 ms sumados en el casino, con solapes.
4. **Preparar un cuadro mientras se dibuja el anterior.** Los dos intentos de repartir trabajo fallaron: `NV_PAR_BONES` no ganó y `NV_PAR_RENDER=1` baja a 2–3 FPS
   sin que se sepa por qué.
5. **Mando:** `NVSW_STICK_FRESCO=1` bajó el retraso de 164 a 128 ms en la b207. Falta repetirlo en el salón.
6. **Tirones:** personaje que aparece (~250 ms, su camino se calcula en el momento) y cruce de celdas.

## Reglas que no se rompen

- Este repositorio es público: nada de datos del juego, partidas, direcciones, nombres ni shaders derivados de los de Bethesda.
- No compilar `engine-typed` ni lo que depende de él en una PC de 8 GB: va al CI (`switch-build.yml`, `jobs=1`).
- Sin overclock. Nunca `iTexMipMapSkip=1`. No pisar partidas: cargarlas y mandar los guardados a otra carpeta (`NV_SAVE_OUT`).
- La consola la presta el usuario: pedirla antes de usarla. Subir un NRO sólo con el juego cerrado y comprobar el SHA-256.
- Si la función ya tiene versión nativa (`Typed from <dirección>` en `engine-typed`), el cambio va ahí y no en `engine-*/src/units/`.
- Decir qué está medido y qué no. Una pasada alcanza si el efecto es grande; repetir sólo si la diferencia es chica.
- Mandar los cambios en una rama propia, no sobre esta.
