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
| `perfiles/` | Hilo principal, ms por cuadro: casino y aire libre (b241) y pelea (b250). Los renglones inclusivos se solapan |

## Estado

- **Empezar por [PROBLEMAS.md](PROBLEMAS.md)**: los problemas más grandes, con medidas, y qué ya se probó en cada uno.
- Rama `local/switch-phase-b222`, publicada hasta la **b252**, a medio medir. La b253 está escrita, sin publicar ni compilar.
- Esta página conserva las medidas de la b241, la última con perfil del casino y del aire libre.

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
- **Combate:** ver PROBLEMAS.md, punto 1.
- **Interiores pesados** (Big Horn Saloon): ahí también manda la GPU, y el retraso del mando pasa de 65 a 150 ms.

## Reglas que no se rompen

- Este repositorio es público: nada de datos del juego, partidas, direcciones, nombres ni shaders derivados de los de Bethesda.
- No compilar `engine-typed` ni lo que depende de él en una PC de 8 GB: va al CI (`switch-build.yml`, `jobs=1`).
- Sin overclock. Nunca `iTexMipMapSkip=1`. No pisar partidas: cargarlas y mandar los guardados a otra carpeta (`NV_SAVE_OUT`).
- La consola la presta el usuario: pedirla antes de usarla. Subir un NRO sólo con el juego cerrado y comprobar el SHA-256.
- Si la función ya tiene versión nativa (`Typed from <dirección>` en `engine-typed`), el cambio va ahí y no en `engine-*/src/units/`.
- Decir qué está medido y qué no. Una pasada alcanza si el efecto es grande; repetir sólo si la diferencia es chica.
- Mandar los cambios en una rama propia, no sobre esta.
