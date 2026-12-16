#!/usr/bin/env bash
# sesion-6b.sh [NRO] [corrida...] — la sesión de consola del plan 6b (bloques 70–75), de una vez y sin ráfagas.
#   NRO: el nvswitch-b.nro a subir (por omisión ~/fnv/nro/b75/nvswitch-b.nro); "-" no sube nada.
#   corridas: las de la lista de abajo por nombre (por omisión, todas en orden).
# Antes de cada corrida mira el HOME (captura + corrida.home_libre): si el juego está abierto o la tarjeta de
# «nv-rs switch B» no está primera, se detiene (el usuario puede estar usando la consola). Cada corrida es un
# medir.sh con capturas; todo queda en ~/fnv/medidas/s6b-<nombre>/ y el resumen en ~/fnv/medidas/s6b-resumen.txt.
set -u -o pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
export SYSAGENT_HOST="${SYSAGENT_HOST:-192.168.1.40}"
NRO="$HOME/fnv/nro/b75/nvswitch-b.nro"
if [ $# -gt 0 ] && { [ "$1" = "-" ] || [ -f "$1" ]; }; then NRO="$1"; shift; fi
RESUMEN="$HOME/fnv/medidas/s6b-resumen.txt"

# nombre | modo (recorrido o pipboy) | entorno extra (separado por espacios)
CORRIDAS=(
  "arranque1|recorrido|"                                   # la caché de shaders se rehace (uam nuevo): tirones
  "arranque2|recorrido|"                                   # caché caliente: contra la base 66 (15,9 / 16,9)
  "f447-1|recorrido|NVSW_UAM_FLAGS=447"                    # pases de banjo-nx: la primera rehace su caché
  "f447-2|recorrido|NVSW_UAM_FLAGS=447"
  "pip-base|pipboy|NV_B_GPU_TIEMPOS=1"                     # GPU por pasada en el Pip-Boy (antes ~153 ms)
  "pip-f447|pipboy|NV_B_GPU_TIEMPOS=1 NVSW_UAM_FLAGS=447"
  "pip-compresion|pipboy|NV_B_GPU_TIEMPOS=1 NVSW_COMPRESION=1"
  "pip-aniso4|pipboy|NV_B_GPU_TIEMPOS=1 NVSW_ANISO_MAX=4"
  "ao|recorrido|NV_AO=1"                                   # oclusión ambiental: mirar las capturas
  "bind-todo|recorrido|NVSW_BIND_DIFF=0"                   # E4b apagado, contra arranque2
)

home_libre() {
  local cap="$HOME/fnv/medidas/s6b-home.jpg"
  python3 - "$HERE" "$cap" <<'PY'
import sys, pathlib
sys.path.insert(0, sys.argv[1])
import sysagent, corrida
r = sysagent.cmd("applicationStatus") or ""
if "running=1" in r:
    print("HOME ocupado: hay una aplicación abierta"); sys.exit(1)
sysagent.screen(sys.argv[2])
if not corrida.home_libre(pathlib.Path(sys.argv[2])):
    print("HOME ocupado: «nv-rs switch B» no está primera o hay algo encima (ver " + sys.argv[2] + ")"); sys.exit(1)
print("HOME libre")
PY
}

subir() {
  python3 - "$1" <<'PY'
import ftplib, hashlib, io, os, sys
nro = open(sys.argv[1], "rb").read(); h = hashlib.sha256(nro).hexdigest()
for destino in ("/switch/nv-rs-switch/nvswitch-b.nro", "/switch/nv-rs-switch/nvswitch.nro"):
    f = ftplib.FTP(); f.connect(os.environ["SYSAGENT_HOST"], 6001, timeout=120); f.login()
    f.storbinary("STOR " + destino, io.BytesIO(nro)); b = io.BytesIO(); f.retrbinary("RETR " + destino, b.write); f.quit()
    ok = hashlib.sha256(b.getvalue()).hexdigest() == h
    print(destino, h[:16], "verificado" if ok else "NO COINCIDE")
    if not ok: sys.exit(1)
PY
}

home_libre || exit 1
if [ "$NRO" != "-" ]; then
  echo "== subiendo $NRO"; subir "$NRO" || { echo "la subida no verificó: no se mide"; exit 1; }
fi
echo "== sesión 6b $(date '+%d/%m %H:%M')" >> "$RESUMEN"
for c in "${CORRIDAS[@]}"; do
  IFS='|' read -r nombre modo extra <<< "$c"
  if [ $# -gt 0 ] && ! printf '%s\n' "$@" | grep -qx "$nombre"; then continue; fi
  home_libre || { echo "== sesión detenida antes de $nombre" | tee -a "$RESUMEN"; exit 1; }
  echo "== $nombre ($modo) ${extra}"
  if [ "$modo" = pipboy ]; then
    PIPBOY=1 "$HERE/medir.sh" "s6b-$nombre" $extra 2>&1 | tee "$HOME/fnv/medidas/s6b-$nombre.salida" | tail -6
  else
    RECORRIDO=1 "$HERE/medir.sh" "s6b-$nombre" $extra 2>&1 | tee "$HOME/fnv/medidas/s6b-$nombre.salida" | tail -6
  fi
  {
    echo "-- $nombre: ${extra:-entorno base}"
    tail -3 "$HOME/fnv/medidas/s6b-$nombre.salida"
    grep -h "etapas sin naga\|pipelines atados\|scene light" "$HOME/fnv/medidas/s6b-$nombre/log.txt" 2>/dev/null | tail -3
  } >> "$RESUMEN"
  sleep 20
done
echo "== fin $(date '+%H:%M')" | tee -a "$RESUMEN"
