#!/usr/bin/env bash
# corrida-perfil.sh SALIDA INI : perfil de 90 s quieto en el mundo (dos cortes restados)
set -u
cd $NVRS_ROOT
export SYSAGENT_HOST=192.168.0.10
D=$1; INI=$2; C=nv-rs-switch/build/console/$D; S=$NVRS_ROOT/nv-rs-switch/scripts/perf
printf 'DKP_CHUNK_POOL=128\nDKP_SUBMIT_UNLOCKED=1\nNV_NATIVE_DRAW=1\nNVSW_PERFIL_HOST=1\nNVSW_PERFIL_COMPLETO=5\n' > $S/entorno.txt
python3 - $S/entorno.txt <<'PY'
import ftplib,sys
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=30);f.login()
f.storbinary('STOR /switch/nv-rs-switch/entorno.txt',open(sys.argv[1],'rb')); f.quit()
PY
timeout 900 python3 nv-rs-switch/scripts/corrida.py $D --ini $INI --pasos preparar,lanzar,menu,continuar | tail -2
mkdir -p $C
python3 - $C <<'PY'
import ftplib,io,re,sys,time
C=sys.argv[1]
def get(n):
    f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=30);f.login()
    b=io.BytesIO()
    try: f.retrbinary('RETR /switch/nv-rs-switch/'+n,b.write)
    except Exception: pass
    f.quit(); return b.getvalue()
t0=time.time()
while time.time()-t0<300:
    p=get('perf.txt').decode('latin1')
    d=[float(x) for x in re.findall(r'([\d.]+) draws por frame',p)]
    if d and d[-1]>600: break
    time.sleep(10)
print('mundo a los %.0f s'%(time.time()-t0)); time.sleep(10)
open(C+'/perfil-A.txt','wb').write(get('perfil-host.txt')); print('corte A')
time.sleep(90)
open(C+'/perfil-B.txt','wb').write(get('perfil-host.txt')); print('corte B')
PY
timeout 600 python3 nv-rs-switch/scripts/corrida.py $D --pasos cerrar | tail -1
python3 $S/resta.py $C/perfil-A.txt $C/perfil-B.txt $C/perfil-D.txt
cp nv-rs-switch/build/${ELF:-nvhost-a13.elf} $C/nvhost.elf
python3 $PORT_ANTERIOR/nv-rs-deko3d/scripts/perfil_host.py $C/perfil-D.txt $C/nvhost.elf 40 > $C/res-D.txt
head -3 $C/res-D.txt
