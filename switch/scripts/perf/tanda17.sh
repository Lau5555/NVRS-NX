#!/bin/bash
# tanda17.sh: sube build/nvswitch-a.nro (con el juego cerrado) y mide 4 entornos en la escena fija.
cd $NVRS_ROOT
export SYSAGENT_HOST=192.168.0.10
st=$(timeout 30 python3 nv-rs-switch/scripts/sysagent.py cmd applicationStatus | grep -o 'running=[01]')
[ "$st" = "running=0" ] || { echo "juego abierto ($st): no subo"; exit 1; }
timeout 900 python3 - <<'P' || exit 1
import ftplib,io,hashlib
data=open('nv-rs-switch/build/nvswitch-a.nro','rb').read()
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=120);f.login()
f.storbinary('STOR /switch/nv-rs-switch/nvswitch.nro',io.BytesIO(data))
b=io.BytesIO(); f.retrbinary('RETR /switch/nv-rs-switch/nvswitch.nro',b.write); f.quit()
ok=b.getvalue()==data
print('subido', hashlib.sha256(data).hexdigest()[:16], 'IGUAL' if ok else 'DISTINTO')
raise SystemExit(0 if ok else 1)
P
S=$NVRS_ROOT/nv-rs-switch/scripts/perf/escena-fps.sh
for spec in "p17a|" "p17b|NV_SETUP_CACHE=1\nNV_WGPU_SORT_DRAWS=1" "p17c|NV_SETUP_CACHE=1\nNV_WGPU_SORT_DRAWS=1\nNV_PAR_TASKS=3" "p17d|NV_SETUP_CACHE=1\nNV_WGPU_SORT_DRAWS=1\nNV_PAR_TASKS=3\nNV_PAR_RENDER=1\nNV_PAR_BONES=1"; do
  n=${spec%%|*}; e=${spec#*|}
  echo "== $n $(date +%T)"; $S $n "$e" 2>&1 | grep -E 'FPS por tramo|mundo a|entorno:|abort|error' | cut -c1-220
  sleep 20
done
echo "fin $(date +%T)"
