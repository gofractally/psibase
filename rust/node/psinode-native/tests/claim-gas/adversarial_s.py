# usage: adversarial_s.py > try_s.txt
import random, sys, os
HERE=os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(HERE,'model.py')).read().split("for svc,n in [('verify-k1',NK)")[0].replace("rows=list(csv.DictReader(open(sys.argv[1])))",""))
random.seed(5)
def prefixJ(s,k,n=NK):
    f,g,eta=n,s,-1; J=0; done=0
    while True:
        i=62
        while True:
            z=0
            while z<i and not (g>>z)&1: z+=1
            g>>=z; eta-=z; i-=z; done+=z
            if done>=k: return J
            if i==0: break
            J+=1
            if eta<0:
                eta=-eta; f,g=g,-f
                lim=min(eta+1,i); m=((1<<lim)-1)&63; w=(f*g*(f*f-2))&m
            else:
                lim=min(eta+1,i); m=((1<<lim)-1)&15; w=f+(((f+1)&4)<<1); w=(-w*g)&m
            g+=f*w
        if g==0: return J
out=[]
# secp256k1: s by its low bits, keeping those that make the most inner iterations in the divsteps they decide
R=random.getrandbits(254)
beam=[1]
for k in range(2,254):
    cand=set()
    for v in beam:
        cand.add(v); cand.add(v|1<<(k-1))
    scored=[(prefixJ(v|(R>>k<<k),k),random.random(),v) for v in cand]
    scored.sort(reverse=True)
    beam=[v for _,_,v in scored[:48]]
full=sorted(((97*divsteps(v)[1]+1124*divsteps(v)[0],v) for v in beam),reverse=True)
half=(NK-1)//2
best=[v for _,v in full if 0<v<=half][:20]
for v in best: out.append(('verify-k1',v))
print('k1 beam: N,J of the best',[divsteps(v) for v in best[:5]], file=sys.stderr)
# then bits changed at random, by the model
def cost(v): N,J=divsteps(v); return 97*J+1124*N
cur=best[0]; c=cost(cur)
for it in range(40000):
    t=cur
    for _ in range(random.randint(1,3)): t^=1<<random.randrange(254)
    if not 0<t<=half: continue
    ct=cost(t)
    if ct>=c: cur,c=t,ct
print('k1 after changes: N,J',divsteps(cur), file=sys.stderr); out.append(('verify-k1',cur))
# P-256: by the model of Botan's inversion
halfr=(NR-1)//2
def costr(v): I,S,B=botan_inv(v,NR); return 274*I+75*S+39*B
for restart in range(6):
    cur=random.randrange(1,halfr); c=costr(cur)
    for it in range(25000):
        t=cur
        for _ in range(random.randint(1,3)): t^=1<<random.randrange(255)
        if not 0<t<=halfr: continue
        ct=costr(t)
        if ct>=c: cur,c=t,ct
    print('r1 restart',restart,'I,S,B',botan_inv(cur,NR),'model',c, file=sys.stderr); out.append(('verify-r1',cur)); out.append(('verify-br1',cur))
for svc,v in out: print(svc,'%064x'%v)
