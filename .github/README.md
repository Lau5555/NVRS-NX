# nv-rs on Nintendo Switch (deko3d) — work in progress

> 📁 Everything for the Switch port is in [`switch/`](../switch). nv-rs's own README is [`README.md`](../README.md).

A port of [nv-rs](https://github.com/slaterain/nv-rs) (Fallout: New Vegas rewritten in Rust) to the
Nintendo Switch 1 (Atmosphère, homebrew NRO), drawing with **deko3d**. It boots as an application,
shows the main menu, loads saves and plays: Goodsprings, the Pip-Boy, V.A.T.S. — but slowly.

## Screenshots (Switch, 2026-12-08)

| Main menu | Goodsprings at night | Pip-Boy |
|---|---|---|
| ![Main menu](../switch/capturas/menu-principal.jpg) | ![Goodsprings](../switch/capturas/goodsprings.jpg) | ![Pip-Boy](../switch/capturas/pipboy.jpg) |

## Status

| | |
|---|---|
| Base | nv-rs `main@fe101090` (2026-12-07) |
| Boot, menu, saves, sound, controller | ✅ |
| World (fixed scene, Goodsprings) | **~12 FPS** at stock clocks (1020 MHz CPU) |
| Pip-Boy open | **~6.5 FPS** (one blur draw costs ~60 ms of GPU) |
| Goal | 30 FPS outside, stock clocks |

Two renderers, same results:

- **A** (commit "versión A"): nv-rs's `d3d9-wgpu` over `wgpu-core` + `wgpu-hal` + a C bridge
  (`third_party/wgpu_deko3d`) to deko3d.
- **B** (commit "versión B", the tip of this branch): the same `d3d9-wgpu` over **`crates/wgpu-dk`**,
  a custom wgpu backend written directly on deko3d (no wgpu-core, no wgpu-hal).

**The bottleneck is the game's main thread, not the GPU**: ~82–88 ms of CPU per frame in the world,
~24 ms of GPU. Things measured that did *not* help: nv-rs's draw thread (`NV_DRAW_THREAD`, 7.8–9.1
FPS, the main thread waits for the whole frame at `00b63a90`), `bMTRendering`, `NV_PAR_*`,
`NV_DRAW_ITEMS`, PGO, LTO. Everything is in the log ([`AGENTS.md`](../switch/AGENTS.md), Spanish), block by block.

## Help wanted

1. **Render one frame behind** (game logic of frame N+1 while frame N draws), the NVForever model.
   Estimated ceiling ~18–20 FPS. The draw thread as it exists blocks on the main thread.
2. **More native (typed) code on the main thread hot path**: the profile per function is in
   `AGENTS.md` (block 19).
3. **Pip-Boy blur shader `fs255346e1`**: 60.7 ms of GPU in a single draw.
4. Rebase on newer nv-rs `main`.

## What's in this branch

- The repository root is nv-rs `fe101090` **with the port applied**: `crates/nvswitch` (the Horizon
  host, binary `nvhost`), `crates/wgpu-dk`, `crates/d3d9-deko3d`, the changes in `engine-*`, `host`
  and `d3d9-wgpu`, `third_party/libc` (newlib/libnx for `std`), `aarch64-nintendo-horizon.json`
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
