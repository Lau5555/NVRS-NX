#!/usr/bin/env bash
# Compila nvswitch/nvhost para la Switch dentro de la imagen de toolchain (bevy-horizon-toolchain:local:
# devkitA64, libnx, Rust nightly con rust-src) y empaqueta el .nro.
#
# Uso (siempre a través de ~/fnv/build-un-solo.sh, una compilación por vez):
#   ~/fnv/build-un-solo.sh systemd-inhibit --why="build nv-rs-switch" \
#       nv-rs-switch/scripts/build.sh
#   scripts/build-directo.sh check        sólo `cargo check` (sin link)
#   JOBS=2 scripts/build-directo.sh       más paralelismo (con 7 GB de RAM: el build de std va con 1)
#
# Deja el NRO en build/nvswitch.nro y el log en build/cross-<modo>.log.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# DEBUG_INFO (por omisión line-tables-only): la tabla de líneas en el ELF, para que el perfil
# llegue a archivo:línea; no cambia el código ni entra al NRO.
# VARIANTE=a: la versión A (puente), armada por `VARIANTE=a scripts/prepare.sh` en work/nv-rs-a;
# deja build/nvswitch-a.nro y se llama «nv-rs switch A» en el hbmenu.
VARIANTE="${VARIANTE:-b}"
if [ "$VARIANTE" = a ]; then WORK="$ROOT/work/nv-rs-a"; NRO=nvswitch-a.nro; TITULO="nv-rs switch A"
elif [ "$VARIANTE" = nulo ]; then WORK="$ROOT/work/nv-rs"; NRO=nvswitch-nulo.nro; TITULO="nv-rs switch (nulo)"
else WORK="$ROOT/work/nv-rs"; NRO=nvswitch-b.nro; TITULO="nv-rs switch B"; ICONO=icon-b.jpg; fi
ICONO="${ICONO:-icon.jpg}"
IMAGE="${IMAGE:-bevy-horizon-toolchain:local}"
ENGINE="${CONTAINER_ENGINE:-$(command -v docker >/dev/null && echo docker || echo podman)}"
MODE="${1:-build}"
# std con -Z build-std son varios rustc grandes a la vez: 1 job en esta PC (7 GB).
JOBS="${JOBS:-1}"
PKG="${PKG:-nvswitch}"
BIN="${BIN:-nvhost}"
LOG="$ROOT/build/cross-$MODE.log"
REGISTRY_VOLUME="${REGISTRY_VOLUME:-bh-cargo-registry:/usr/local/cargo/registry}"

if [ ! -d "$WORK/crates/$PKG" ]; then
    echo "error: falta work/nv-rs/crates/$PKG; corré scripts/prepare.sh primero" >&2
    exit 1
fi
if [ ! -f "$ROOT/assets/icon.jpg" ]; then
    echo "error: falta assets/icon.jpg (el icono del NRO, 256x256 JPEG)" >&2
    exit 1
fi
mkdir -p "$ROOT/build"

if [ "$MODE" = "check" ]; then
    CARGO_SUBCOMMAND="check"
else
    CARGO_SUBCOMMAND="build"
fi
COMMAND="cargo $CARGO_SUBCOMMAND --release -j $JOBS \
    -Z build-std=core,alloc,std,panic_unwind -Z json-target-spec \
    --target /src/nv-rs/aarch64-nintendo-horizon.json \
    -p $PKG --bin $BIN"

echo "==> $CARGO_SUBCOMMAND de $PKG (bin $BIN) para aarch64-nintendo-horizon (log: $LOG)"
# std se arma como su propio workspace y no ve el [patch] de libc de .cargo/config.toml: se le
# mueve el Cargo.lock al libc de third_party/libc antes de compilar (como build_example.sh de
# bevy-horizon). El grep corta si igual fuera a usar el de crates.io.
# Bloque 20: LTO=thin y PGO=gen|use compilan en su propio target (TARGET_SUB), sin tocar el de siempre.
TARGET_SUB="${TARGET_SUB:-target}"
EXTRA_ENV=(-e CARGO_TARGET_DIR="/src/nv-rs/$TARGET_SUB")
[ -n "${LTO:-}" ] && EXTRA_ENV+=(-e CARGO_PROFILE_RELEASE_LTO="$LTO")
set +e
# nv-rs fija una estable en rust-toolchain.toml; este build necesita el nightly de la imagen
# (es el único con -Z build-std y -Z json-target-spec). RUSTUP_TOOLCHAIN manda sobre el archivo.
"$ENGINE" run --rm --log-driver=none \
    -e RUSTUP_TOOLCHAIN=nightly \
    "${EXTRA_ENV[@]}" \
    -e CARGO_PROFILE_RELEASE_DEBUG="${DEBUG_INFO:-line-tables-only}" \
    -e COMMAND="$COMMAND" \
    -e BEVY_HORIZON_UAM_LIB=/src/deko3d/lib \
    -v "$REGISTRY_VOLUME" \
    -v "$WORK:/src/nv-rs:z" \
    -v "$ROOT/deko3d:/src/deko3d:ro,z" \
    -w /src/nv-rs \
    "$IMAGE" \
    sh -c 'set -e
        STD_LIB="$(rustc --print sysroot)/lib/rustlib/src/rust/library"
        # El lock de nv-rs fija un libc de crates.io; el [patch] es un path, así que se mueve ahí.
        cargo update -p libc --precise 0.2.190
        if grep -A2 "^name = \"libc\"" Cargo.lock | grep -q "^source = "; then
            echo "error: nv-rs usaría el libc de crates.io, no third_party/libc" >&2
            exit 1
        fi
        cargo update -p libc --manifest-path "$STD_LIB/Cargo.toml"
        if grep -A2 "^name = \"libc\"" "$STD_LIB/Cargo.lock" | grep -q "^source = "; then
            echo "error: std usaría el libc de crates.io, no third_party/libc" >&2
            exit 1
        fi
        eval "$COMMAND"' > "$LOG" 2>&1
STATUS=$?
set -e
tail -40 "$LOG"
if [ $STATUS -ne 0 ]; then
    echo "==> FALLÓ ($STATUS); log completo en $LOG" >&2
    exit $STATUS
fi

if [ "$MODE" = "check" ]; then
    echo "==> check OK (log: $LOG)"
    exit 0
fi

echo "==> Empaquetando el .nro"
"$ENGINE" run --rm --log-driver=none \
    -e BIN="$BIN" -e NRO="$NRO" -e TITULO="$TITULO" -e TARGET_SUB="$TARGET_SUB" -e ICONO="$ICONO" \
    -v "$WORK:/src/nv-rs:z" \
    -v "$ROOT/build:/src/out:z" \
    -v "$ROOT/assets:/src/assets:ro,z" \
    -w /src/nv-rs \
    "$IMAGE" \
    sh -c 'set -e
        OUT=$TARGET_SUB/aarch64-nintendo-horizon/release
        if [ ! -f "$OUT/$BIN" ]; then
            echo "error: falta $OUT/$BIN (el build no lo produjo)" >&2
            exit 1
        fi
        VER="0.$(sed -n "s/^const PARCHE: u32 = \([0-9]*\);.*/\1/p" crates/nvswitch/src/bin/nvhost.rs)"; echo "version del NRO: $VER"
        nacptool --create "$TITULO" "nv-rs-switch" "$VER" "$OUT/$BIN.nacp"
        elf2nro "$OUT/$BIN" /src/out/$NRO \
            --nacp="$OUT/$BIN.nacp" \
            --icon=/src/assets/$ICONO'

python3 - "$ROOT/build/$NRO" <<'EOF'
import os, struct, sys
path = sys.argv[1]
with open(path, "rb") as f:
    head = f.read(0x80)
    image = struct.unpack_from("<I", head, 0x18)[0]
    f.seek(image)
    asset = f.read(4)
if head[0x10:0x14] != b"NRO0" or asset != b"ASET":
    sys.exit(f"error: {path} no tiene sección ASET (los forwarders de sphaira lo rechazan)")
print(f"    ok: {path} ({os.path.getsize(path)} bytes, imagen 0x{image:x})")
EOF
echo "==> Listo: $ROOT/build/$NRO (bin $BIN)"
