#!/usr/bin/env bash
# sesion-6b.sh [-] [corrida...] — la sesión de consola del plan 6b (bloques 70–76), de una vez y sin ráfagas.
#   Cada corrida dice qué NRO usa (~/fnv/nro/<bNN>/nvswitch-b.nro) y se sube sólo cuando cambia, con el SHA
#   verificado. "-" como primer argumento: no subir nada (se mide lo que ya está en la SD).
#   corridas: las de la lista de abajo por nombre (por omisión, todas en orden).
# Antes de cada corrida mira el HOME (captura + corrida.home_libre): si el juego está abierto o la tarjeta de
# «nv-rs switch B» no está primera, se detiene (el usuario puede estar usando la consola). Cada corrida es un
# medir.sh con capturas; todo queda en ~/fnv/medidas/s6b-<nombre>/ y el resumen en ~/fnv/medidas/s6b-resumen.txt.
set -u -o pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
export SYSAGENT_HOST="${SYSAGENT_HOST:-192.168.1.40}"
SUBIR=1
if [ $# -gt 0 ] && [ "$1" = "-" ]; then SUBIR=0; shift; fi
for b in b66 b76; do [ -f "$HOME/fnv/nro/$b/nvswitch-b.nro" ] || { echo "falta ~/fnv/nro/$b/nvswitch-b.nro"; exit 1; }; done
RESUMEN="$HOME/fnv/medidas/s6b-resumen.txt"

# nombre | modo | NRO | entorno extra (separado por espacios). Modos: quieto (la escena fija, ~1 % de ruido: para
# comparar), recorrido (bloque 76: lo hace el juego, NVSW_RECORRIDO) y pipboy.
# Reglas de renut (docs/porting-a-360-game-prompt.md): control de la misma sesión en orden ABBA (la consola
# deriva entre sesiones), la primera corrida de una caché de shaders nueva no cuenta, FPS sin instrumentar.
# El 66 no tiene el recorrido desde el juego: el ABBA contra él va quieto.
CORRIDAS=(
  "arranque|quieto|b76|"                                    # calienta la caché nueva (uam de renut): no cuenta
  "base66-1|quieto|b66|"                                    # ABBA 66/76/76/66: el 6b entero contra su base
  "b76-1|quieto|b76|"
  "b76-2|quieto|b76|"
  "base66-2|quieto|b66|"
  "extremos-1|quieto|b76|CAPTURAS=extremos"                # sin capturas en medio: contra b76-1/2 (costo del pixelPeek)
  "rec-1|recorrido|b76|"                                    # el recorrido del juego: ¿dos iguales dan lo mismo?
  "rec-2|recorrido|b76|"
  "f447-0|quieto|b76|NVSW_UAM_FLAGS=447"                   # calienta la caché de 447: no cuenta
  "f447-1|quieto|b76|NVSW_UAM_FLAGS=447"
  "bind-todo|quieto|b76|NVSW_BIND_DIFF=0"                  # E4b apagado
  "f447-2|quieto|b76|NVSW_UAM_FLAGS=447"
  "extremos-2|quieto|b76|CAPTURAS=extremos"
  "pip-base|pipboy|b76|"                                    # FPS del Pip-Boy sin timestamps (antes ~6,5 FPS)
  "pip-f447|pipboy|b76|NVSW_UAM_FLAGS=447"
  "pip-compresion|pipboy|b76|NVSW_COMPRESION=1"
  "pip-aniso4|pipboy|b76|NVSW_ANISO_MAX=4"
  "pip-tiempos|pipboy|b76|NV_B_GPU_TIEMPOS=1"               # sólo para repartir la GPU: los timestamps por dibujo frenan
  "ao|recorrido|b76|NV_AO=1"                                # oclusión ambiental: mirar las capturas
)
# Reglas de renut (docs/porting-a-360-game-prompt.md): control de la misma sesión en orden ABBA (la consola
# deriva entre sesiones), la primera corrida de una caché de shaders nueva no cuenta, FPS sin instrumentar.
CORRIDAS=(
  "arranque|recorrido|b75|"                                 # calienta la caché nueva (uam de renut): no cuenta
  "base66-1|recorrido|b66|"                                 # ABBA 66/75/75/66: el 6b entero contra su base
  "b75-1|recorrido|b75|"
  "b75-2|recorrido|b75|"
  "base66-2|recorrido|b66|"
  "extremos-1|recorrido|b75|CAPTURAS=extremos"             # sin capturas en medio: contra b75-1/2 (costo del pixelPeek)
  "f447-0|recorrido|b75|NVSW_UAM_FLAGS=447"                # calienta la caché de 447: no cuenta
  "f447-1|recorrido|b75|NVSW_UAM_FLAGS=447"
  "bind-todo|recorrido|b75|NVSW_BIND_DIFF=0"               # E4b apagado
  "f447-2|recorrido|b75|NVSW_UAM_FLAGS=447"
  "extremos-2|recorrido|b75|CAPTURAS=extremos"
  "pip-base|pipboy|b75|"                                    # FPS del Pip-Boy sin timestamps (antes ~6,5 FPS)
  "pip-f447|pipboy|b75|NVSW_UAM_FLAGS=447"
  "pip-compresion|pipboy|b75|NVSW_COMPRESION=1"
  "pip-aniso4|pipboy|b75|NVSW_ANISO_MAX=4"
  "pip-tiempos|pipboy|b75|NV_B_GPU_TIEMPOS=1"               # sólo para repartir la GPU: los timestamps por dibujo frenan
  "ao|recorrido|b75|NV_AO=1"                                # oclusión ambiental: mirar las capturas
)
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
ACTUAL=""
echo "== sesión 6b $(date '+%d/%m %H:%M')" >> "$RESUMEN"
for c in "${CORRIDAS[@]}"; do
  IFS='|' read -r nombre modo nro extra <<< "$c"
  if [ $# -gt 0 ] && ! printf '%s\n' "$@" | grep -qx "$nombre"; then continue; fi
  home_libre || { echo "== sesión detenida antes de $nombre" | tee -a "$RESUMEN"; exit 1; }
  if [ "$SUBIR" = 1 ] && [ "$nro" != "$ACTUAL" ]; then
    echo "== subiendo $nro"; subir "$HOME/fnv/nro/$nro/nvswitch-b.nro" || { echo "la subida no verificó: no se mide" | tee -a "$RESUMEN"; exit 1; }
    ACTUAL="$nro"
  fi
  echo "== $nombre ($modo, $nro) ${extra}"
  CAP=todas; consola=""
  for v in $extra; do case "$v" in CAPTURAS=*) CAP="${v#CAPTURAS=}";; *) consola="$consola $v";; esac; done
  extra="$consola"
  if [ "$modo" = pipboy ]; then
    PIPBOY=1 "$HERE/medir.sh" "s6b-$nombre" $extra 2>&1 | tee "$HOME/fnv/medidas/s6b-$nombre.salida" | tail -6
  else
    R=0; [ "$modo" = recorrido ] && R=juego
    CAPTURAS="$CAP" RECORRIDO="$R" "$HERE/medir.sh" "s6b-$nombre" $extra 2>&1 | tee "$HOME/fnv/medidas/s6b-$nombre.salida" | tail -6
  fi
  {
    echo "-- $nombre ($nro): ${extra:-entorno base}"
    tail -3 "$HOME/fnv/medidas/s6b-$nombre.salida"
    grep -h "etapas sin naga\|pipelines atados\|scene light" "$HOME/fnv/medidas/s6b-$nombre/log.txt" 2>/dev/null | tail -3
  } >> "$RESUMEN"
  sleep 20
done
echo "== fin $(date '+%H:%M')" | tee -a "$RESUMEN"
