#!/usr/bin/env bash
# medir.sh SALIDA [LÍNEA_DE_ENTORNO...] — escena fija de punta a punta (14/12, bloque 30).
# Sube el entorno base (perf/entorno-base.txt) más las líneas extra, abre «nv-rs switch B» (tiene
# que estar seleccionada en el HOME: mirar antes con sysagent.screen), Continue, 180 s quieto,
# cierra, baja los logs a ~/fnv/medidas/SALIDA, vuelve a dejar el entorno base y dice las medianas.
# Con PERFIL=1 además corta perfil-host.txt a los 10 s y a los 100 s de estar en el mundo (espera
# a que perf.txt pase de 600 draws por frame: antes el corte A caía en la carga de la partida).
set -u -o pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
export SYSAGENT_HOST="${SYSAGENT_HOST:-192.168.1.37}"
D="$HOME/fnv/medidas/$1"; shift; mkdir -p "$D"
# RECORRIDO=juego (bloque 76): el recorrido lo hace el propio juego (NVSW_RECORRIDO), sin órdenes por red.
[ "${RECORRIDO:-0}" = juego ] && set -- "$@" NVSW_RECORRIDO=1
BASE="$HERE/perf/entorno-base.txt"
INI="${INI:-$HERE/../config/Fallout-switch-sd.ini}"
python3 - "$BASE" "$@" <<'PY'
import ftplib,io,os,sys
e=open(sys.argv[1]).read().rstrip('\n')+'\n'+''.join(l+'\n' for l in sys.argv[2:])
f=ftplib.FTP();f.connect(os.environ['SYSAGENT_HOST'],6001,timeout=60);f.login()
f.storbinary('STOR /switch/nv-rs-switch/entorno.txt',io.BytesIO(e.encode())); f.quit()
print('entorno:', e.strip().replace('\n',' '))
PY
python3 "$HERE/corrida.py" "$D" --ini "$INI" --pasos preparar,lanzar,menu,continuar 2>&1 | tail -4 | cut -c1-200
st=${PIPESTATUS[0]}
if [ "$st" -eq 0 ]; then
  sleep 12
  if [ "${PERFIL:-0}" = 1 ]; then
    python3 - "$D" <<'PY'
import ftplib,io,os,sys,time
D=sys.argv[1]; ip=os.environ['SYSAGENT_HOST']
def get(n):
    f=ftplib.FTP();f.connect(ip,6001,timeout=30);f.login(); b=io.BytesIO()
    try: f.retrbinary('RETR /switch/nv-rs-switch/'+n,b.write)
    except Exception: pass
    f.quit(); return b.getvalue()
import re
t0=time.time()
while time.time()-t0<300:
    d=[float(x) for x in re.findall(r'([\d.]+) draws por frame',get('perf.txt').decode('latin1'))]
    if d and d[-1]>600: break
    time.sleep(10)
print('mundo a los %.0f s'%(time.time()-t0))
time.sleep(10); open(D+'/perfil-A.txt','wb').write(get('perfil-host.txt')); print('corte A')
time.sleep(90); open(D+'/perfil-B.txt','wb').write(get('perfil-host.txt')); print('corte B')
PY
    python3 "$HERE/corrida.py" "$D" --pasos quieto,cerrar --quieto 60 2>&1 | grep -E 'crash|cerró|bajado|desconocida'
  else
    if [ "${PIPBOY:-0}" = 1 ]; then
      # Pip-Boy (16/12, plan 6b): 40 s en el mundo, abre el Pip-Boy (PIPBOY_BOTON, A como en pipboy-fps.sh), 60 s,
      # con capturas antes y después y los FPS de cada parte en pipboy.txt. Con NV_B_GPU_TIEMPOS=1 en el entorno, el
      # tiempo de GPU por pasada y los shaders caros quedan en el log y en gpu-shaders.txt.
      HERE_PY="$HERE" python3 - "$D" "${PIPBOY_BOTON:-A}" <<'PY'
import ftplib,io,os,re,sys,time
sys.path.insert(0, os.environ["HERE_PY"]); import sysagent
D,B=sys.argv[1],sys.argv[2]; ip=os.environ['SYSAGENT_HOST']
def get(n):
    f=ftplib.FTP();f.connect(ip,6001,timeout=30);f.login(); b=io.BytesIO()
    try: f.retrbinary('RETR /switch/nv-rs-switch/'+n,b.write)
    except Exception: pass
    f.quit(); return b.getvalue().decode('latin1')
def tramos(): return [float(x) for x in re.findall(r'frame \d+: ([\d.]+) FPS',get('perf.txt'))]
t0=time.time()
while time.time()-t0<300:
    d=[float(x) for x in re.findall(r'([\d.]+) draws por frame',get('perf.txt'))]
    if d and d[-1]>300: break
    time.sleep(10)
time.sleep(10); n0=len(tramos()); time.sleep(40); mundo=tramos()[n0:]
sysagent.screen(D+'/mundo.jpg')
sysagent.cmd('click '+B); time.sleep(10)
sysagent.screen(D+'/pipboy-abierto.jpg')
n1=len(tramos()); time.sleep(60); pip=tramos()[n1:]
sysagent.screen(D+'/pipboy-fin.jpg')
sysagent.cmd('click B'); time.sleep(3)
med=lambda v: sorted(v)[len(v)//2] if v else 0
r=f"mundo {med(mundo):.1f} FPS {mundo}\npipboy {med(pip):.1f} FPS {pip}\n"
open(D+'/pipboy.txt','w').write(r); print(r.strip())
PY
      python3 "$HERE/corrida.py" "$D" --pasos cerrar 2>&1 | grep -E 'crash|cerró|bajado|desconocida'
    elif [ "${RECORRIDO:-0}" = 1 ]; then
      # Recorrido fijo (16/12): el personaje camina y gira la cámara en un ciclo igual en cada corrida, para no medir
      # sólo la escena quieta (el viento de esa vista pesaba de más). Corre en paralelo al paso «quieto».
      HERE_PY="$HERE" python3 - <<'PY' &
import sys,time
import os; sys.path.insert(0, os.environ["HERE_PY"])
import sysagent
t0=time.time()
try:
    while time.time()-t0<170:
        # Ida y vuelta (3 s y 3 s: no se aleja ni queda contra una pared) y después gira la vista.
        sysagent.cmd("setStick LEFT 0x0 0x7FFF"); time.sleep(3)
        sysagent.cmd("setStick LEFT 0x0 -0x8000"); time.sleep(3)
        sysagent.cmd("setStick LEFT 0x0 0x0")
        sysagent.cmd("setStick RIGHT 0x4000 0x0"); time.sleep(1.2)
        sysagent.cmd("setStick RIGHT 0x0 0x0"); time.sleep(0.5)
finally:
    sysagent.cmd("setStick LEFT 0x0 0x0"); sysagent.cmd("setStick RIGHT 0x0 0x0")
PY
      MOV=$!
    fi
    python3 "$HERE/corrida.py" "$D" --pasos quieto,cerrar --quieto 180 2>&1 | grep -E 'crash|cerró|bajado|desconocida'
    [ -n "${MOV:-}" ] && wait $MOV
  fi
else
  echo "no llegó al mundo ($st)"; python3 "$HERE/corrida.py" "$D" --pasos cerrar 2>&1 | tail -1
fi
python3 - "$BASE" <<'PY'
import ftplib,os,sys
f=ftplib.FTP();f.connect(os.environ['SYSAGENT_HOST'],6001,timeout=60);f.login()
f.storbinary('STOR /switch/nv-rs-switch/entorno.txt',open(sys.argv[1],'rb')); f.quit(); print('entorno base restaurado')
PY
grep -E 'build del parche|\[typed\]' "$D/log.txt" "$D/stderr.txt" 2>/dev/null | cut -d: -f2- | sort -u | head -20
echo "abort: $(grep -c 'abort()' "$D/log.txt" 2>/dev/null)"
python3 "$HERE/perf/medianas.py" "$D/perf.txt" "$(basename "$D")"
