# Fallout: New Vegas on Nintendo Switch

**Playable, but still slow.** This is a port of [nv-rs](https://github.com/slaterain/nv-rs) (Fallout: New Vegas
rebuilt in Rust) to the Nintendo Switch, for consoles with Atmosphère. It draws directly with deko3d.

The goal: a stable **30 FPS without overclocking**.

| Goodsprings | Vikki and Vance casino | Pip-Boy |
|---|---|---|
| ![Goodsprings at night](../switch/capturas/goodsprings.jpg) | ![The casino in Primm, with residents](../switch/capturas/casino.jpg) | ![The Pip-Boy](../switch/capturas/pipboy.jpg) |

**[Download the latest public build](https://github.com/Lau5555/NewVegas-nx/releases)** (b170, 2026-12-18). No game files
are included: you need your own copy of the game.

## What works

- Main menu, saves, sound, radio and the controller.
- The open world, combat, V.A.T.S., dialogue and the Pip-Boy.
- The game's own code runs as native Rust: 47,513 of its 47,770 functions (99%) in the test builds, nearly all of them from
  [phase-1ne's fork](https://github.com/phase-1ne/nv-rs).
- `.esp` / `.esm` mods should work. `.dll` plugins don't load.

## How fast it is

Measured on one console at stock clocks. The places differ, so the rows don't compare with each other.

| Where | Build | FPS |
|---|---|---|
| Walking around Goodsprings | b170, public | 16–17 |
| Flying fast over open terrain (test route) | b256, in testing | 23.5–28.5 |
| Casino, walking through / standing still | b241, in testing | 20 / 23.9 |
| Combat, from a few enemies to 16 | b256, in testing | 5–10 |

## Recent progress (December 2026)

Everything here is in the test builds, not in the public download yet.

- **Faster drawing:** the scene is drawn from saved templates instead of being prepared again every frame.
- **Fewer hitches:** the log no longer stops the game while it writes to the SD card (pauses of about 300 ms).
- **Quicker file lookup:** in one test, finding files on the SD card took 0.2 s in total instead of 15 s.
- **Quick menu:** image and performance options can be changed inside the game.

**In progress:** correct lighting in the new drawing path, and the hitch when a character comes near.

## Known problems

- Below 30 FPS almost everywhere. Combat is the slowest part.
- Hitches when entering new areas, and occasional crashes.
- The sky is brighter than it should be.

## How to try it

1. Copy `nvswitch-b.nro` from the [Releases page](https://github.com/Lau5555/NewVegas-nx/releases) to
   `sdmc:/switch/nv-rs-switch/nvswitch.nro`.
2. Copy the `.ini` files from [`switch/config/`](https://github.com/Lau5555/NewVegas-nx/tree/switch-b170/switch/config)
   next to it.
3. Put your own `FalloutNV.exe` and `Data/` folder in `sdmc:/switch/fnv-game-link/`.
4. Start it as an application (a forwarder, or hold R while opening a game), not from the album.

**Found a problem?** [Report it here](https://github.com/Lau5555/NewVegas-nx/issues), in English or Spanish: the build, the place,
what happened, and a screenshot if you can.

## For developers

- [Current code](https://github.com/Lau5555/NewVegas-nx/tree/local/switch-phase-b222), and its
  [work log and measurements](https://github.com/Lau5555/NewVegas-nx/blob/local/switch-phase-b222/switch/PLAN-HILO-PRINCIPAL.md)
  (in Spanish).
- [Technical notes and how to build](https://github.com/Lau5555/NewVegas-nx/blob/local/switch-phase-b222/switch/README.md).
- The main limit is the CPU: most of each frame goes to one game thread.

## En español

Es Fallout: New Vegas en la Switch, para consolas con Atmosphère. **Se puede jugar, pero todavía va lento:** la versión
pública (b170) da 16–17 FPS caminando por Goodsprings. Las versiones de prueba dan 23,5–28,5 FPS en terreno abierto,
20 cruzando el casino de Primm y de 5 a 10 en combate, lo más lento hoy. El 99 % de las funciones del juego ya es código nativo.
La meta es 30 FPS estables sin overclock. No incluye archivos del juego: hace falta tu propia copia. Si encontrás una falla, [avisá acá](https://github.com/Lau5555/NewVegas-nx/issues).

## Credits and license

Built on [slaterain's nv-rs](https://github.com/slaterain/nv-rs) and [phaseone's fork](https://github.com/phase-1ne/nv-rs);
nv-rs's own page is [`README.md`](../README.md). Like nv-rs, it is made largely with AI coding agents. GPL v3 or later.
Not affiliated with Bethesda, Obsidian or Microsoft; see [LEGAL.md](../LEGAL.md).
