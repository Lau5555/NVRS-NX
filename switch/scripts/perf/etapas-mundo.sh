#!/bin/bash
# etapas-mundo.sh a|b SALIDA "EXTRA": entorno base + NV_STAGE_TIME/NV_FRAME_LOG + EXTRA, abre la variante,
# carga «Continue», deja 60 s quieto en el mundo, baja frames.tsv/log/perf/draw.txt, cierra, y devuelve
# el entorno base y la A al forwarder.
cd $NVRS_ROOT/nv-rs-switch
export SYSAGENT_HOST=192.168.0.10
V=$1; C=build/console/$2; mkdir -p $C
{ cat build/entorno-base.txt; echo NV_STAGE_TIME=1; echo NV_FRAME_LOG=sdmc:/switch/nv-rs-switch/frames.tsv; printf '%b\n' "$3"; } | grep -v '^$' > $C/entorno.txt
scripts/perf/forwarder.sh $V || exit 1
python3 - $C <<'P'
import ftplib,sys
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=60);f.login()
f.storbinary('STOR /switch/nv-rs-switch/entorno.txt',open(sys.argv[1]+'/entorno.txt','rb'))
for n in ('log.txt','perf.txt','start.txt','stderr.txt','frames.tsv','draw.txt'):
    try: f.delete('/switch/nv-rs-switch/'+n)
    except Exception: pass
f.quit()
P
timeout 600 python3 scripts/corrida.py $2 --pasos lanzar,menu,continuar 2>&1 | tail -2 | cut -c1-160
sleep 4; timeout 20 python3 scripts/sysagent.py cmd "click B" >/dev/null
python3 - $C <<'PY'
import ftplib,io,re,sys,time
C=sys.argv[1]
def get(n):
    f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=60);f.login()
    b=io.BytesIO()
    try: f.retrbinary('RETR /switch/nv-rs-switch/'+n,b.write)
    except Exception: pass
    f.quit(); return b.getvalue()
t0=time.time()
while time.time()-t0<300:
    d=[float(x) for x in re.findall(r'([\d.]+) draws por frame',get('perf.txt').decode('latin1'))]
    if d and d[-1]>600: break
    time.sleep(10)
print('mundo a los %.0f s'%(time.time()-t0)); time.sleep(60)
for n in ('frames.tsv','perf.txt','log.txt','draw.txt'):
    open(C+'/'+n,'wb').write(get(n))
fps=[float(x) for x in re.findall(r'frame \d+: ([\d.]+) FPS',open(C+'/perf.txt',encoding='latin1').read())]
print('FPS:',fps[-4:])
PY
timeout 60 python3 scripts/sysagent.py screen $C/mundo.jpg >/dev/null 2>&1
S=scripts/sysagent.py; timeout 20 python3 $S cmd "click HOME" >/dev/null; sleep 3; timeout 20 python3 $S cmd "click X" >/dev/null; sleep 2; timeout 20 python3 $S cmd "click A" >/dev/null; sleep 6
timeout 30 python3 $S cmd applicationStatus | grep -o 'running=[01]'
python3 - <<'P'
import ftplib
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=60);f.login()
f.storbinary('STOR /switch/nv-rs-switch/entorno.txt',open('build/entorno-base.txt','rb'))
try: f.delete('/switch/nv-rs-switch/frames.tsv')
except Exception: pass
f.quit(); print('entorno base repuesto')
P
scripts/perf/forwarder.sh a
