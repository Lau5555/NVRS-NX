#!/usr/bin/env bash
# Escena fija automática (2/12/2026, Claude): escena.sh SALIDA [entorno.txt|-] [ini]
# Sube entorno.txt (o lo borra con -), corre corrida.py (Continue, 180 s quieto) y dice las medianas.
set -u
ORIG=$PWD
cd "$(dirname "$0")/../.."
D=$1; ENV=${2:--}; [ "$ENV" != - ] && ENV=$(realpath "$ENV"); INI=${3:-nv-rs-switch/config/Fallout-switch.ini}
python3 - "$ENV" <<'PY'
import ftplib,io,sys
f=ftplib.FTP(); f.connect('192.168.0.10',6001,timeout=20); f.login()
p='/switch/nv-rs-switch/entorno.txt'
if sys.argv[1]=='-':
    try: f.delete(p)
    except Exception: pass
else:
    f.storbinary('STOR '+p, open(sys.argv[1],'rb'))
f.quit()
PY
timeout 900 python3 nv-rs-switch/scripts/corrida.py "$D" --ini "$INI" --pasos preparar,lanzar,menu,continuar | tail -2 || exit 1
sleep 12
timeout 900 python3 nv-rs-switch/scripts/corrida.py "$D" --pasos quieto,cerrar --quieto 180 | grep -E 'crash|cerró|bajado' 
C=nv-rs-switch/build/console/$D
grep -E 'build del parche|bloque 113: entorno' "$C/log.txt"
echo "abort: $(grep -c 'abort()' "$C/log.txt")"
python3 - "$C/perf.txt" "$D" <<'PY'
import re,sys,statistics as st
rows=[]
for l in open(sys.argv[1],errors='replace'):
    m=re.search(r'frame (\d+): ([\d.]+) FPS medios, ([\d.]+) ms por frame \(peor ([\d.]+) ms\).*?logica ([\d.]+).*?([\d.]+) draws por frame',l)
    if m and float(m.group(6))>100 and float(m.group(4))<1500: rows.append((float(m.group(2)),float(m.group(3)),float(m.group(5)),float(m.group(6))))
if rows: print(f"{sys.argv[2]}: {len(rows)} tramos | {st.median([r[0] for r in rows]):.1f} FPS | {st.median([r[1] for r in rows]):.0f} ms | lógica {st.median([r[2] for r in rows]):.0f} | draws {st.median([r[3] for r in rows]):.0f}")
else: print(sys.argv[2]+": sin tramos en el mundo")
PY
