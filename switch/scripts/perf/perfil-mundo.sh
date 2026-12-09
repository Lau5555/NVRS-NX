#!/bin/bash
# perfil-mundo.sh SALIDA ELF: perfil del hilo 5 en el mundo (dos cortes a 90 s), con las pilas de sus esperas; cierra.
cd $NVRS_ROOT
export SYSAGENT_HOST=192.168.0.10
C=nv-rs-switch/build/console/$1; mkdir -p $C; S=$NVRS_ROOT/nv-rs-switch/scripts/perf
python3 - <<'P'
import ftplib,io
e=open('nv-rs-switch/build/entorno-base.txt').read().rstrip('\n')+'\nNVSW_PERFIL_HOST=1\nNVSW_PERFIL_COMPLETO=5\nNVSW_PERFIL_HILO=5\n'
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=60);f.login()
f.storbinary('STOR /switch/nv-rs-switch/entorno.txt',io.BytesIO(e.encode()))
for n in ('log.txt','perf.txt','perfil-host.txt','deko3d.log','stderr.txt','start.txt','audio.txt'):
    try: f.delete('/switch/nv-rs-switch/'+n)
    except Exception: pass
f.quit(); print('entorno con perfil del hilo 5')
P
timeout 400 python3 nv-rs-switch/scripts/corrida.py $1 --pasos lanzar,menu,continuar 2>&1 | tail -3 | cut -c1-200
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
open(C+'/perf.txt','wb').write(get('perf.txt'))
PY
timeout 300 python3 nv-rs-switch/scripts/corrida.py $1 --pasos cerrar 2>&1 | tail -2 | cut -c1-200
python3 - <<'P'
import ftplib
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=60);f.login()
f.storbinary('STOR /switch/nv-rs-switch/entorno.txt',open('nv-rs-switch/build/entorno-base.txt','rb')); f.quit(); print('entorno base restaurado')
P
python3 $S/resta.py $C/perfil-A.txt $C/perfil-B.txt $C/perfil-D.txt; cp nv-rs-switch/build/$2 $C/nvhost.elf; grep 'hilo 5 ' $C/perfil-D.txt
