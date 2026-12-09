#!/bin/bash
# sube-b.sh: sube build/nvswitch-b.nro como nvswitch-b.nro (con el juego cerrado) y verifica el SHA bajándolo.
cd $NVRS_ROOT
export SYSAGENT_HOST=192.168.0.10
st=$(timeout 30 python3 nv-rs-switch/scripts/sysagent.py cmd applicationStatus | grep -o 'running=[01]')
[ "$st" = "running=0" ] || { echo "juego abierto ($st): no subo"; exit 1; }
timeout 900 python3 - <<'P' || exit 1
import ftplib,io,hashlib
data=open('nv-rs-switch/build/nvswitch-b.nro','rb').read()
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=120);f.login()
f.storbinary('STOR /switch/nv-rs-switch/nvswitch-b.nro',io.BytesIO(data))
b=io.BytesIO(); f.retrbinary('RETR /switch/nv-rs-switch/nvswitch-b.nro',b.write); f.quit()
ok=b.getvalue()==data
print('subido', hashlib.sha256(data).hexdigest()[:16], 'IGUAL' if ok else 'DISTINTO')
raise SystemExit(0 if ok else 1)
P
