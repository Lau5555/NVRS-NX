"""lee_perfil.py CARPETA HILO MS [propias] [inclusivas]: perfil de un hilo (corteB - corteA), por función."""
# sy.txt: nm -C --defined-only ELF | grep -iE " [tw] " | grep -vE " \$[xd]" | sort  (los $x/$d de aarch64 tapan los nombres)
import re,sys,collections,bisect,pathlib
D=pathlib.Path(sys.argv[1]);H=sys.argv[2];ms=float(sys.argv[3]);kp=int(sys.argv[4]) if len(sys.argv)>4 else 40;ki=int(sys.argv[5]) if len(sys.argv)>5 else 90
A=[];N=[]
for l in open('sy.txt',errors='replace'):
    a,_,n=l.rstrip('\n').split(' ',2);A.append(int(a,16));N.append(n)
anc=next(a for a,n in zip(A,N) if n=='nvhost::perfil_host::arrancar')
def leer(p):
    T=(D/p).read_text();b=int(re.search(r'arrancar 0x([0-9a-f]+)',T)[1],16);c={'I':collections.Counter(),'P':collections.Counter()}
    for m in re.finditer(rf'^([IP]) {H} 0x([0-9a-f]+) (\d+)',T,re.M):c[m[1]][int(m[2],16)-b+anc]+=int(m[3])
    x=re.search(rf'^hilo {H} muestras (\d+)',T,re.M);return c,int(x[1]) if x else 0
(a,na),(b,nb)=leer('corteA.txt'),leer('corteB.txt');n=nb-na
nom=lambda x:re.sub(r'\.llvm\.\d+| \(\)$','',N[bisect.bisect_right(A,x)-1])
print('hilo',H,'muestras',n,'escala',ms)
for t,k in(('P',kp),('I',ki)):
    c=collections.Counter()
    for ad,v in b[t].items():
        v-=a[t].get(ad,0)
        if v>0:c[nom(ad)]+=v
    print('=== PROPIO' if t=='P' else '=== INCLUSIVO')
    for f,v in c.most_common(k):print(f'{v*ms/n:6.2f} {f[:165]}')
