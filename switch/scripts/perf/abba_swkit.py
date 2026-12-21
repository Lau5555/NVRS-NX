"""ABBA de la tarjeta B con nx-autodev 0.9.0. Ejecutar desde un directorio nuevo."""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import statistics
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import corrida

ROOT = Path.home() / "fnv"
KIT = ROOT / "tools/nx-autodev-0.9.0/tools/swkit.py"
REF = ROOT / "medidas/b190-20dic"
SD = "switch/nv-rs-switch/"
B = "nvswitch-b.nro"
CMD = b"65 load Save1_Exterior\n"
FILES = ["perf.txt", "latido.txt", "log.txt", "start.txt", "tirones.txt", "cuelgue.txt"]


def check(ok, msg):
    if not ok:
        raise RuntimeError(str(msg))


def kit(*args):
    proc = subprocess.run([sys.executable, KIT, *args], capture_output=True, text=True)
    data = json.loads(proc.stdout)
    check(proc.returncode == 0 and data.get("ok"), data)
    return data


def free():
    state = kit("focus")
    check(state["state"] == "home" and state["app"] == "0", state)


def home(folder):
    for i in range(2):
        free()
        photo = folder / f"home{i}.jpg"
        kit("shot", photo)
        check(corrida.home_libre(photo), "HOME sin tarjeta B al inicio")
        if not i:
            time.sleep(1)
    if corrida.diferencia(photo, corrida.REFERENCIA) > corrida.UMBRAL:
        free()
        kit("press", "DLEFT")
        time.sleep(1)
        kit("shot", photo)
    check(corrida.diferencia(photo, corrida.REFERENCIA) <= corrida.UMBRAL, "B sin seleccionar")
    free()


def detach():
    with socket.create_connection((os.environ["SWITCH_HOST"], 6000), timeout=5) as conn:
        conn.sendall(b"detachController\r\ngetVersion\r\n")
        check(conn.recv(128), "sin respuesta tras detachController")


def listing():
    return {v["name"] for v in kit("ls", SD.rstrip("/"))["entries"]}


def read(name):
    path = Path("read.tmp")
    kit("get", SD + name, path)
    return path.read_bytes()


def write(name, data):
    free()
    Path("write.tmp").write_bytes(data)
    kit("put", "write.tmp", SD + name)
    check(read(name) == data, name)


def local(version):
    path = ROOT / "nro" / version / B
    sha = hashlib.sha256(path.read_bytes()).hexdigest()
    check(sha + "  " + B in (path.parent / "SHA256SUMS").read_text(), path)
    return path, sha


def install(version, allowed):
    home(Path("."))
    src, sha = local(version)
    before = kit("get", SD + B, "readback.nro")["sha256"]
    check(before in allowed, "NRO B desconocido " + before)
    if before != sha:
        free()
        print("Subiendo", version, flush=True)
        for attempt in range(3):
            try:
                kit("put", src, SD + B)
                break
            except RuntimeError as error:
                if "payload incomplete" not in str(error) or attempt == 2:
                    raise
                print("Transferencia incompleta, verificando antes de reintentar", flush=True)
                time.sleep(3)
                home(Path("."))
                check(kit("get", SD + B, "readback.nro")["sha256"] == before, "B cambió")
        check(kit("get", SD + B, "readback.nro")["sha256"] == sha, "NRO B incorrecto")
    print("Verificado", version, sha, flush=True)


def active():
    state = kit("focus")
    check(state["app"].upper() == corrida.TITULO, state)


def close_game(folder):
    reference = REF / "cerrar-b.jpg"
    check(reference.is_file(), "falta referencia del diálogo")
    home_sent = False
    x_sent = False
    for attempt in range(8):
        state = kit("screen")
        print(folder, "cierre", attempt + 1, state.get("focus"), state.get("screen"),
              state.get("title_id"), flush=True)
        if not state.get("title_id"):
            free()
            return
        check(state["title_id"].upper() == corrida.TITULO, state)
        if state["focus"] == "app":
            # Give HOME time to take focus without toggling back into the game.
            if not home_sent:
                kit("press", "HOME", "--hold", "150")
                home_sent = True
        elif state["focus"] == "home" and state["screen"] == "home" and not x_sent:
            photo = folder / "suspendido.jpg"
            kit("shot", photo)
            check(corrida.diferencia(photo, REF / "suspendido-b.jpg") < 10, "B sin foco")
            kit("press", "X", "--hold", "220")
            x_sent = True
        elif x_sent and state["focus"] == "home" and state["screen"] in ("dialog", "home"):
            # Kit 0.9.0 may still label the verified close dialog as HOME.
            photo = folder / "cerrar.jpg"
            kit("shot", photo)
            from PIL import Image, ImageStat
            zones = [(260, 190, 1020, 450), (738, 472, 919, 520)]
            check(corrida.diferencia_zonas(photo, reference, zones) < 6, "diálogo de cierre")
            # El marco turquesa de «Cerrar» pulsa. Verificar el contraste con «Cancelar».
            with Image.open(photo) as im:
                def border(x):
                    r, g, b = ImageStat.Stat(im.crop((x, 457, x + 230, 461))).mean
                    return (g + b) / 2 - r
                check(border(700) > border(314) + 30, "Cerrar no seleccionado")
            kit("press", "A", "--hold", "170")
            time.sleep(4)
            free()
            return
        time.sleep(2)
    raise RuntimeError("No se pudo cerrar la tarjeta B")


def capture_game(folder, moving):
    home(folder)
    # Freebuff b176: release the virtual controller before the app takes focus.
    # No menu input here. The isolated save is loaded by comandos.txt.
    kit("press", "A")
    start = time.monotonic()
    detach()
    elapsed_ms = round((time.monotonic() - start) * 1000)
    state = kit("focus")
    print(folder, "detach temprano", elapsed_ms, "ms tras A", state["state"],
          state["app"], flush=True)
    check(state["app"].upper() in ("0", corrida.TITULO), state)
    for _ in range(35):
        time.sleep(1)
        if kit("focus")["app"].upper() == corrida.TITULO:
            break
    active()
    time.sleep(max(0, 95 - (time.monotonic() - start)))
    for _ in range(160 if folder.name.startswith("warm") else 28):
        active()
        photo = folder / "world.jpg"
        kit("shot", photo)
        diff = corrida.diferencia_zonas(photo, REF / "referencia.jpg", [(50, 120, 1200, 650)])
        print(folder, round(time.monotonic() - start), round(diff, 2), flush=True)
        if diff < 10:
            break
        time.sleep(5 if diff > 100 else 2.5)
    else:
        raise RuntimeError("escena distinta")
    time.sleep(115 if moving else 90)
    active()
    kit("shot", folder / "fin.jpg")


def restore(base, env):
    free()
    contents = read("entorno.txt")
    check(contents in (base, env), "entorno modificado")
    if "comandos.txt" in listing():
        check(read("comandos.txt") == CMD, "comandos ajenos")
        free()
        kit("rm", SD + "comandos.txt")
    check(read("entorno.txt") == contents, "entorno cambió durante la restauración")
    if contents != base:
        write("entorno.txt", base)
    check("comandos.txt" not in listing() and read("entorno.txt") == base, "restauración")


def environment(base, save, moving):
    env = base.rstrip() + f"\nNV_SAVE_OUT=sdmc:/{SD}{save}\nNV_SUN_SHADOWS=0\n".encode()
    return env + b"NVSW_RECORRIDO=78\n" if moving else env


def run(folder, version, base, save):
    moving = folder.name.endswith("m")
    folder.mkdir()
    home(folder)
    check(kit("sysinfo")["battery"] >= 15, "batería baja")
    check("comandos.txt" not in listing() and read("entorno.txt") == base, "entorno ajeno")
    env = environment(base, save, moving)
    (folder / "entorno.txt").write_bytes(env)
    old = {n: read(n) for n in FILES}
    # nvhost stops appending at 1 MiB. Preserve a verified copy on both sides.
    if len(old["log.txt"]) > 780000:
        previous = old["log.txt"]
        archive = "log-antes-" + hashlib.sha256(previous).hexdigest()[:16] + ".txt"
        (folder / archive).write_bytes(previous)
        if archive not in listing():
            write(archive, previous)
        check(read(archive) == previous and read("log.txt") == previous, archive)
        write("log.txt", b"\n")
        old["log.txt"] = b"\n"
    try:
        write("entorno.txt", env)
        write("comandos.txt", CMD)
        try:
            capture_game(folder, moving)
        finally:
            if kit("focus")["app"].upper() == corrida.TITULO:
                close_game(folder)
                time.sleep(2)
    finally:
        try:
            detach()
        finally:
            restore(base, env)
    for n in FILES:
        data = read(n)
        (folder / n).write_bytes(data.removeprefix(old[n]))
    log = (folder / "log.txt").read_text(errors="replace")
    check("build del parche " + version[1:] in log, "build distinta")
    check("entorno NV_SUN_SHADOWS=0" in log and "sun shadows at present" not in log, "sombras")
    check("partida del launcher" in log, "partida")
    print(folder, "restaurado", flush=True)


def measure(folder):
    lat = (folder / "latido.txt").read_text()
    timing = re.findall(r"cerrados=(\d+) errores=(\d+) sin_cupo=(\d+)", lat)
    check(timing and timing[-1][1:] == ("0", "0"), "hilos")
    perf = (folder / "perf.txt").read_text()
    rows = re.findall(r"^frame (\d+): ([\d.]+) FPS.*?, ([\d.]+) draws por frame", perf, re.M)
    if folder.name.endswith("m"):
        a, b = map(int, re.findall(r"recorrido desde el juego (?:andando|terminado) \(frame presentado (\d+)\)", lat))
        fps = [float(f) for i, f, _ in rows if a + 120 <= int(i) <= b][:3]
        check(len(fps) == 3, fps)
    else:
        fps = [float(f) for _, f, draws in rows if float(draws) >= 900][-4:]
        check(len(fps) == 4, fps)
    print(folder, statistics.median(fps), fps, flush=True)


def verify_restored(base, stable):
    free()
    check(read("entorno.txt") == base and "comandos.txt" not in listing(), "entorno final")
    check(kit("get", SD + "nvswitch.nro", "stable.nro")["sha256"] == stable, "ruta principal")
    print("HOME, entorno y b176 verificados", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version", help="build B; build A es el bloque anterior")
    parser.add_argument("--restaurar", type=Path, metavar="PASADA",
                        help="sólo restaurar desde HOME con la carpeta de la pasada interrumpida")
    args = parser.parse_args()
    if not re.fullmatch(r"b[0-9]{3,}", args.version) or int(args.version[1:]) < 178:
        parser.error("version debe ser b<N> desde b178")
    lock = (ROOT / "medidas/.freebuff.lock").open("a")
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    check(os.environ.get("SWITCH_HOST") and not Path("original.txt").exists(), "host o directorio")
    a, b = "b" + str(int(args.version[1:]) - 1), args.version
    allowed = {local(v)[1] for v in ("b176", a, b)}
    base = (REF / "entorno.txt").read_bytes()
    save = b + "-prueba"
    info = kit("info", "--expect-kit", "0.9.0")
    check(info["supported"], "kit")
    if args.restaurar:
        folder = args.restaurar.resolve()
        check(folder.parent.parent == ROOT / "medidas"
              and folder.parent.name.startswith(f"freebuff-swkit-{b}-"), "tanda incorrecta")
        check(folder.name in {f"warm{a}m", f"warm{b}m", "a1f", "a1m", "a2f", "a2m",
                              "b1f", "b1m", "b2f", "b2m"}, "pasada incorrecta")
        env = environment(base, save, folder.name.endswith("m"))
        check((folder.parent / "original.txt").read_bytes() == base
              and (folder / "entorno.txt").read_bytes() == env, "referencias distintas")
        check(not info.get("alert") and not info.get("lease"), "alerta o sesión activa")
        stable = local("b176")[1]
        free()
        check(kit("get", SD + "nvswitch.nro", "stable.nro")["sha256"] == stable, "ruta principal")
        check(kit("get", SD + B, "readback.nro")["sha256"] in allowed, "NRO B desconocido")
        try:
            home(Path("."))
            restore(base, env)
            install("b176", allowed)
        finally:
            detach()
        verify_restored(base, stable)
        return
    home(Path("."))
    check(read("entorno.txt") == base and "comandos.txt" not in listing(), "entorno inicial")
    Path("original.txt").write_bytes(base)
    stable = local("b176")[1]
    check(kit("get", SD + "nvswitch.nro", "stable.nro")["sha256"] == stable, "ruta principal")
    if save not in listing():
        write(save + "/prueba.txt", b"NVRS-NX\n")
    try:
        for version, tags in [(a, ["a1"]), (b, ["b1", "b2"]), (a, ["a2"])]:
            if all((Path(t + s) / "perf.txt").is_file() for t in tags for s in "fm"):
                for tag in tags:
                    for suffix in "fm":
                        folder = Path(tag + suffix)
                        check("build del parche " + version[1:] in (folder / "log.txt").read_text(), folder)
                        measure(folder)
                continue
            # La primera instalación de la tanda b194 puede partir de la última
            # B medida. Después sólo se admiten la estable y las dos candidatas.
            initial = allowed
            if b == "b194" and tags == ["a1"] and (ROOT / "nro/b191" / B).is_file():
                initial = allowed | {local("b191")[1]}
            install(version, initial)
            warm = Path("warm" + version + "m")
            if not warm.exists():
                run(warm, version, base, save)
            for tag in tags:
                for suffix in "fm":
                    folder = Path(tag + suffix)
                    run(folder, version, base, save)
                    measure(folder)
    finally:
        try:
            install("b176", allowed)
        finally:
            detach()
    verify_restored(base, stable)


if __name__ == "__main__":
    main()
