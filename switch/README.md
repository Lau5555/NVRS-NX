# nv-rs on Nintendo Switch (deko3d) — work in progress

A port of [nv-rs](https://github.com/slaterain/nv-rs) (Fallout: New Vegas rewritten in Rust) to the
Nintendo Switch 1 (Atmosphère, homebrew NRO), drawing with **deko3d**. It boots as an application,
shows the main menu, loads saves and plays: Goodsprings, the Pip-Boy, V.A.T.S. — but slowly.

## Screenshots (Switch, 2026-12-08)

| Main menu | Goodsprings at night | Pip-Boy |
|---|---|---|
| ![Main menu](capturas/menu-principal.jpg) | ![Goodsprings](capturas/goodsprings.jpg) | ![Pip-Boy](capturas/pipboy.jpg) |

## Status

**2026-12-25.** Continuing the work? Start with the [handoff (Spanish)](relevo/README.md) and the [open problems with measurements (Spanish)](relevo/PROBLEMAS.md).

| Scene, stock clocks | b253 | b256 | b257 |
|---|---:|---:|---:|
| Outdoor cells, north / west | 25.5 / 22.7 FPS | 28.5 / 23.5 FPS | 29.5 / 23.7 FPS |
| Test interior | 38.5 | 38.7 | not repeated |
| Small fight, shooting | 8.0 | 9.6 | 13.7 |
| Fight with 16 enemies, shooting / turning | 4.4 / 4.8 | 5.3 / 6.8 | 8.6 / 9.5 |

b257 is the fastest so far, thanks to one contiguous block for the game's memory. It is the current [public test build](https://github.com/Lau5555/NewVegas-nx/releases/tag/switch-b257). b259 has been measured but is not approved yet.
Large fights are limited by physics; outdoors, by the main thread and very likely the GPU too.

### Historical status (b176, 2026-12-19)

| | |
|---|---|
| Base | [phase-1ne/nv-rs](https://github.com/phase-1ne/nv-rs) `01e425922` (b176), `5460d5371` (b187) |
| Boot, menu, saves, sound, controller | ✅ |
| World, walking around (Goodsprings) | **~14 FPS** at stock clocks (1020 MHz CPU) |
| World, fixed windy scene (~940 draws) | **~12 FPS** |
| Pip-Boy open (historical measurement) | **~6.5 FPS** (one blur draw costs ~60 ms of GPU) |
| Goal | 30 FPS stable at stock clocks (~20 FPS is a milestone on the way, not the goal) |

The renderer is nv-rs's `d3d9-wgpu` over **`crates/wgpu-dk`**, a custom wgpu backend written directly on
deko3d (no wgpu-core, no wgpu-hal), with nv-rs's native draw packets (`NV_NATIVE_DRAW=1`).

**The bottleneck was the game's main thread, not the GPU.** With a null renderer the game logic alone runs at
~11.4 FPS in the fixed scene. The main thread is busy ~96 % of the time and its profile is flat (no function
above 1.2 %); most of it is preparing each draw (~63 µs a draw). Things measured that did *not* help:
nv-rs's draw thread (the overlapped mode works since block 66 but has light flicker and no gain yet),
`bMTRendering`, `NV_PAR_*`, `NV_DRAW_ITEMS` (−16 % a draw, but +10 ms a frame elsewhere: under study),
PGO, LTO, more frames in flight. Everything is in the log (`AGENTS.md`, Spanish), block by block; the plans are
`PLAN-HILO-PRINCIPAL.md` and `PLAN-CPU.md`.

## Help wanted (as of b176; for the current list see [PROBLEMAS.md](relevo/PROBLEMAS.md))

1. **Render one frame behind** (game logic of frame N+1 while frame N draws). nv-rs's draw thread with the
   late join (`NV_DRAW_THREAD=1`, blocks 63–67) overlaps already, but the helper takes ~75 ms a frame and a
   main/helper race makes the light flicker. Waiting for nv-rs's own threading work.
2. **Cheaper per-draw set-up on the main thread**: where `NV_DRAW_ITEMS`'s extra ~10 ms a frame go
   (`PLAN-CPU.md`, 2026-12-16 update).
3. **Pip-Boy blur shader `fs255346e1`**: 60.7 ms of GPU in a single draw.
4. Keep up with phaseone / nv-rs `main` (`upstream-sync.md`).

## What's in this branch

- The repository root is phaseone `main@6f23f73a2` **with the port applied** (`inventario.md` lists the
  grafts): `crates/nvswitch` (the Horizon host, binary `nvhost`), `crates/wgpu-dk`, the changes in
  `engine-*`, `host` and `d3d9-wgpu`, `third_party/libc` (newlib/libnx for `std`), `aarch64-nintendo-horizon.json`
  (target, `panic-strategy: unwind`) and `.cargo/config.toml`.
- `switch/` (this folder): the development log `AGENTS.md`, the scripts used on the PC and the
  console (`scripts/`, written for the author's setup: read before running), the `.ini` files,
  icons, the deko3d header and its build info.

## Building

Needs a container with devkitA64, libnx and Rust nightly with `rust-src` (the author used the
`bevy-horizon-toolchain` image from bevy-horizon (a copy with its scripts and patches is in [NVForever-NX](https://github.com/Lau5555/NVForever-NX/tree/switch-deko3d/switch/bevy-horizon))),
plus deko3d and UAM built as in `switch/deko3d/BUILD_INFO`
(`libdeko3d_bh.a` and `libuam.a` in a folder passed as `BEVY_HORIZON_UAM_LIB`).

```bash
RUSTUP_TOOLCHAIN=nightly cargo build --release -j 1 \
  -Z build-std=core,alloc,std,panic_unwind -Z json-target-spec \
  --target aarch64-nintendo-horizon.json -p nvswitch --bin nvhost
```

Before that, point `libc` at `third_party/libc` in both lock files (`cargo update -p libc --precise 0.2.190`,
and the same with `--manifest-path` on std's `library/Cargo.toml`): see `switch/scripts/build.sh`.
Then `nacptool` + `elf2nro` to make the NRO. With ~7 GB of RAM use `-j 1`; the first build takes ~30–40 min.

## Running

1. Copy the NRO (from the Releases page) to `sdmc:/switch/nv-rs-switch/nvswitch.nro`.
2. Put **your own** Fallout: New Vegas files (`Data/`, `FalloutNV.exe` from your copy) in
   `sdmc:/switch/fnv-game-link/`. No game files are included here, and none should be posted.
3. The `.ini` files from `switch/config/` go next to the NRO.
4. Launch it **as an application** (a forwarder, or hold R on a game), not from the album.

License: as nv-rs. The port's own code follows the same terms.

## Mods

Works since b261. Install steps, mods tried so far and how heavy they are (in Spanish): [MODS.md](MODS.md).

Put each mod in its own folder next to `Data`: `mods/<Name>/` holds what would go inside `Data`
(`textures`, `meshes`, `.esp`, `.bsa`…). Nothing is copied into `Data`. The main menu's **Mods** page,
below Settings, lists them with the plugins of `Data`. The buttons go by position, as in the rest of the
game: B (bottom, select) turns the highlighted one on or off (grey is off), Y (left) and X (top) move it
up and down, A (right) goes back. Lower in the list wins. The choice is saved in
`mods/orden.txt` and takes effect the next time the game starts.

- A new mod starts off. `FalloutNV.esm` always stays on and first.
- xNVSE, JIP LN NVSE and UI Organizer are built in: mods that need only those can work (The Living Desert loads); do not install their `.dll`s. Any other `.dll` (NVSE plugins) does not load.
- Turning off a mod a save was made with can break that save: keep a copy.
- In `entorno.txt`, `NVSW_MODS=0` starts without any of this and `NV_MODS_MENU=0` hides only the page.
