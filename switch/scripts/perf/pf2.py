#!/usr/bin/env python3
"""perfil_funciones.py PERFIL ELF HILO [top]: tiempo propio del hilo agregado por función (nm -S), y por categoría."""
import re, subprocess, sys, pathlib, bisect, collections
perfil, elf = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]).resolve()
# PERFIL puede ser "B.txt-A.txt": se resta A de B por dirección (sin recorte).
hilo = int(sys.argv[3]); top = int(sys.argv[4]) if len(sys.argv) > 4 else 50
IMG = "bevy-horizon-toolchain:local"; BIN = "/opt/devkitpro/devkitA64/bin/aarch64-none-elf-"
nm = subprocess.run(["podman","run","--rm","-v",f"{elf.parent}:/b:Z",IMG,BIN+"nm","-C","-S","--defined-only",f"/b/{elf.name}"],capture_output=True,text=True).stdout
syms=[]
ancla_elf=None
for l in nm.splitlines():
    p=l.split(" ",3)
    if len(p)==4 and p[2] in "tTwW":
        a=int(p[0],16); s=int(p[1],16); syms.append((a,s,p[3]))
        if p[3]=="nvhost::perfil_host::arrancar": ancla_elf=a
    elif len(p)==3 and p[2].endswith("nvhost::perfil_host::arrancar"): pass
syms.sort(); starts=[s[0] for s in syms]
def leer(path):
    txt=open(path).read(); n=0; d=collections.Counter()
    for l in txt.splitlines():
        m=re.match(r"hilo (\d+) muestras (\d+)",l)
        if m and int(m.group(1))==hilo: n=int(m.group(2))
        m=re.match(r"P (\d+) 0x([0-9a-f]+) (\d+)",l)
        if m and int(m.group(1))==hilo: d[int(m.group(2),16)]+=int(m.group(3))
    return txt,n,d
partes=str(sys.argv[1]).split(",")
txt,n,d=leer(partes[0])
if len(partes)>1:
    _,na,da=leer(partes[1]); n-=na; d.subtract(da)
ancla=int(re.search(r"ancla arrancar 0x([0-9a-f]+)",txt).group(1),16); off=ancla-ancla_elf
P=[(a-off,v) for a,v in d.items() if v>0]
print("muestras con dirección:",sum(v for _,v in P),"de",n)
def fn(a):
    i=bisect.bisect_right(starts,a)-1
    if i>=0 and a<syms[i][0]+max(syms[i][1],1): return syms[i][2]
    return "??"
por=collections.Counter(); cat=collections.Counter()
def categoria(f):
    if f.startswith("svc") or "mutex" in f or "rmutex" in f or "condvar" in f.lower(): return "esperas/candados (svc, mutex)"
    if f.startswith("<engine_core::engine::Engine>") or "x87" in f or "engine_core::typed::moved" in f or "engine_core::mem::" in f: return "maquinaria de nv-rs (call/vcall/pila/x87/memoria)"
    if re.search(r"::fn_[0-9a-f]{8}|::run_[0-9a-f]{8}",f): return "código TRADUCIDO del exe (fn_/run_)"
    if f.startswith("engine_typed::") or f.startswith("engine_platform::") : return "NATIVO (engine_typed / plataforma)"
    if f in ("memcpy","memset","memmove") or f.startswith("__"): return "libc (memcpy, memset...)"
    return "otros"
for a,v in P:
    f=fn(a)[:300]
    por[f]+=v; cat[categoria(f)]+=v
print(f"hilo {hilo}: {n} muestras")
print("\n== por categoría (tiempo propio)")
for k,v in cat.most_common(): print(f"  {100*v/n:5.1f}%  {k}")
print(f"\n== top {top} funciones (tiempo propio)")
for k,v in por.most_common(top): print(f"  {100*v/n:5.2f}%  [{categoria(k)[:8]}] {k}")
