#!/usr/bin/env bash
# Arma work/nv-rs: extrae el pin de nv-rs (UPSTREAM.txt), le pone encima overlay/ (los cambios del
# port, fusionados contra el pin), los crates propios (nvswitch, d3d9-deko3d), el target de Horizon,
# el .cargo/config.toml y third_party/. Todo lo de work/ es generado (git-ignored).
#
#   scripts/prepare.sh          extrae si falta y refresca lo nuestro
#   KEEP=0 scripts/prepare.sh   borra work/nv-rs y lo arma de nuevo
#   VARIANTE=a scripts/prepare.sh  la versión A (puente: d3d9-wgpu + wgpu-hal + wgpu_deko3d del port
#                                  anterior) en work/nv-rs-a
#   VARIANTE=b (por omisión)       la B: el mismo d3d9-wgpu sobre wgpu-dk, el backend custom de wgpu
#                                  directo sobre deko3d (sin wgpu-core ni wgpu-hal), en work/nv-rs
#   VARIANTE=nulo                  el backend nulo (d3d9-deko3d: cuenta y no dibuja), para medir la
#                                  lógica sola, en work/nv-rs
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VARIANTE="${VARIANTE:-b}"
case "$VARIANTE" in a) WORK="$ROOT/work/nv-rs-a" ;; b|nulo) WORK="$ROOT/work/nv-rs" ;; *) echo "VARIANTE es a, b o nulo" >&2; exit 1 ;; esac
PIN="$(sed -n 's/^pin: *main @ \([0-9a-f]\{8\}\).*/\1/p' "$ROOT/UPSTREAM.txt")"
TAR="${NVRS_TAR:-$ROOT/work/upstream/nv-rs-$PIN.tar.gz}"
[ -f "$TAR" ] || { echo "error: falta el tarball del pin: $TAR (ver UPSTREAM.txt)" >&2; exit 1; }
if [ "${KEEP:-1}" = "0" ] && [ -d "$WORK" ]; then echo "==> Borrando work/nv-rs"; rm -rf "$WORK"; fi
if [ ! -f "$WORK/.pin-$PIN" ]; then
    rm -rf "$WORK"; mkdir -p "$WORK"
    echo "==> Extrayendo nv-rs $PIN"
    tar xzf "$TAR" -C "$WORK" --strip-components=1
    touch "$WORK/.pin-$PIN"
fi
echo "==> overlay/, crates propios, target, .cargo y third_party"
rsync -a "$ROOT/overlay/" "$WORK/"
mkdir -p "$WORK/third_party" "$WORK/.cargo"
for d in libc raw-window-handle; do rsync -a --delete "$ROOT/third_party/$d/" "$WORK/third_party/$d/"; done
for c in nvswitch d3d9-deko3d; do rsync -a --delete --exclude target "$ROOT/crates/$c/" "$WORK/crates/$c/"; done
if [ "$VARIANTE" != nulo ]; then
    # A y B comparten d3d9-wgpu (el render de nv-rs con los arreglos del port anterior; no cambió
    # entre 11a1dfaa y el pin) y difieren en lo que tiene debajo, que d3d9-wgpu llama `wgpu_deko3d`.
    rsync -a --delete --exclude target "$ROOT/overlay-a/crates/d3d9-wgpu/" "$WORK/crates/d3d9-wgpu/"
    for f in crates/host/Cargo.toml crates/engine-platform/Cargo.toml crates/nvswitch/Cargo.toml; do
        sed -i 's#^d3d9-wgpu = { package = "d3d9-deko3d", path = "../d3d9-deko3d" }#d3d9-wgpu = { path = "../d3d9-wgpu" }#' "$WORK/$f"
    done
    if [ "$VARIANTE" = a ]; then
        # A: wgpu-core + wgpu-hal + el puente de wgpu-hal a deko3d.
        rsync -a --delete "$ROOT/overlay-a/vendor/wgpu-hal/" "$WORK/vendor/wgpu-hal/"
        rsync -a --delete --exclude target "$ROOT/overlay-a/third_party/wgpu_deko3d/" "$WORK/third_party/wgpu_deko3d/"
        find "$WORK/third_party/wgpu_deko3d" -type f -exec touch {} +
    else
        # B: wgpu-dk, el backend custom de wgpu sobre deko3d, con el nombre del puente.
        rsync -a --delete --exclude target "$ROOT/crates/wgpu-dk/" "$WORK/crates/wgpu-dk/"
        sed -i 's#^wgpu_deko3d = { path = "../../third_party/wgpu_deko3d" }#wgpu_deko3d = { package = "wgpu-dk", path = "../wgpu-dk" }#' "$WORK/crates/d3d9-wgpu/Cargo.toml"
        grep -q 'package = "wgpu-dk"' "$WORK/crates/d3d9-wgpu/Cargo.toml" || { echo "error: d3d9-wgpu no quedó sobre wgpu-dk" >&2; exit 1; }
        find "$WORK/crates/wgpu-dk" -type f -exec touch {} +
    fi
    find "$WORK/crates/d3d9-wgpu" -type f -exec touch {} +
fi
# rsync conserva la fecha del origen y cargo decide por fecha: se tocan los crates propios para que
# un build nunca empaquete un ELF viejo.
find "$WORK/crates/nvswitch" "$WORK/crates/d3d9-deko3d" -type f -exec touch {} +
cp "$ROOT/targets/aarch64-nintendo-horizon.json" "$WORK/aarch64-nintendo-horizon.json"
cp "$ROOT/cargo-config-horizon.toml" "$WORK/.cargo/config.toml"
python3 - "$WORK/Cargo.toml" "$VARIANTE" <<'PY'
import sys
p=sys.argv[1]; s=open(p).read()
# Con el backend nulo, d3d9-wgpu sale de los members (nv-launcher todavía lo nombra por ruta; no se
# compila para la consola). En la A y la B queda: es el render.
if sys.argv[2] == 'nulo': s=s.replace('"crates/d3d9-wgpu", ','')
if sys.argv[2] == 'b' and '"crates/wgpu-dk"' not in s: s=s.replace('members = [','members = ["crates/wgpu-dk", ',1)
if 'third_party/raw-window-handle' not in s:
    s=s.replace('[patch.crates-io]','[patch.crates-io]\nraw-window-handle = { path = "third_party/raw-window-handle" }',1)
for c in ('crates/nvswitch','crates/d3d9-deko3d'):
    if f'"{c}"' not in s: s=s.replace('members = [',f'members = ["{c}", ',1)
open(p,'w').write(s)
PY
echo "==> Listo: $WORK (nv-rs $PIN, versión $VARIANTE)"
