#!/bin/bash
# forwarder.sh a|b: pone la A (build/nvswitch-a24.nro, o NRO_A=...) o la B (build/nvswitch-b.nro) como
# /switch/nv-rs-switch/nvswitch.nro, el que lanza el forwarder. Con el juego cerrado y SHA verificado.
cd $NVRS_ROOT/nv-rs-switch
export SYSAGENT_HOST=192.168.0.10
case "$1" in a) F="${NRO_A:-build/nvswitch-a24.nro}";; b) F=build/nvswitch-b.nro;; *) echo "uso: $0 a|b"; exit 2;; esac
st=$(timeout 30 python3 scripts/sysagent.py cmd applicationStatus | grep -o 'running=[01]')
[ "$st" = "running=0" ] || { echo "juego abierto ($st): no cambio"; exit 1; }
timeout 900 python3 - "$F" <<'P' || exit 1
import ftplib,io,hashlib,sys
data=open(sys.argv[1],'rb').read()
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=120);f.login()
f.storbinary('STOR /switch/nv-rs-switch/nvswitch.nro',io.BytesIO(data))
b=io.BytesIO(); f.retrbinary('RETR /switch/nv-rs-switch/nvswitch.nro',b.write); f.quit()
ok=b.getvalue()==data
print('forwarder ->', sys.argv[1], hashlib.sha256(data).hexdigest()[:16], 'IGUAL' if ok else 'DISTINTO')
raise SystemExit(0 if ok else 1)
P
