# Busca en el ELF de una build los bucles que sólo suman y comparan el contador (add x,x,#n; cmp; b.ne a esa suma).
# Con paso 16 y dentro de una comparación de textos es el error del compilador que cerraba la b254 al cargar.
# Uso: bucles_vacios.py ELF SÍMBOLOS(nm -C ordenado por dirección) CUÁNTOS
import bisect, os, subprocess, sys
f,sy=sys.argv[1:3]
import numpy as np
b=open(f,'rb'); b.seek(0x10000)
l=[l for l in subprocess.run(['readelf','-SW',f],capture_output=True,text=True).stdout.split('\n') if ' .text ' in l][0].split('PROGBITS')[1].split()
sz=int(l[2],16)
w=np.frombuffer(b.read(sz),dtype='<u4')
a0=w[:-2];a1=w[1:-1];a2=w[2:]
add=(a0&0xFF800000)==0x91000000            # add x,x,#imm
same=(a0&31)==((a0>>5)&31)
cmp_=((a1&0xFFE0FC1F)==0xEB00001F)|((a1&0xFF80001F)==0xF100001F)
bne=(a2&0xFF00001F)==0x54000001
off=((a2>>5)&0x7FFFF)==0x7FFFE   # -2 instrucciones
uses=((a1>>5)&31)==(a0&31); uses2=((a1>>16)&31)==(a0&31)
idx=np.nonzero(add&same&cmp_&bne&off&(uses|uses2))[0]
A=[];N=[]
for x in open(sy,errors='replace'):
    p=x.rstrip('\n').split(' ',2);A.append(int(p[0],16));N.append(p[2])
print(os.path.basename(f),len(idx),'bucles vacíos')
for i in idx[:int(sys.argv[3])]:
    v=int(i)*4; k=bisect.bisect_right(A,v)-1; print(hex(v),'paso',(int(w[i])>>10)&0xfff,N[k][:190])
