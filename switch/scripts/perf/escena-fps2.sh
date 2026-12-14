#!/bin/bash
# escena-fps.sh SALIDA "LINEAS EXTRA DE ENTORNO": entorno base + extra, abre, carga la partida, mide 90 s en el mundo, cierra.
cd $NVRS_ROOT
export SYSAGENT_HOST=192.168.0.10
C=nv-rs-switch/build/console/$1; mkdir -p $C
[ -n "$NOENV" ] || EXTRA="$2" python3 - <<'P'
import ftplib,io,os
e=open('nv-rs-switch/build/entorno-base.txt').read().rstrip('\n')+'\n'+os.environ['EXTRA'].replace('\\n','\n')+'\n'
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=60);f.login()
f.storbinary('STOR /switch/nv-rs-switch/entorno.txt',io.BytesIO(e.encode()))
for n in ('log.txt','perf.txt','perfil-host.txt','deko3d.log','stderr.txt','start.txt','audio.txt'):
    try: f.delete('/switch/nv-rs-switch/'+n)
    except Exception: pass
f.quit(); print('entorno:', e.replace('\n',' | '))
P
timeout 400 python3 nv-rs-switch/scripts/corrida.py $1 --pasos ${PASOS:-lanzar,menu,continuar} 2>&1 | tail -3 | cut -c1-200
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
print('mundo a los %.0f s'%(time.time()-t0)); time.sleep(100)
p=get('perf.txt'); open(C+'/perf.txt','wb').write(p)
fps=[float(x) for x in re.findall(r'frame \d+: ([\d.]+) FPS',p.decode('latin1'))]
print('FPS por tramo:',fps[-8:])
PY
timeout 60 python3 -c "
import ftplib,sys
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=30);f.login()
f.retrbinary('RETR /switch/nv-rs-switch/log.txt',open(sys.argv[1]+'/log-antes-de-cerrar.txt','wb').write); f.quit()" $C 2>&1 | tail -1
timeout 300 python3 nv-rs-switch/scripts/corrida.py $1 --pasos cerrar 2>&1 | tail -2 | cut -c1-200
python3 - <<'P'
import ftplib
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=60);f.login()
f.storbinary('STOR /switch/nv-rs-switch/entorno.txt',open('nv-rs-switch/build/entorno-base.txt','rb')); f.quit(); print('entorno base restaurado')
P
