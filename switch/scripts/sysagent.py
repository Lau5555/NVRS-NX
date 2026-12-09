#!/usr/bin/env python3
"""Hablar con sys-agent en la Switch: comandos por TCP 6000, pantalla y FTP por 6001.

Sin dependencias (sólo stdlib), importable o por línea de comandos.

    python3 scripts/sysagent.py cmd getVersion
    python3 scripts/sysagent.py cmd "clickSeq HOME,W500"
    python3 scripts/sysagent.py screen shots/switch.jpg
    python3 scripts/sysagent.py ls /switch/nv-rs-deko3d
    python3 scripts/sysagent.py put build/nvswitch.nro /switch/nv-rs-deko3d/nvswitch.nro
    python3 scripts/sysagent.py get /switch/nv-rs-deko3d/log.txt logs/log.txt

Como módulo:

    from sysagent import cmd, screen, put, get, ls
    print(cmd("getVersion"))          # -> '2.20.0'

Notas del protocolo (verificadas contra la consola, ver docs/sys-agent-commands.md):
  * Un comando = una línea terminada en CRLF; la conexión se cierra cuando la respuesta termina.
  * `click`/`press`/`release`/`setStick` NO contestan: respuesta de 0 bytes = aceptado.
  * `clickSeq` contesta dos líneas por la misma conexión (`OK tokens=… estMs=…` y `done`).
  * `screenCapture` devuelve el JPEG en hex ASCII, no binario.
  * El FTP del 6001 es anónimo con escritura en toda la SD; el del 5000 es el que usa
    nv-rs-deko3d/scripts/consola.sh y no se toca desde acá.
"""
from __future__ import annotations

import argparse
import ftplib
import os
import socket
import sys

HOST = os.environ.get("SYSAGENT_HOST", "192.168.0.10")
PORT = int(os.environ.get("SYSAGENT_PORT", "6000"))
FTP_PORT = int(os.environ.get("SYSAGENT_FTP_PORT", "6001"))


# Timeout y terminador por comando. Dos cosas distintas se resuelven acá:
#  - cuánto esperar: un peek contesta al toque, un lanzamiento espera a que el título arranque
#    (un juego grande tarda; contesta recién cuando ya está arriba) y un reinicio espera a pm;
#  - cuándo cortar la lectura: casi ningún comando cierra la conexión al contestar, así que sin
#    un terminador se paga el timeout entero aun cuando la respuesta ya llegó.
# `b"\n"` = la respuesta es una sola línea `OK …`/`ERR …` y alcanza con el primer salto.
LINE = b"\n"          # la respuesta es una línea: `OK …`, `ERR …` o el dato crudo
TIMEOUTS: dict[str, tuple[float, bytes | None]] = {
    # Entrada: contestan 0 B cuando el mando aceptó la orden, sin terminador que esperar.
    "click": (1.0, None),
    "press": (1.0, None),
    "release": (1.0, None),
    "setStick": (1.0, None),
    "applicationRuns": (1.0, None),        # 0 B si no hay nada que listar
    # Secuencias de entrada: la duración la pone la secuencia.
    "clickSeq": (60.0, b"done"),
    "clickSeqCapabilities": (5.0, LINE),
    # Respuestas de varias líneas con terminador propio.
    "controllerDump": (5.0, b"END controllerDump"),
    "configure": (5.0, b"END configure"),
    "log": (5.0, b"END log"),
    "screenCapture": (10.0, b"FFD9"),       # el JPEG termina en FF D9
    # Lanzar y cerrar: `gameLaunchHeadless` contesta recién cuando el título ya arrancó (un juego
    # grande puede tardar mucho más que un homebrew).
    "gameLaunchHeadless": (90.0, LINE),
    "applicationTerminate": (20.0, LINE),
    # Sistema: reiniciar/apagar sale por pm y sincronizar toca la red.
    "systemRebootEmuMMC": (30.0, LINE),     # el prefijo más largo gana sobre systemReboot
    "systemReboot": (30.0, LINE),
    "systemShutdown": (30.0, LINE),
    "systemSleep": (20.0, LINE),
    "systemTimeSync": (30.0, LINE),
    "systemSaveDump": (120.0, LINE),        # volcar un proceso a la SD
    # Memoria y búsquedas.
    "memoryHash": (20.0, LINE),
    "searchStart": (20.0, LINE),
    "searchBegin": (20.0, LINE),
    "searchExact": (20.0, LINE),
    "searchResults": (20.0, None),          # por si viene en varias líneas: no cortar
    "debug": (120.0, None),                 # `debug wait-title` espera a propósito
}
# Por omisión: comando normal, contesta una línea en <100 ms y deja el socket abierto.
DEFAULT_TIMEOUT = 5.0


def _timing(line: str) -> tuple[float, bytes | None]:
    """(timeout, terminador) del comando; el más largo que coincida como prefijo."""
    parts = line.split()
    name = parts[0] if parts else ""
    matches = [(prefix, timing) for prefix, timing in TIMEOUTS.items() if name.startswith(prefix)]
    if not matches:
        return DEFAULT_TIMEOUT, LINE
    return max(matches, key=lambda match: len(match[0]))[1]


def _finished(raw: bytes, until: bytes | None) -> bool:
    if until is None:
        return False
    if until == b"\n":
        return b"\n" in raw
    return raw.rstrip().endswith(until)


def cmd(line: str, host: str = HOST, port: int = PORT, timeout: float | None = None,
        until: bytes | None = None) -> str:
    """Manda un comando y devuelve la respuesta como texto (vacía si el comando no contesta).

    La mayoría de los comandos cierran la conexión al contestar, pero los legacy (`peek*`, `poke*`,
    `memoryQuery`, `controllerDump`, `screenCapture`) contestan y dejan el socket abierto: la lectura
    termina por timeout o porque llegó el terminador. El timeout sale de `TIMEOUTS`: 1 s para la
    entrada (contesta vacío), 5 s por omisión (una línea `OK …`/dato), hasta 90 s para
    `gameLaunchHeadless` y 120 s para `debug`/`systemSaveDump`. `timeout`/`until` explícitos mandan
    sobre la tabla.
    """
    if timeout is None or until is None:
        default_timeout, default_until = _timing(line)
        timeout = default_timeout if timeout is None else timeout
        until = default_until if until is None else until
    with socket.create_connection((host, port), timeout=timeout) as sock:
        sock.settimeout(timeout)
        sock.sendall(line.encode("ascii") + b"\r\n")
        chunks = []
        while True:
            try:
                chunk = sock.recv(65536)
            except socket.timeout:
                break
            if not chunk:
                break
            chunks.append(chunk)
            if _finished(b"".join(chunks), until):
                break  # respuesta completa: no esperar el timeout
    return b"".join(chunks).decode("ascii", "replace").rstrip("\r\n")


def screen(path: str, host: str = HOST, port: int = PORT, timeout: float = 10.0) -> int:
    """Baja la pantalla actual como JPEG a `path`; devuelve los bytes escritos."""
    reply = cmd("screenCapture", host=host, port=port, timeout=timeout, until=b"FFD9")
    try:
        jpeg = bytes.fromhex(reply)
    except ValueError:
        raise RuntimeError(f"screenCapture no devolvió hex: {reply[:120]!r}") from None
    if jpeg[:2] != b"\xff\xd8":
        raise RuntimeError(f"no es un JPEG: {jpeg[:8].hex()}")
    parent = os.path.dirname(os.path.abspath(path))
    os.makedirs(parent, exist_ok=True)
    with open(path, "wb") as out:
        out.write(jpeg)
    return len(jpeg)


def _ftp(host: str = HOST, port: int = FTP_PORT, timeout: float = 30.0) -> ftplib.FTP:
    ftp = ftplib.FTP()
    ftp.connect(host, port, timeout=timeout)
    ftp.login("anonymous", "")
    return ftp


def size(remote: str, host: str = HOST, port: int = FTP_PORT) -> int:
    """Tamaño en bytes de un archivo de la SD (falla si no existe)."""
    with _ftp(host, port) as ftp:
        return ftp.size(remote)


def ftp_delete(remote: str, host: str = HOST, port: int = FTP_PORT) -> None:
    """Borra un archivo de la SD (falla con 550 si no estaba)."""
    ftp = _ftp(host, port)
    try:
        ftp.delete(remote)
    finally:
        ftp.quit()


def ls(path: str = "/", host: str = HOST, port: int = FTP_PORT) -> list[str]:
    """Nombres en `path` (el FTP 6001 sirve la raíz de la SD)."""
    with _ftp(host, port) as ftp:
        return sorted(ftp.nlst(path))


def put(local: str, remote: str, host: str = HOST, port: int = FTP_PORT) -> int:
    """Sube `local` a `remote` en modo binario; devuelve los bytes enviados."""
    size = os.path.getsize(local)
    with _ftp(host, port) as ftp, open(local, "rb") as src:
        ftp.storbinary(f"STOR {remote}", src)
        if ftp.size(remote) != size:
            raise RuntimeError(f"{remote}: quedaron {ftp.size(remote)} B de {size}")
    return size


def get(remote: str, local: str, host: str = HOST, port: int = FTP_PORT) -> int:
    """Baja `remote` a `local`; devuelve los bytes recibidos.

    Escribe a `local.part` y renombra al final: un `RETR` que falla (archivo que no está) no deja
    un archivo vacío con el nombre bueno, que es peor que no bajarlo.
    """
    os.makedirs(os.path.dirname(os.path.abspath(local)), exist_ok=True)
    part = local + ".part"
    try:
        with _ftp(host, port) as ftp, open(part, "wb") as dst:
            ftp.retrbinary(f"RETR {remote}", dst.write)
        os.replace(part, local)
    finally:
        if os.path.exists(part):
            os.remove(part)
    return os.path.getsize(local)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--host", default=HOST)
    parser.add_argument("--port", type=int, default=PORT)
    parser.add_argument("--ftp-port", type=int, default=FTP_PORT)
    sub = parser.add_subparsers(dest="action", required=True)

    one = sub.add_parser("cmd", help="manda un comando y muestra la respuesta cruda")
    one.add_argument("line")

    shot = sub.add_parser("screen", help="baja la pantalla como JPEG")
    shot.add_argument("path")

    for name, help_text in (("ls", "lista una carpeta de la SD"),):
        p = sub.add_parser(name, help=help_text)
        p.add_argument("path", nargs="?", default="/")

    up = sub.add_parser("put", help="sube un archivo por FTP")
    up.add_argument("local")
    up.add_argument("remote")

    down = sub.add_parser("get", help="baja un archivo por FTP")
    down.add_argument("remote")
    down.add_argument("local")

    args = parser.parse_args(argv)
    if args.action == "cmd":
        reply = cmd(args.line, host=args.host, port=args.port)
        print(reply if reply else "(respuesta vacía: el comando no contesta)")
    elif args.action == "screen":
        print(f"{args.path}: {screen(args.path, host=args.host, port=args.port)} B")
    elif args.action == "ls":
        for name in ls(args.path, host=args.host, port=args.ftp_port):
            print(name)
    elif args.action == "put":
        print(f"{args.local} -> {args.remote}: {put(args.local, args.remote, host=args.host, port=args.ftp_port)} B")
    elif args.action == "get":
        print(f"{args.remote} -> {args.local}: {get(args.remote, args.local, host=args.host, port=args.ftp_port)} B")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
