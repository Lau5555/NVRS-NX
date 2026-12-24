#!/usr/bin/env python3
"""Direcciones que una `typed_call!` nombra y que algo puede registrar encima.

Desde la b254 la consola llama a las nativas sin preguntar (`always_direct`, engine-core/src/typed/mod.rs), salvo las
direcciones de su lista. Este script busca las que faltarían: correrlo al integrar cambios de Phase.
Uso: python3 switch/scripts/perf/revisar_nativas.py [log con líneas "[typed] X registrado encima" ...]
"""
import collections, os, re, sys

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../crates")
NUM = r"0x[0-9a-fA-F_]{6,}"
valor = lambda s: int(s.replace("_", ""), 16)


def segundo_argumento(t, i):
    nivel, desde, vistos = 0, i, 0
    while i < len(t):
        c = t[i]
        if c in "([{":
            nivel += 1
        elif c in ")]}":
            if nivel == 0:
                return t[desde:i] if vistos == 1 else ""
            nivel -= 1
        elif c == "," and nivel == 0:
            if vistos == 1:
                return t[desde:i]
            vistos, desde = 1, i + 1
        i += 1
    return ""


textos = {}
for d, ds, fs in os.walk(RAIZ):
    ds[:] = [x for x in ds if x != "target"]
    for f in fs:
        if f.endswith(".rs"):
            p = os.path.relpath(os.path.join(d, f), RAIZ)
            textos[p] = open(os.path.join(d, f), errors="replace").read()
consts = collections.defaultdict(set)
for t in textos.values():
    for m in re.finditer(rf"const (\w+)\s*:\s*u32\s*=\s*({NUM})", t):
        consts[m[1]].add(valor(m[2]))
nombradas = collections.Counter()
for t in textos.values():
    for m in re.finditer(r"typed_call!\(", t):
        a = re.sub(r"//[^\n]*", "", segundo_argumento(t, m.end())).strip()
        for v in [valor(a)] if re.fullmatch(NUM, a) else consts.get(a.split("::")[-1], ()):
            nombradas[v] += 1
mod = textos["engine-core/src/typed/mod.rs"]
lista = {valor(x) for x in re.findall(NUM, mod.split("const fn always_direct")[1].split("impl Engine")[0])}

encima = collections.defaultdict(set)
for linea in open(os.path.join(RAIZ, "engine-core/data/overridable.tsv")):
    if linea.strip() and linea[0] != "#":
        encima[int(linea.split("\t")[0], 16)].add("overridable.tsv")
for log in sys.argv[1:]:
    for x in re.findall(r"\[typed\] ([0-9a-f]{8}) registrado encima", open(log, errors="replace").read()):
        encima[int(x, 16)].add(log)
clave = re.compile(r"register|wrap|addresses|replace|hook|patch|install|override")
for p, t in textos.items():
    motor = re.match(r"(engine|d3d9|wgpu|nvinspect)", p) and not p.startswith("engine-platform")
    if motor or "test" in p:
        continue
    propias = {m[1]: valor(m[2]) for m in re.finditer(rf"const (\w+)\s*:\s*u32\s*=\s*({NUM})", t)}
    for n, l in enumerate(t.split("#[cfg(test)]\nmod")[0].split("\n"), 1):
        if l.lstrip().startswith("//") or "e.call(" in l or "typed_call!" in l or not clave.search(l):
            continue
        for v in [valor(x) for x in re.findall(NUM, l)] + [propias[x] for x in re.findall(r"\b[A-Z][A-Z0-9_]{2,}\b", l) if x in propias]:
            encima[v].add(f"{p}:{n}")
print(f"{sum(nombradas.values())} llamadas nativas a {len(nombradas)} direcciones; {len(lista)} en la lista")
for v in sorted(encima):
    if nombradas[v] and v not in lista and v > 0x401000:
        print(f"REVISAR {v:08x}: {nombradas[v]} llamadas; {', '.join(sorted(encima[v]))[:150]}")
