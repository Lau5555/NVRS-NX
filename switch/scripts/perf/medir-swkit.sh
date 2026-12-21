#!/bin/bash
# Freebuff ejecuta desde la PC. Una tanda en un directorio nuevo por invocación.
set -euo pipefail
umask 077
case "${1:-}" in
    b190|b191) version=$1 ;;
    *) echo 'Uso: medir-swkit.sh b190|b191 consola-libre' >&2; exit 2 ;;
esac
[[ ${2:-} == consola-libre ]] || { echo 'Falta aviso de consola libre' >&2; exit 2; }
: "${SWITCH_HOST:?Falta la IP local de la consola}"
scripts=$(cd "$(dirname "$0")" && pwd)
root="$HOME/fnv/medidas"
ref="$root/b190-20dic"
for name in cerrar-b.jpg suspendido-b.jpg referencia.jpg entorno.txt informe.py; do
    test -s "$ref/$name" || { echo "Falta $name" >&2; exit 1; }
done
work=$(mktemp -d "$root/freebuff-swkit-$version-XXXXXXXX")
echo "Tanda ${work##*/}"
cd "$work"
python3 -Bu "$scripts/abba_swkit.py" "$version" >ejecucion.log 2>&1 || {
    echo 'Tanda incompleta. Revisar la restauración y conservar los archivos.' >&2
    exit 1
}
grep -Fxq 'HOME, entorno y b176 verificados' ejecucion.log
python3 -B "$ref/informe.py" a1f a1m b1f b1m b2f b2m a2f a2m >resumen.txt
test "$(wc -l <resumen.txt)" = 8
cat resumen.txt
tail -1 ejecucion.log
