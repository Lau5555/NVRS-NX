#!/bin/bash
# pipboy-fps.sh a|b SALIDA [BOTON]: pone la variante en el forwarder, abre, carga «Continue», mide 40 s
# quieto en el mundo, aprieta BOTON (el Pip-Boy, A por omisión), mide 40 s, cierra y devuelve la A.
# Deja perf.txt, log.txt y capturas en build/console/SALIDA. No toca entorno.txt ni las partidas.
cd $NVRS_ROOT/nv-rs-switch
export SYSAGENT_HOST=192.168.0.10
V=$1; C=build/console/$2; B=${3:-A}; mkdir -p $C
scripts/perf/forwarder.sh $V || exit 1
python3 - <<'P'
import ftplib
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=60);f.login()
for n in ('log.txt','perf.txt','start.txt','stderr.txt'):
    try: f.delete('/switch/nv-rs-switch/'+n)
    except Exception: pass
f.quit()
P
timeout 600 python3 scripts/corrida.py $2 --pasos lanzar,menu,continuar 2>&1 | tail -2 | cut -c1-160
sleep 4; timeout 20 python3 scripts/sysagent.py cmd "click B" >/dev/null
python3 - $C $B <<'PY'
import ftplib,io,re,sys,time,subprocess
C,B=sys.argv[1],sys.argv[2]
def get(n):
    f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=30);f.login()
    b=io.BytesIO()
    try: f.retrbinary('RETR /switch/nv-rs-switch/'+n,b.write)
    except Exception: pass
    f.quit(); return b.getvalue().decode('latin1')
def tramos(p): return [(int(n),float(x)) for n,x in re.findall(r'frame (\d+): ([\d.]+) FPS',p)]
def sh(*a): subprocess.run(['timeout','60','python3','scripts/sysagent.py',*a],capture_output=True)
t0=time.time()
while time.time()-t0<300:
    d=[float(x) for x in re.findall(r'([\d.]+) draws por frame',get('perf.txt'))]
    if d and d[-1]>600: break
    time.sleep(10)
print('mundo a los %.0f s'%(time.time()-t0)); time.sleep(20)
n0=len(tramos(get('perf.txt'))); time.sleep(40)
p=get('perf.txt'); mundo=[x for _,x in tramos(p)[n0:]]
sh('screen',C+'/mundo.jpg')
sh('cmd','click '+B); time.sleep(8)
n1=len(tramos(get('perf.txt'))); time.sleep(40)
p=get('perf.txt'); menu=[x for _,x in tramos(p)[n1:]]
sh('screen',C+'/pipboy.jpg')
open(C+'/perf.txt','w').write(p); open(C+'/log.txt','w').write(get('log.txt'))
m=lambda v: sum(v)/len(v) if v else 0
print('mundo  FPS', [round(x,1) for x in mundo], 'media %.2f'%m(mundo))
print('pipboy FPS', [round(x,1) for x in menu], 'media %.2f'%m(menu))
PY
S=scripts/sysagent.py; timeout 20 python3 $S cmd "click HOME" >/dev/null; sleep 3; timeout 20 python3 $S cmd "click X" >/dev/null; sleep 2; timeout 20 python3 $S cmd "click A" >/dev/null; sleep 6
timeout 30 python3 $S cmd applicationStatus | grep -o 'running=[01]'
scripts/perf/forwarder.sh a
