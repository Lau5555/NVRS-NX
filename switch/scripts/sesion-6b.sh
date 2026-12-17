#!/usr/bin/env bash
# sesion-6b.sh [-] [corrida...] — la sesión de consola del plan 6b (bloques 70–86), de una vez y sin ráfagas.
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
for b in b66 b78f b86; do [ -f "$HOME/fnv/nro/$b/nvswitch-b.nro" ] || { echo "falta ~/fnv/nro/$b/nvswitch-b.nro"; exit 1; }; done
RESUMEN="$HOME/fnv/medidas/s6b-resumen.txt"

# nombre | modo | NRO | entorno extra (separado por espacios). Modos: quieto (la escena fija, ~1 % de ruido: para
# comparar), recorrido (bloque 76: lo hace el juego, NVSW_RECORRIDO) y pipboy.
# Reglas de renut (docs/porting-a-360-game-prompt.md): control de la misma sesión en orden ABBA (la consola
# deriva entre sesiones), la primera corrida de una caché de shaders nueva no cuenta, FPS sin instrumentar.
# El 66 no tiene el recorrido desde el juego: el ABBA contra él va quieto.
CORRIDAS=(
  "arranque|quieto|b86|"                                    # calienta la caché nueva (uam de renut): no cuenta
  "base66-1|quieto|b66|"                                    # ABBA 66/86/86/66: el 6b entero contra su base
  "b86-1|quieto|b86|"
  "b86-2|quieto|b86|"
  "base66-2|quieto|b66|"
  "b78f-1|quieto|b78f|"                                      # bloques 79–85 juntos (reescrituras chicas): ABBA 78f/86/86/78f (78f: el 78 con el arreglo del uam del 86)
  "b86-3|quieto|b86|"
  "b86-4|quieto|b86|"
  "b78f-2|quieto|b78f|"
  "prio-2c-1|quieto|b86|NVSW_PRIORIDADES=nv-render=2c,nv-wgpu-submit=2c"   # bloque 78: render y cola a la del principal
  "prio-2b-1|quieto|b86|NVSW_PRIORIDADES=nv-render=2b,nv-wgpu-submit=2b"   # bloque 78: por encima del principal (masseffect)
  "prio-base|quieto|b86|"                                   # control del medio (ABBA con b86-1/2)
  "prio-2b-2|quieto|b86|NVSW_PRIORIDADES=nv-render=2b,nv-wgpu-submit=2b"
  "prio-2c-2|quieto|b86|NVSW_PRIORIDADES=nv-render=2c,nv-wgpu-submit=2c"
  "extremos-1|quieto|b86|CAPTURAS=extremos"                # sin capturas en medio: contra b86-1/2 (costo del pixelPeek)
  "rec-1|recorrido|b86|"                                    # el recorrido del juego: ¿dos iguales dan lo mismo?
  "rec-2|recorrido|b86|"
  "rec-prio|recorrido|b86|NVSW_PRIORIDADES=nv-render=2c,nv-wgpu-submit=2c"  # bloque 78 andando (pasar a 2b si 2b ganó quieto)
  "f447-0|quieto|b86|NVSW_UAM_FLAGS=447"                   # calienta la caché de 447: no cuenta
  "f447-1|quieto|b86|NVSW_UAM_FLAGS=447"
  "bind-todo|quieto|b86|NVSW_BIND_DIFF=0"                  # E4b apagado
  "f447-2|quieto|b86|NVSW_UAM_FLAGS=447"
  "extremos-2|quieto|b86|CAPTURAS=extremos"
  "pip-base|pipboy|b86|"                                    # FPS del Pip-Boy sin timestamps (antes ~6,5 FPS)
  "pip-f447|pipboy|b86|NVSW_UAM_FLAGS=447"
  "pip-compresion|pipboy|b86|NVSW_COMPRESION=1"
  "pip-aniso4|pipboy|b86|NVSW_ANISO_MAX=4"
  "pip-tiempos|pipboy|b86|NV_B_GPU_TIEMPOS=1"               # sólo para repartir la GPU: los timestamps por dibujo frenan
  "ao|recorrido|b86|NV_AO=1"                                # oclusión ambiental: mirar las capturas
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
    grep -h "etapas sin naga\|pipelines atados\|scene light\|bloque 78" "$HOME/fnv/medidas/s6b-$nombre/log.txt" 2>/dev/null | tail -3
  } >> "$RESUMEN"
  sleep 20
done
echo "== fin $(date '+%H:%M')" | tee -a "$RESUMEN"
