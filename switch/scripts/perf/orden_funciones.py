#!/usr/bin/env python3
"""Lista de símbolos para `--symbol-ordering-file` (bloque 34) a partir de un perfil del host.

    orden_funciones.py PERFIL_B PERFIL_A NM_DEL_PERFIL ELF_NUEVO > switch/config/orden-funciones.txt

PERFIL_B y PERFIL_A: dos cortes de `perfil-host.txt` (se resta A de B). NM_DEL_PERFIL: `nm -n -S -C`
del ELF con que se tomó el perfil. ELF_NUEVO: el ELF del build actual (de él salen los nombres
sin demanglar que el linker entiende). Orden: tiempo propio de mayor a menor, después las funciones
que sólo aparecen en el inclusivo (los marcos de llamada del camino caliente).
"""
import bisect
import collections
import re
import subprocess
import sys


def main():
    perfil_b, perfil_a, nm_perfil, elf = sys.argv[1:5]
    syms = []
    for l in open(nm_perfil):
        p = l.rstrip("\n").split(" ", 3)
        if len(p) == 4 and p[2] in "tTwW":
            syms.append((int(p[0], 16), int(p[1], 16), p[3]))
    syms.sort()
    st = [s[0] for s in syms]
    ancla = next(x for x, _, n in syms if n == "nvhost::perfil_host::arrancar")
    tb, ta = open(perfil_b).read(), open(perfil_a).read()
    off = int(re.search(r"ancla arrancar 0x([0-9a-f]+)", tb).group(1), 16) - ancla

    def cuenta(t, k):
        c = collections.Counter()
        for _, a, n in re.findall(rf"^{k} (\d+) 0x([0-9a-f]+) (\d+)", t, re.M):
            c[int(a, 16)] += int(n)
        return c

    propio, inclusivo = collections.Counter(), collections.Counter()
    for k, dst in (("P", propio), ("I", inclusivo)):
        b = cuenta(tb, k)
        b.subtract(cuenta(ta, k))
        for x, n in b.items():
            if n <= 0:
                continue
            y = x - off
            i = bisect.bisect_right(st, y) - 1
            if i >= 0 and y < syms[i][0] + max(syms[i][1], 4):
                dst[syms[i][2]] += n

    def nm(*flags):
        out = subprocess.run(["nm", "-n", "-S", *flags, elf], capture_output=True, text=True).stdout
        return [l.split(" ", 3) for l in out.splitlines() if len(l.split(" ", 3)) == 4 and l.split(" ", 3)[2] in "tTwW"]

    crudo, legible = nm(), nm("-C")
    assert len(crudo) == len(legible)
    por_nombre = collections.defaultdict(list)
    for a, b in zip(crudo, legible):
        por_nombre[b[3]].append(a[3])
    orden = [n for n, _ in propio.most_common()] + [n for n, _ in inclusivo.most_common() if n not in propio]
    vistos = set()
    for n in orden:
        for mg in por_nombre.get(n, []):
            if mg not in vistos and not mg.startswith("$"):
                vistos.add(mg)
                print(mg)


if __name__ == "__main__":
    main()
