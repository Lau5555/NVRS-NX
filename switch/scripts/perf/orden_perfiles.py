#!/usr/bin/env python3
"""Lista para `--symbol-ordering-file` a partir de varios perfiles de varias builds.

    orden_perfiles.py NM NM_LEGIBLE SIMBOLOS=CARPETA [SIMBOLOS=CARPETA ...] > switch/config/orden-funciones.txt

NM y NM_LEGIBLE: `llvm-nm --defined-only -S` del ELF nuevo, sin y con `-C`. Cada perfil es la carpeta de una pasada
(`corteA.txt` y `corteB.txt`) con los símbolos legibles de su build (`dirección tipo nombre`). Cada hilo de cada
perfil pesa por su tiempo activo; las esperas del núcleo (`svc*`) no cuentan. Una función sale una vez, de la que más
tiempo propio tiene a la que menos, y detrás las que sólo están en la pila. Al final dice por stderr cuánto cubre.
"""
import bisect
import collections
import pathlib
import re
import sys

LIMPIO = re.compile(r" ?\(?\.llvm\.\d+\)?")


def simbolos(ruta):
    dirs, nombres = [], []
    for linea in open(ruta, errors="replace"):
        a, _, n = linea.rstrip("\n").split(" ", 2)
        dirs.append(int(a, 16))
        nombres.append(LIMPIO.sub("", n))
    return dirs, nombres


def corte(ruta, ancla):
    texto = ruta.read_text(errors="replace")
    base = int(re.search(r"arrancar 0x([0-9a-f]+)", texto)[1], 16)
    c = collections.defaultdict(collections.Counter)
    for m in re.finditer(r"^([IP]) (\d+) 0x([0-9a-f]+) (\d+)", texto, re.M):
        c[m[1], m[2]][int(m[3], 16) - base + ancla] += int(m[4])
    return c


def main():
    crudo, legible = [[l.rstrip("\n").split(" ", 3) for l in open(p, errors="replace")] for p in sys.argv[1:3]]
    crudos = {l[0]: [] for l in crudo if len(l) == 4}
    for l in crudo:
        if len(l) == 4 and l[2] in "tTwW" and not l[3].startswith("$"):
            crudos[l[0]].append(l[3])
    por_nombre, tam = collections.defaultdict(list), {}
    for l in legible:
        if len(l) == 4 and l[2] in "tTwW" and crudos.get(l[0]):
            por_nombre[LIMPIO.sub("", l[3])].append(l[0])
            tam[l[0]] = int(l[1], 16)
    propio, pila = collections.Counter(), collections.Counter()
    for par in sys.argv[3:]:
        sim, carpeta = par.split("=", 1)
        dirs, nombres = simbolos(sim)
        ancla = next(a for a, n in zip(dirs, nombres) if n == "nvhost::perfil_host::arrancar")
        a, b = (corte(pathlib.Path(carpeta) / f, ancla) for f in ("corteA.txt", "corteB.txt"))
        for (tipo, hilo), cuenta in b.items():
            f = collections.Counter()
            for d, v in cuenta.items():
                v -= a[tipo, hilo].get(d, 0)
                i = bisect.bisect_right(dirs, d) - 1
                if v > 0 and i >= 0 and not nombres[i].startswith("svc"):
                    f[nombres[i]] += v
            (propio if tipo == "P" else pila).update(f)
    orden = [n for n, _ in propio.most_common()] + [n for n, _ in pila.most_common() if n not in propio]
    vistos, total, hay, bytes_ = set(), sum(propio.values()), 0, 0
    for n in orden:
        hay += propio[n] if n in por_nombre else 0
        for d in por_nombre.get(n, ()):
            if d not in vistos:
                vistos.add(d)
                bytes_ += tam[d]
                print("\n".join(dict.fromkeys(crudos[d])))
    print(f"{len(vistos)} funciones, {bytes_ / 2**20:.1f} MB; están {100 * hay / total:.1f} % de las muestras", file=sys.stderr)


if __name__ == "__main__":
    main()
