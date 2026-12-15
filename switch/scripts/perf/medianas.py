#!/usr/bin/env python3
"""medianas.py perf.txt NOMBRE: medianas de los tramos en el mundo (más de 100 draws, peor < 1,5 s)."""
import re, sys, statistics as st
rows = []
for l in open(sys.argv[1], errors="replace"):
    m = re.search(r"frame (\d+): ([\d.]+) FPS medios, ([\d.]+) ms por frame \(peor ([\d.]+) ms\).*?logica ([\d.]+).*?([\d.]+) draws por frame", l)
    if m and float(m.group(6)) > 100 and float(m.group(4)) < 1500:
        rows.append(tuple(float(m.group(i)) for i in (2, 3, 5, 6, 4)))
if rows:
    c = lambda i: st.median(r[i] for r in rows)
    print(f"{sys.argv[2]}: {len(rows)} tramos | {c(0):.1f} FPS | {c(1):.0f} ms | peor {c(4):.0f} | lógica {c(2):.0f} | draws {c(3):.0f} | rango {min(r[0] for r in rows)}–{max(r[0] for r in rows)}")
else:
    print(sys.argv[2] + ": sin tramos en el mundo")
