import csv, sys, numpy as np
rows=list(csv.DictReader(open(sys.argv[1])))
NK=0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141
NR=0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551
PR=0xffffffff00000001000000000000000000000000ffffffffffffffffffffffff
def wnaf(k,w):
    # (count of nonzero digits, index of top digit + 1)
    cnt=0;i=0;top=0
    while k:
        if k&1:
            d=k&((1<<w)-1)
            if d>=(1<<(w-1)): d-=1<<w
            k-=d; cnt+=1; top=i+1
        k>>=1; i+=1
    return cnt,top
# secp256k1 lambda split
a1=0x3086d221a7d46bcde86c90e49284eb15; b1=-0xe4437ed6010e88286f547fa90abfe4c3
a2=0x114ca50f7a8e2f3f657c1108d9d44cfd8; b2=a1
LAM=0x5363ad4cc05c30e0a5261c028812645a122e22ea20816678df02967c1b23bd72
def rnd(a,b): return (2*a+b)//(2*b)
def split(k):
    c1=rnd(b2*k,NK); c2=rnd(-b1*k,NK)
    k1=k-c1*a1-c2*a2; k2=-c1*b1-c2*b2
    assert (k1+k2*LAM-k)%NK==0
    return k1,k2
def k1feat(u1,u2):
    lo,hi=u1&((1<<128)-1),u1>>128
    g=[wnaf(lo,8),wnaf(hi,8)]
    k1,k2=split(u2); a=[wnaf(abs(k1),5),wnaf(abs(k2),5)]
    nA=a[0][0]+a[1][0]; nG=g[0][0]+g[1][0]; bits=max(x[1] for x in a+g)
    return nA,nG,bits
def divsteps(s,n=NK):
    f,g,eta=n,s,-1; N=0;J=0
    while True:
        i=62; u,v,q,r=1,0,0,1
        while True:
            z=0
            while z<i and not (g>>z)&1: z+=1
            g>>=z; eta-=z; i-=z
            if i==0: break
            J+=1
            if eta<0:
                eta=-eta; f,g=g,-f
                lim=min(eta+1,i); m=((1<<lim)-1)&63; w=(f*g*(f*f-2))&m
            else:
                lim=min(eta+1,i); m=((1<<lim)-1)&15; w=f+(((f+1)&4)<<1); w=(-w*g)&m
            g+=f*w
        N+=1
        if g==0: return N,J
def botan_inv(s,n):
    I=S=B=0
    inv2=(n>>1)+1
    def div2(a,x):
        nonlocal S,B
        while a&1==0:
            a>>=1; S+=1
            if x&1: x=(x>>1)+inv2; B+=1
            else: x>>=1
        return a,x%n if x>=n else x
    x=1;b=s; b,x=div2(b,x); a=n-b; y=x; a,y=div2(a,y)
    while a!=b:
        I+=1; nx=(x+y)%n
        if b>a: b-=a; x=nx; b,x=div2(b,x)
        else: a-=b; y=nx; a,y=div2(a,y)
    return I,S,B
def fit(name,X,y,names):
    X=np.array(X,float); y=np.array(y,float)
    A=np.c_[np.ones(len(y)),X]; c,res,_,_=np.linalg.lstsq(A,y,rcond=None)
    pred=A@c; r2=1-((y-pred)**2).sum()/((y-y.mean())**2).sum()
    print(f"  {name}: n={len(y)} R2={r2:.5f} resid max {abs(y-pred).max():.0f}  const {c[0]:.0f} "+" ".join(f"{n}={v:.1f}" for n,v in zip(names,c[1:])))
    print("     feature ranges:"," ".join(f"{n}:[{X[:,i].min():.0f},{X[:,i].max():.0f}] mean {X[:,i].mean():.1f}" for i,n in enumerate(names)))
    return c
for svc,n in [('verify-k1',NK),('verify-r1',NR)]:
    print('==',svc)
    R=[r for r in rows if r['service']==svc]
    S=[r for r in R if r['category']=='sweep-s']
    if svc=='verify-k1':
        f=[divsteps(int(r['s'],16)) for r in S]
        fit('1/s: gas ~ outer iterations N, inner iterations J',f,[int(r['gas']) for r in S],['N','J'])
        import collections
        print('     N distribution',sorted(collections.Counter(x[0] for x in f).items()))
        U=[r for r in R if r['category'] in('sweep-u1','sweep-u2')]
        fit('u1*G+u2*Q: gas ~ A adds, G adds, top digit',[k1feat(int(r['u1'],16),int(r['u2'],16)) for r in U],[int(r['gas']) for r in U],['nA','nG','bits'])
        best=max((r for r in R if r['category']=='search-any'),key=lambda r:int(r['gas']))
        print('   best any:',best['gas'],'features nA,nG,bits',k1feat(int(best['u1'],16),int(best['u2'],16)),'N,J',divsteps(int(best['s'],16)))
        V=[r for r in R if r['category']=='random' and not r['error'] and r['compressed']=='1']
        if V: fit('random valid compressed: gas ~ nA,nG,bits,N,J',[k1feat(int(r['u1'],16),int(r['u2'],16))+divsteps(int(r['s'],16)) for r in V],[int(r['gas']) for r in V],['nA','nG','bits','N','J'])
    else:
        f=[botan_inv(int(r['s'],16),n) for r in S]
        fit('1/s: gas ~ subtractions I, halvings S, halvings that add B',f,[int(r['gas']) for r in S],['I','S','B'])
        def rf(u1,u2):
            c,top=wnaf(u2,5)
            # Booth windows of u1, width 6, that are not zero
            bits=u1.bit_length(); W=6; wins=(bits+W)//W if bits else 0; nz=0
            for i in range(wins):
                raw=((u1&((1<<W)-1))<<1) if i==0 else (u1>>(W*i-1))&((1<<(W+1))-1)
                if raw not in (0,(1<<(W+1))-1): nz+=1
            return c,top,nz
        U=[r for r in R if r['category'] in('sweep-u1','sweep-u2')]
        fit('u1*G+u2*Q: gas ~ wNAF-5 digits of u2, its length, Booth-6 windows of u1',[rf(int(r['u1'],16),int(r['u2'],16)) for r in U],[int(r['gas']) for r in U],['nQ','len','nG'])
        best=max((r for r in R if r['category']=='search-any'),key=lambda r:int(r['gas']))
        print('   best any:',best['gas'],'features nQ,len,nG',rf(int(best['u1'],16),int(best['u2'],16)),'I,S,B',botan_inv(int(best['s'],16),n))
        V=[r for r in R if r['category']=='random' and not r['error'] and r['compressed']=='1']
        if V: fit('random valid compressed: gas ~ nQ,len,nG,I,S,B',[rf(int(r['u1'],16),int(r['u2'],16))+botan_inv(int(r['s'],16),n) for r in V],[int(r['gas']) for r in V],['nQ','len','nG','I','S','B'])
