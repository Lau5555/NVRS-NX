#!/usr/bin/env python3
"""perfil-asm.py DIR ORDEN [ARG] [--hilo N]: el perfil del host (`perfil-host.txt`) contra el ELF, a nivel de
instrucción. DIR tiene `perfil-host.txt` (o `perfil-D.txt`) y `nvhost.elf` (un enlace duro al ELF del mismo
build: `ln ~/fnv/nro/bNN/nvhost-bNN.elf DIR/nvhost.elf`).

Órdenes:
  funciones          tiempo propio por función real (sin inlining; las copias `.llvm.N` aparte)
  prologos           de las 60 funciones más calientes, qué parte de sus muestras cae en guardar y
                     restaurar registros (stp/ldp de x19-x30, d8-d15, ajuste de sp): las candidatas a
                     separar el camino común del raro (bloques 81-83)
  lineas FUNCION     el tiempo de FUNCION (nombre exacto de `nm -C`, todas sus copias) por línea propia
                     más interna (el código de crates/, no el de std)
  asm FUNCION [MIN]  el desensamblado de cada copia de FUNCION con más de 20 muestras, con las muestras por
                     instrucción (sólo las de MIN o más, si se da)

Usa llvm-nm-21, llvm-objdump-21 y llvm-addr2line-21 de la PC: el addr2line de devkitA64 se queda sin
memoria con ciertas direcciones del ELF de ~650 MB (16/12). Hilo por omisión: 5 (el principal en las
corridas de la escena fija; mirar `hilo N muestras` en el archivo).
"""
import bisect
import collections
import pathlib
import re
import subprocess
import sys

NM, OBJDUMP, A2L = "llvm-nm-21", "llvm-objdump-21", "llvm-addr2line-21"


def cargar(d: pathlib.Path, hilo: str):
    p = d / "perfil-host.txt"
    if not p.exists():
        p = d / "perfil-D.txt"
    t = p.read_text()
    ancla = int(re.search(r"ancla arrancar 0x([0-9a-f]+)", t).group(1), 16)
    elf = str(d / "nvhost.elf")
    nm = subprocess.run([NM, "-C", "-S", "--defined-only", elf], capture_output=True, text=True).stdout
    arrancar = next(
        int(l.split()[0], 16) for l in nm.splitlines() if l.rstrip().endswith(" nvhost::perfil_host::arrancar")
    )
    off = ancla - arrancar
    c = collections.Counter()
    for a, n in re.findall(rf"^P {hilo} 0x([0-9a-f]+) (\d+)", t, re.M):
        c[int(a, 16) - off] += int(n)
    syms = []
    for l in nm.splitlines():
        q = l.split(" ", 3)
        if len(q) == 4 and q[2] in "tT":
            syms.append((int(q[0], 16), int(q[1], 16), q[3]))
    syms.sort()
    return elf, c, syms


def copias(syms, nombre):
    return [(s, sz) for s, sz, n in syms if n == nombre or n.startswith(nombre + " (.llvm.")]


def desensamblar(elf, s, sz):
    d = subprocess.run(
        [OBJDUMP, "-d", "--no-show-raw-insn", "-C", f"--start-address={s:#x}", f"--stop-address={s + sz:#x}", elf],
        capture_output=True,
        text=True,
    ).stdout
    for l in d.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\s+(\S+)\s*(.*)", l)
        if m:
            yield int(m.group(1), 16), m.group(2), m.group(3)


def main():
    args = [a for a in sys.argv[1:]]
    hilo = "5"
    if "--hilo" in args:
        i = args.index("--hilo")
        hilo = args[i + 1]
        del args[i : i + 2]
    d, orden, resto = pathlib.Path(args[0]), args[1], args[2:]
    elf, c, syms = cargar(d, hilo)
    tot = sum(c.values()) or 1
    starts = [s[0] for s in syms]

    def funcion_de(a):
        i = bisect.bisect_right(starts, a) - 1
        return i if i >= 0 and a < syms[i][0] + syms[i][1] else None

    if orden in ("funciones", "prologos"):
        per = collections.Counter()
        for a, n in c.items():
            i = funcion_de(a)
            if i is not None:
                per[i] += n
        print(f"muestras del hilo {hilo}: {tot}")
        if orden == "funciones":
            for i, n in per.most_common(80):
                print(f"{100 * n / tot:6.2f}%  {syms[i][2][:120]}")
            return
        for i, n in per.most_common(60):
            s, sz, nombre = syms[i]
            guardar = 0
            for a, op, ar in desensamblar(elf, s, sz):
                if (
                    op in ("stp", "ldp", "str", "ldr")
                    and "sp" in ar
                    and re.search(r"\b(x(19|2[0-9])|x29|x30|d(8|9|1[0-5]))\b", ar)
                ) or (op in ("sub", "add") and ar.startswith("sp, sp")):
                    guardar += c.get(a, 0)
            print(
                f"{100 * n / tot:5.2f}%  prólogo/epílogo {100 * guardar / n:4.0f}% "
                f"({100 * guardar / tot:4.2f}% del hilo)  {sz:5d} B  {nombre[:95]}"
            )
        return

    nombre = resto[0]
    if orden == "asm":
        minimo = int(resto[1]) if len(resto) > 1 else 0
        for s, sz in copias(syms, nombre):
            n = sum(v for a, v in c.items() if s <= a < s + sz)
            if n < 20:
                continue
            print(f"== {s:#x} {sz} B, {n} muestras ({100 * n / tot:.2f}%)")
            for a, op, ar in desensamblar(elf, s, sz):
                k = c.get(a, 0)
                if k >= minimo:
                    print(f"{k:5d} {a:x} {op} {ar[:90]}")
        return

    if orden == "lineas":
        dirs = [(a, v) for s, sz in copias(syms, nombre) for a, v in c.items() if s <= a < s + sz]
        n = sum(v for _, v in dirs)
        print(f"{nombre}: {n} muestras ({100 * n / tot:.2f}% del hilo)")
        out = subprocess.run(
            [A2L, "-a", "-i", "-f", "-C", "-e", elf], input="".join(f"{a:#x}\n" for a, _ in dirs),
            capture_output=True, text=True,
        ).stdout.splitlines()
        g, cur = {}, None
        for l in out:
            if re.match(r"^0x[0-9a-f]+$", l):
                cur = int(l, 16)
                g[cur] = []
            elif cur is not None:
                g[cur].append(l)
        propias = collections.Counter()
        for a, v in dirs:
            pares = [(g[a][i], g[a][i + 1]) for i in range(0, len(g[a]) - 1, 2)]
            nuestras = [re.sub(r".*/crates/", "", loc) for _, loc in pares if "/crates/" in loc]
            propias[nuestras[0] if nuestras else "?"] += v
        for k, v in propias.most_common(25):
            print(f"{v:6d}  {k}")
        return
    sys.exit(__doc__)


if __name__ == "__main__":
    main()
