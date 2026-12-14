#!/usr/bin/env python3
"""resta.py A B SALIDA: perfil-host B menos A (misma corrida), en el mismo formato."""
import re, sys
def leer(p):
    t = open(p).read()
    hil, cur = {}, None
    for l in t.splitlines():
        m = re.match(r"hilo (\d+) muestras (\d+)", l)
        if m: cur = int(m.group(1)); hil[cur] = {"n": int(m.group(2)), "P": {}, "I": {}}; continue
        m = re.match(r"([PI]) (\d+) 0x([0-9a-f]+) (\d+)", l)
        if m: hil[int(m.group(2))][m.group(1)][int(m.group(3), 16)] = int(m.group(4))
    seg = int(re.search(r"segundos (\d+)", t).group(1))
    ancla = re.search(r"ancla arrancar 0x[0-9a-f]+", t).group(0)
    return hil, seg, ancla
a, sa, _ = leer(sys.argv[1]); b, sb, ancla = leer(sys.argv[2])
out = [ancla, f"segundos {sb - sa}"]
for t, h in b.items():
    ha = a.get(t, {"n": 0, "P": {}, "I": {}})
    n = h["n"] - ha["n"]
    if n <= 0: continue
    out.append(f"hilo {t} muestras {n}")
    for k in "PI":
        d = {ad: v - ha[k].get(ad, 0) for ad, v in h[k].items()}
        for ad, v in sorted(d.items(), key=lambda x: -x[1])[:2000]:
            if v > 0: out.append(f"{k} {t} 0x{ad:x} {v}")
open(sys.argv[3], "w").write("\n".join(out) + "\n")
