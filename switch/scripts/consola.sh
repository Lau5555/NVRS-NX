#!/usr/bin/env bash
# consola.sh — transporte a la consola por FTP (sys-ftpd-light), sin depender de sys-autopilot.
#
# Copia del script del port anterior con las rutas del port nuevo. No escribe nada en
# la carpeta del port anterior: todo va a /switch/nv-rs-switch.
#
#   scripts/consola.sh preparar               # crea /switch/nv-rs-switch en la SD (MKD)
#   scripts/consola.sh estado                 # qué puerto contesta
#   scripts/consola.sh probar                 # qué credenciales de FTP entran
#   scripts/consola.sh ls [dir]               # lista la SD (dir por omisión: la carpeta del port)
#   scripts/consola.sh subir build/nvswitch.nro [remoto]
#   scripts/consola.sh bajar <remoto> [local]
#   scripts/consola.sh borrar <remoto>...
#   scripts/consola.sh sha <remoto>           # baja a /tmp y calcula el SHA-256
#   scripts/consola.sh limpiar                # borra los .txt de la corrida anterior
#
# Variables: IP=192.168.0.10  FTP_PORT=6001  FTP_USER=anonymous  FTP_PASS=
#            DIR=/switch/nv-rs-switch
set -u -o pipefail

IP=${IP:-192.168.0.10}
FTP_PORT=${FTP_PORT:-6001}
FTP_USER=${FTP_USER:-anonymous}
FTP_PASS=${FTP_PASS:-}
DIR=${DIR:-/switch/nv-rs-switch}
BASE="ftp://$IP:$FTP_PORT"
AUTH=(-u "$FTP_USER:$FTP_PASS")
CURL=(curl -sS -g --ftp-pasv --connect-timeout 6)

abierto() { timeout 3 bash -c "echo > /dev/tcp/$IP/$1" 2>/dev/null; }

# Las rutas de la SD llevan espacios y corchetes (`My Games`, `NVForever [...]`).
enc() { python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1], safe="/:"))' "$1"; }

nombre_de() {
    case "$1" in
        4150) echo "sys-autopilot (MCP /files)" ;;
        5000) echo "sys-ftpd-light (FTP, default viejo)" ;;
        6000) echo "sys-botbase" ;;
        6001) echo "sys-ftpd-light (FTP)" ;;
    esac
}

cmd_estado() {
    echo "consola $IP"
    for p in 4150 5000 6000 6001; do
        if abierto "$p"; then
            printf '  :%-5s %-24s ABIERTO\n' "$p" "$(nombre_de "$p")"
        else
            printf '  :%-5s %-24s cerrado\n' "$p" "$(nombre_de "$p")"
        fi
    done
}

cmd_probar() {
    local combos=("anonymous:" "ftp:ftp" "ftp:" ) c
    for c in "${combos[@]}"; do
        FTP_USER=${c%%:*}
        FTP_PASS=${c#*:}
        if "${CURL[@]}" --fail -u "$FTP_USER:$FTP_PASS" "$BASE/" >/dev/null; then
            echo "entra: FTP_USER=$FTP_USER FTP_PASS='$FTP_PASS'"
            return 0
        fi
    done
    echo "ninguna credencial entró; mirá sdmc:/config/sys-ftpd/config.ini en la consola" >&2
    return 1
}

# Crea la carpeta del port en la SD. Sin esto el NRO no puede escribir su log (no hace mkdir).
cmd_preparar() {
    "${CURL[@]}" -Q "MKD $(enc "$DIR")" "$BASE/" >/dev/null 2>&1 || true
    if cmd_ls "$DIR" >/dev/null 2>&1; then
        echo "carpeta lista: $DIR"
    else
        echo "no pude crear ni listar $DIR (¿consola dormida? ¿FTP arriba?)" >&2
        return 1
    fi
}

cmd_ls() {
    local d=${1:-$DIR}
    "${CURL[@]}" --fail "${AUTH[@]}" "$BASE$(enc "$d")/" || {
        echo "no pude listar $d" >&2
        return 1
    }
}

cmd_subir() {
    local loc=${1:-} rem=${2:-} size
    [ -n "$loc" ] || { echo "uso: consola.sh subir <archivo local> [ruta remota]" >&2; return 2; }
    [ -f "$loc" ] || { echo "no existe $loc" >&2; return 2; }
    [ -n "$rem" ] || rem="$DIR/$(basename "$loc")"
    size=$(stat -c%s "$loc")
    "${CURL[@]}" --fail "${AUTH[@]}" -T "$loc" "$BASE$(enc "$rem")" || {
        echo "falló la subida de $loc a $rem" >&2
        return 1
    }
    echo "subido $loc ($size B) -> $rem"
}

cmd_bajar() {
    local rem=${1:-} loc=${2:-}
    [ -n "$rem" ] || { echo "uso: consola.sh bajar <ruta remota> [destino local]" >&2; return 2; }
    [ -n "$loc" ] || loc=$(basename "$rem")
    "${CURL[@]}" --fail "${AUTH[@]}" "$BASE$(enc "$rem")" -o "$loc" || {
        echo "falló la bajada de $rem" >&2
        return 1
    }
    echo "bajado $rem -> $loc ($(stat -c%s "$loc") B)"
}

cmd_borrar() {
    [ $# -gt 0 ] || { echo "uso: consola.sh borrar <ruta remota>..." >&2; return 2; }
    local rem rc=0
    for rem in "$@"; do
        if "${CURL[@]}" --fail -Q "DELE $(enc "$rem")" "$BASE/" >/dev/null; then
            echo "borrado $rem"
        else
            echo "no pude borrar $rem (¿ya no estaba?)" >&2
            rc=1
        fi
    done
    return $rc
}

cmd_sha() {
    local rem=${1:-} tmp
    [ -n "$rem" ] || { echo "uso: consola.sh sha <ruta remota>" >&2; return 2; }
    tmp=$(mktemp /tmp/consola-sha.XXXXXX)
    if ! cmd_bajar "$rem" "$tmp" >/dev/null; then rm -f "$tmp"; return 1; fi
    sha256sum "$tmp" | awk -v r="$rem" '{printf "%s  %s\n", $1, r}'
    rm -f "$tmp"
}

cmd_limpiar() {
    echo "borrando marcas de la corrida anterior…"
    cmd_borrar "$DIR/log.txt" "$DIR/latido.txt" "$DIR/stderr.txt" "$DIR/perf.txt" \
               "$DIR/draw.txt" "$DIR/audio.txt" || true
    echo "estado de la carpeta:"
    cmd_ls "$DIR" || true
}

case "${1:-}" in
    preparar) cmd_preparar ;;
    estado)   cmd_estado ;;
    probar)   cmd_probar ;;
    ls)       shift; cmd_ls "$@" ;;
    subir)    shift; cmd_subir "$@" ;;
    bajar)    shift; cmd_bajar "$@" ;;
    borrar)   shift; cmd_borrar "$@" ;;
    sha)      shift; cmd_sha "$@" ;;
    limpiar)  cmd_limpiar ;;
    *)
        cat <<'USO'
scripts/consola.sh — transporte a la consola por FTP (sys-ftpd-light :6001)

  scripts/consola.sh preparar               # crea /switch/nv-rs-switch en la SD
  scripts/consola.sh estado                 # qué puerto contesta
  scripts/consola.sh probar                 # qué credenciales de FTP entran
  scripts/consola.sh ls [dir]               # lista la SD (dir por omisión: la carpeta del port)
  scripts/consola.sh subir build/nvswitch.nro [remoto]
  scripts/consola.sh bajar <remoto> [local]
  scripts/consola.sh borrar <remoto>...
  scripts/consola.sh sha <remoto>           # baja a /tmp y calcula el SHA-256
  scripts/consola.sh limpiar                # borra los .txt de la corrida anterior

Variables: IP=192.168.0.10  FTP_PORT=6001  FTP_USER=anonymous  FTP_PASS=
           DIR=/switch/nv-rs-switch
USO
        exit 2
        ;;
esac
