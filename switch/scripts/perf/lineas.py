#!/usr/bin/env python3
"""lineas.py DIR HILO: perfil-D.txt + nvhost.elf de DIR -> tiempo propio por línea (más interna y exterior)."""
import re,subprocess,collections,sys,os
d=sys.argv[1]; hilo=sys.argv[2] if len(sys.argv)>2 else '5'
os.chdir(d)
t=open('perfil-D.txt').read()
ancla=int(re.search(r'ancla arrancar 0x([0-9a-f]+)',t).group(1),16)
n=int(re.search(rf'hilo {hilo} muestras (\d+)',t).group(1))
P=[(int(a,16),int(c)) for a,c in re.findall(rf'^P {hilo} 0x([0-9a-f]+) (\d+)',t,re.M)]
img="bevy-horizon-toolchain:local"; B="/opt/devkitpro/devkitA64/bin/aarch64-none-elf-"
nm=subprocess.run(["podman","run","--rm","-v",".:/b:Z",img,B+"nm","-C","/b/nvhost.elf"],capture_output=True,text=True).stdout
ae=next(int(l.split()[0],16) for l in nm.splitlines() if l.rstrip().endswith(" nvhost::perfil_host::arrancar"))
off=ancla-ae
inp="".join(hex(a-off)+"\n0x0\n" for a,_ in P)
out=subprocess.run(["podman","run","--rm","-i","-v",".:/b:Z",img,B+"addr2line","-i","-f","-C","-e","/b/nvhost.elf"],input=inp,capture_output=True,text=True).stdout.splitlines()
pairs=[(out[i],out[i+1]) for i in range(0,len(out)-1,2)]
groups=[];cur=[];k=0
while k<len(pairs):
    fn,loc=pairs[k]
    if fn=='_start' and 'raw_vec/mod.rs:443' in loc:
        groups.append(cur);cur=[];k+=2;continue
    cur.append((re.sub(r'\(.*','',fn)[:80],re.sub(r' \(discriminator.*','',loc)));k+=1
def short(s):
    s=re.sub(r'.*/crates/','',s); s=re.sub(r'.*/library/','std/',s); s=re.sub(r'.*/registry/src/[^/]*/','reg/',s); s=re.sub(r'.*/libnx-[^/]*/','libnx/',s)
    return s
leaf=collections.Counter(); outer=collections.Counter(); filec=collections.Counter(); chain=collections.Counter()
for (a,c),g in zip(P,groups):
    if not g: continue
    leaf[short(g[0][1])+'  ['+g[0][0]+']']+=c
    outer[short(g[-1][1])+'  ['+g[-1][0]+']']+=c
    filec[short(g[-1][1]).split(':')[0]]+=c
    # first frame (from outside in) that is in engine-typed or engine-bs etc: the typed body line
    for fn,loc in reversed(g):
        pass
print('muestras',n,'atribuidas',sum(c for (a,c),g in zip(P,groups) if g),'grupos',len(groups),'direcciones',len(P))
print('--- por archivo (función exterior)')
for k2,v in filec.most_common(40): print(f'{100*v/n:6.2f}% {k2}')
print('--- por línea exterior')
for k2,v in outer.most_common(80): print(f'{100*v/n:6.2f}% {k2}')
print('--- por línea más interna')
for k2,v in leaf.most_common(60): print(f'{100*v/n:6.2f}% {k2}')
