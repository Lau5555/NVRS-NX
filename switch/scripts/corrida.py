#!/usr/bin/env python3
"""Una corrida de medición del port en la consola, de punta a punta, sin manos (2/12/2026, Claude).

El usuario autorizó (2/12/2026) que la sesión abra el juego y lo maneje. Para no repetir lo de la
corrida 59 (abrir otro juego por el orden de las tarjetas), el lanzamiento **mira antes de
apretar**: lleva el cursor del HOME a la primera tarjeta, saca una captura y la compara con
`build/console/referencias/home-nvrs-seleccionado.jpg` (el ícono del forwarder y su nombre). Si no
coincide, no aprieta nada y termina con error.

Pasos (cada uno se puede pedir solo):
  preparar   limpia los logs de la SD, deja audio.txt en 0 B, sube el .ini pedido y el perfilador
  lanzar     abre «nv-rs switch» desde el HOME (con la comprobación de arriba)
  menu       espera el primer frame del juego (start.txt «8r frame 1»)
  continuar  aprieta el botón que confirma (B de la Switch = A de Xbox, bloque 78) en «Continue»
  quieto     espera N segundos sin tocar nada (la escena fija)
  cerrar     applicationTerminate y baja log, perf, profile, start… y los reportes de crash nuevos

Uso: corrida.py SALIDA [--ini archivo] [--perfil] [--quieto 90] [--pasos preparar,lanzar,...]
"""
from __future__ import annotations

import argparse
import io
import ftplib
import os
import pathlib
import re
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(HERE))
os.environ.setdefault("SYSAGENT_HOST", "192.168.1.37")  # DHCP: buscarla por la MAC 70:2c:09:74:13:45
import sysagent  # noqa: E402

IP = os.environ["SYSAGENT_HOST"]
SD = "/switch/nv-rs-switch"
TITULO = os.environ.get("NVSW_TITULO", "05FC7BA04DE58000")  # la tarjeta «nv-rs switch B» (14/12)
REFERENCIA = HERE / "referencias" / "home-nvrs-seleccionado.jpg"
# El ícono de la primera tarjeta seleccionada y el nombre arriba de ella (1280x720).
ZONAS = [(107, 195, 362, 450), (130, 140, 340, 180)]
UMBRAL = 12.0  # diferencia media por canal (0-255) que se acepta


def decir(*a):
    print(time.strftime("%T"), *a, flush=True)


def ftp():
    f = ftplib.FTP()
    f.connect(IP, 6001, timeout=20)
    f.login()
    return f


def estado():
    try:
        r = sysagent.cmd("applicationStatus") or ""
    except Exception:
        return ("caida", None)
    m = re.search(r"running=1 pid=(\w+) .*?titleId=([0-9A-F]{16})", r)
    return (m.group(1), m.group(2)) if m else (None, None)


def reportes():
    f = ftp()
    ls = []
    f.retrlines("NLST /atmosphere/crash_reports", ls.append)
    f.quit()
    return sorted(os.path.basename(x) for x in ls if TITULO.lower() in x.lower())


AVISO = HERE / "referencias" / "aviso-cerrado-por-error.jpg"
# El signo de exclamación y el texto del aviso (no el botón, que cambia de color con el foco).
ZONAS_AVISO = [(600, 80, 680, 160), (340, 305, 940, 355)]


def diferencia(a: pathlib.Path, b: pathlib.Path) -> float:
    return diferencia_zonas(a, b, ZONAS)


def home_libre(a: pathlib.Path) -> bool:
    """HOME en reposo con «nv-rs switch B» primera (16/12: siempre va a estar primera). Mira sólo la
    tarjeta, no el título de arriba: si el HOME perdió el foco el título no se ve, pero `lanzar`
    lo recupera con el primer DLEFT (que vuelve a la primera tarjeta sin moverse)."""
    return diferencia_zonas(a, REFERENCIA, ZONAS[:1]) <= UMBRAL


def diferencia_zonas(a: pathlib.Path, b: pathlib.Path, zonas) -> float:
    from PIL import Image, ImageChops, ImageStat

    ia, ib = Image.open(a).convert("RGB"), Image.open(b).convert("RGB")
    peor = 0.0
    for z in zonas:
        d = ImageChops.difference(ia.crop(z), ib.crop(z))
        peor = max(peor, sum(ImageStat.Stat(d).mean) / 3)
    return peor


def preparar(ini: pathlib.Path | None, perfil: bool):
    f = ftp()
    if ini:
        data = ini.read_bytes()
        f.storbinary(f"STOR {SD}/Fallout-switch.ini", io.BytesIO(data))
        b = io.BytesIO()
        f.retrbinary(f"RETR {SD}/Fallout-switch.ini", b.write)
        assert b.getvalue() == data, "el .ini de la SD no coincide"
        decir("Fallout-switch.ini =", ini.name, len(data), "B")
    # Bloque 161: la carpeta de la lista de pipelines (NV_WGPU_CACHE); el NRO no crea carpetas.
    try:
        f.mkd(f"{SD}/wgpu-cache")
    except Exception:
        pass
    # gpu-shaders.txt (NV_B_GPU_TIEMPOS: el WGSL de los dibujos más caros) se escribe agregando: se borra
    # para que cada corrida baje sólo los suyos.
    for n in ("perf.txt", "profile.txt", "log.txt", "stderr.txt", "start.txt", "aviso.txt", "latido.txt", "perfil.txt", "cuelgue.txt", "perfil-host.txt", "gpu-shaders.txt"):
        try:
            f.delete(f"{SD}/{n}")
        except Exception:
            pass
    try:
        f.delete(f"{SD}/deko3d.log")
    except Exception:
        pass
    f.storbinary(f"STOR {SD}/audio.txt", io.BytesIO(b""))
    if perfil:
        f.storbinary(f"STOR {SD}/perfil.txt", io.BytesIO(b""))
    # 3/12 (bloque 125 en adelante): el juego ya guarda en la SD, y Continue carga la partida más
    # nueva. Para que la escena fija sea siempre Save1_Exterior, se vuelve a escribir con los MISMOS
    # bytes (copia local verificada) y queda como la más nueva; las partidas del jugador no se tocan.
    sav = f"{SD}/own/game/Documents/My Games/FalloutNV/Saves/Save1_Exterior.fos"
    # La copia local de la escena fija es la del port anterior (verificada por su SHA abajo).
    loc = pathlib.Path(os.path.expanduser("~/fnv/backup-sd-nvrs-2026-12-07/switch/nv-rs-deko3d/own/game/Documents/My Games/FalloutNV/Saves/Save1_Exterior.fos")).read_bytes()
    import hashlib
    assert hashlib.sha256(loc).hexdigest() == "47e8806b59ac46c0bdd4aa0ac49cb5e317cb394d708d207227f74514469268e7", "la copia local de Save1_Exterior cambió"
    f.storbinary(f"STOR {sav}", io.BytesIO(loc))
    b2 = io.BytesIO()
    f.retrbinary(f"RETR {sav}", b2.write)
    assert b2.getvalue() == loc, "Save1_Exterior en la SD no coincide con la copia"
    tam = f.size(sav)
    f.quit()
    assert tam == 1902510, f"Save1_Exterior.fos mide {tam}"
    decir("SD lista", "(perfilador encendido)" if perfil else "")


def lanzar(salida: pathlib.Path):
    p, t = estado()
    if t is not None or p == "caida":
        raise SystemExit(f"la consola no está libre: {p} {t}")
    # Sin `click HOME` (con nada corriendo el HOME ya está en pantalla) y de a un paso a la izquierda,
    # mirando cada vez: los toques rápidos se perdieron (2/12, la primera prueba terminó en otra
    # tarjeta y la comparación frenó el A).
    cap = salida / "home-antes-de-A.jpg"
    # 7/12: el orden del HOME cambia (otro juego abierto queda primero); primero hacia la izquierda
    # y, si no aparece, hacia la derecha.
    for paso in range(40):
        time.sleep(0.9)
        sysagent.screen(str(cap))
        d = diferencia(cap, REFERENCIA)
        if d <= UMBRAL:
            decir(f"HOME: «nv-rs switch» seleccionada (diferencia {d:.1f}, paso {paso})")
            break
        # 17/12: tras cerrar, el cursor puede quedar en la fila de abajo (llegó a «Modo de espera»):
        # a los 12 pasos sube una vez a las tarjetas y sigue a la izquierda; después, a la derecha.
        if paso == 12:
            sysagent.cmd("click DUP")
        else:
            sysagent.cmd("click DLEFT" if paso < 24 else "click DRIGHT")
    else:
        raise SystemExit(f"no encontré «nv-rs switch» en la primera tarjeta (diferencia {d:.1f}): no aprieto A")
    sysagent.cmd("click A")
    t0 = time.time()
    while estado()[1] != TITULO:
        if time.time() - t0 > 30:
            raise SystemExit("apreté A y el título no arrancó en 30 s")
        time.sleep(1)
    decir("corre", estado()[0])


def leer(n: str) -> str:
    try:
        f = ftp()
        b = io.BytesIO()
        f.retrbinary(f"RETR {SD}/{n}", b.write)
        f.quit()
        return b.getvalue().decode(errors="replace")
    except Exception:
        return ""


def menu(salida: pathlib.Path):
    t0 = time.time()
    while "8r frame 1:" not in leer("start.txt"):
        if estado()[1] != TITULO:
            raise SystemExit("el juego se cerró antes del menú")
        if time.time() - t0 > 600:
            raise SystemExit("sin menú en 10 min")
        time.sleep(3)
    m = re.search(r"\[\+([\d.]+) s\] \[start\] 8r frame 1:", leer("start.txt"))
    decir("menú: primer frame", f"a los {m.group(1)} s" if m else "")
    time.sleep(8)
    sysagent.screen(str(salida / "menu.jpg"))


def continuar(salida: pathlib.Path, boton: str):
    sysagent.cmd(f"click {boton}")
    decir("apreté", boton, "en el menú")
    # nv-rs a9596a2a pregunta «Continue from your last saved game? Yes/No» con «Yes» marcado: un
    # segundo botón lo confirma (en la pantalla de carga no hace nada).
    time.sleep(3)
    sysagent.cmd(f"click {boton}")
    time.sleep(4)
    sysagent.screen(str(salida / "despues-de-continuar.jpg"))


def quieto(salida: pathlib.Path, segundos: int):
    t0 = time.time()
    k = 0
    while time.time() - t0 < segundos:
        if estado()[1] != TITULO:
            decir("el juego se cerró durante la espera")
            return
        time.sleep(15)
        k += 1
        # CAPTURAS=extremos (16/12, de renut: «no screenshots during a measured race», el pixelPeek frena
        # el juego ~250 ms): ninguna en medio de la medición, una al final. Por omisión, una cada 30 s.
        if k % 2 == 0 and os.environ.get("CAPTURAS", "todas") != "extremos":
            try:
                sysagent.screen(str(salida / f"quieto-{int(time.time() - t0):04d}.jpg"))
            except Exception:
                pass
    if os.environ.get("CAPTURAS", "todas") == "extremos":
        try:
            sysagent.screen(str(salida / f"quieto-fin-{int(time.time() - t0):04d}.jpg"))
        except Exception:
            pass
    decir("espera terminada:", segundos, "s")


def soltar_mando_virtual():
    """sys-agent puede conservar el puesto 1 después del último click, incluso en HOME."""
    estado_pad = sysagent.cmd("controllerDump") or ""
    if "attached=0" in estado_pad:
        return
    if "attached=1" not in estado_pad:
        raise RuntimeError("sys-agent no informó el estado del mando virtual")
    sysagent.cmd("detachController", timeout=1)
    if "attached=0" not in (sysagent.cmd("controllerDump") or ""):
        raise RuntimeError("el mando virtual sigue conectado")
    decir("mando virtual desconectado")


def cerrar(salida: pathlib.Path, antes: set[str]):
    try:
        volver_al_home(salida)
    finally:
        soltar_mando_virtual()
    bajar_resultados(salida, antes)


def volver_al_home(salida: pathlib.Path):
    if estado()[1] == TITULO:
        sysagent.cmd("applicationTerminate")
        decir("applicationTerminate")
    time.sleep(4)
    # `applicationTerminate` deja el aviso «Se ha cerrado el programa a causa de un error». Se acepta
    # sólo si la pantalla es ese aviso (un A en el HOME abriría el juego otra vez); el primer A a
    # veces sólo conecta el mando virtual.
    cap = salida / "despues-de-cerrar.jpg"
    for _ in range(6):
        sysagent.screen(str(cap))
        if AVISO.exists() and diferencia_zonas(cap, AVISO, ZONAS_AVISO) <= UMBRAL:
            sysagent.cmd("click A")
            time.sleep(2)
            continue
        if diferencia(cap, REFERENCIA) <= UMBRAL:
            decir("de vuelta en el HOME")
        else:
            decir("después de cerrar: pantalla desconocida (ver despues-de-cerrar.jpg)")
        break


def bajar_resultados(salida: pathlib.Path, antes: set[str]):
    for n in ("log.txt", "perf.txt", "profile.txt", "latido.txt", "aviso.txt", "start.txt", "stderr.txt", "audio.txt", "cuelgue.txt", "perfil-host.txt"):
        for _ in range(5):
            try:
                sysagent.get(f"{SD}/{n}", str(salida / n))
                break
            except Exception:
                time.sleep(2)
    # Sólo existe con NV_B_GPU_TIEMPOS=1 (el shader del desenfoque del Pip-Boy): un intento, sin esperas.
    try:
        sysagent.get(f"{SD}/gpu-shaders.txt", str(salida / "gpu-shaders.txt"))
    except Exception:
        pass
    f = ftp()
    for r in reportes():
        if r not in antes:
            with open(salida / r, "wb") as fh:
                f.retrbinary(f"RETR /atmosphere/crash_reports/{r}", fh.write)
            decir("reporte de crash nuevo", r)
    try:
        f.delete(f"{SD}/perfil.txt")
    except Exception:
        pass
    f.quit()
    decir("bajado a", salida)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("salida")
    ap.add_argument("--ini")
    ap.add_argument("--perfil", action="store_true")
    ap.add_argument("--quieto", type=int, default=90)
    ap.add_argument("--boton", default="B")
    ap.add_argument("--pasos", default="preparar,lanzar,menu,continuar,quieto,cerrar")
    a = ap.parse_args()
    salida = ROOT / "build" / "console" / a.salida
    salida.mkdir(parents=True, exist_ok=True)
    pasos = a.pasos.split(",")
    antes = set(reportes())
    if "preparar" in pasos:
        preparar(pathlib.Path(a.ini) if a.ini else None, a.perfil)
    if "lanzar" in pasos:
        lanzar(salida)
    if "menu" in pasos:
        menu(salida)
    if "continuar" in pasos:
        continuar(salida, a.boton)
    if "quieto" in pasos:
        quieto(salida, a.quieto)
    if "cerrar" in pasos:
        cerrar(salida, antes)


if __name__ == "__main__":
    main()
