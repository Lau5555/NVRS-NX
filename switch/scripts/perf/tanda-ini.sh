#!/bin/bash
# tanda-ini.sh: mide variantes de Fallout.ini en la escena fija y deja el INI base en la SD.
cd $NVRS_ROOT
sube() { timeout 120 python3 -c "
import ftplib,io,sys
f=ftplib.FTP();f.connect('192.168.0.10',6001,timeout=60);f.login()
f.storbinary('STOR /switch/nv-rs-switch/Fallout-switch.ini',open(sys.argv[1],'rb')); f.quit(); print('ini',sys.argv[1])" "$1"; }
E='NV_SETUP_CACHE=1\nNV_WGPU_SORT_DRAWS=1'
for v in ai hilos audio; do
  echo "== p18$v $(date +%T)"; sube nv-rs-switch/build/Fallout-switch-$v.ini
  $NVRS_ROOT/nv-rs-switch/scripts/perf/escena-fps.sh p18$v "$E" 2>&1 | grep -E 'FPS por tramo|mundo a|abort|error' | cut -c1-220
  grep -ciE 'abort\(\)|PÁNICO' nv-rs-switch/build/console/p18$v/*.txt 2>/dev/null | grep -v ':0' 
  sleep 20
done
sube nv-rs-switch/config/Fallout-switch.ini
echo "fin $(date +%T)"
