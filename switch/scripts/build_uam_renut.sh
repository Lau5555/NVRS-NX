#!/usr/bin/env bash
# Plan 6b, E1: compila el uam de renut-nx (switch/deko3d/uam-renut) para la consola como libuam.a, con la API C
# que enlaza wgpu-dk (dkp_uam.cpp). Uso: switch/scripts/build_uam_renut.sh DIR_SALIDA [IMAGEN]
# La salida reemplaza al libuam.a del release deko3d-libs (libdeko3d_bh.a sigue siendo el de ese release).
set -euo pipefail
OUT="$(realpath -m "${1:?carpeta de salida}")"
IMAGE="${2:-bevy-horizon-toolchain:local}"
ENGINE="${CONTAINER_ENGINE:-$(command -v docker >/dev/null && echo docker || echo podman)}"
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/../deko3d/uam-renut" && pwd)"
mkdir -p "$OUT"
"$ENGINE" run --rm --network none -v "$SRC:/uam:ro${ENGINE_Z:-,z}" -v "$OUT:/out${ENGINE_Z:-:z}" "$IMAGE" bash -euo pipefail -c '
  export PATH=/opt/devkitpro/devkitA64/bin:$PATH
  cmake -S /uam -B /tmp/b -G Ninja -DCMAKE_TOOLCHAIN_FILE=/opt/devkitpro/cmake/Switch.cmake \
        -DCMAKE_BUILD_TYPE=Release -DNVSW_DKP_UAM=ON \
        -DCMAKE_C_FLAGS="-march=armv8-a+crc+crypto -mtune=cortex-a57 -mtp=soft -fPIE" \
        -DCMAKE_CXX_FLAGS="-march=armv8-a+crc+crypto -mtune=cortex-a57 -mtp=soft -fPIE" >/dev/null
  ninja -C /tmp/b uamlib
  cp /tmp/b/libuam.a /out/libuam.a
'
ls -la "$OUT/libuam.a"
