import csv, sys, statistics as st, collections
path = sys.argv[1]
rows = list(csv.DictReader(open(path)))
def hw(h): return bin(int(h,16)).count('1') if h else 0
def bl(h): return int(h,16).bit_length() if h else 0
for svc in ['verify-k1','verify-r1','verify-br1']:
    R = [r for r in rows if r['service']==svc]
    if not R: continue
    print('=====', svc)
    for cat in ['random','same-key','same-hash','same-key-and-hash','special','chosen-u','search']:
        for comp in ['0','1']:
            g = sorted(int(r['gas']) for r in R if r['category']==cat and not r['error'] and r['compressed']==comp)
            if not g: continue
            n=len(g)
            q=lambda p: g[min(n-1, -(-(n-1)*p//10000))]
            print(f"{cat:18s} comp={comp} n={n:6d} min {g[0]} med {q(5000)} p99 {q(9900)} p99.9 {q(9990)} max {g[-1]} mean {st.mean(g):.0f} sd {st.pstdev(g):.0f} distinct {len(set(g))}")
    rnd = [r for r in R if r['category']=='random' and not r['error']]
    # histogram
    for comp in ['0','1']:
        g=[int(r['gas']) for r in rnd if r['compressed']==comp]
        if not g: continue
        lo,hi=min(g),max(g); nb=20; w=max(1,(hi-lo)//nb+1)
        c=collections.Counter((x-lo)//w for x in g)
        print(f" histogram comp={comp} bin width {w}")
        for b in range(nb):
            if c[b]: print(f"  {lo+b*w:>9} {c[b]:>6} {'#'*max(1,c[b]*60//max(c.values()))}")
    # correlations
    try:
        import numpy as np
        for comp in ['0','1']:
            S=[r for r in rnd if r['compressed']==comp]
            if len(S)<10: continue
            y=np.array([int(r['gas']) for r in S],float)
            feats={'hw(u1)':[hw(r['u1']) for r in S],'hw(u2)':[hw(r['u2']) for r in S],'hw(s)':[hw(r['s']) for r in S],'bits(s)':[bl(r['s']) for r in S],'hw(r)':[hw(r['r']) for r in S],'bits(u1)':[bl(r['u1']) for r in S],'bits(u2)':[bl(r['u2']) for r in S]}
            print(' corr comp='+comp, {k: round(float(np.corrcoef(np.array(v,float),y)[0,1]),3) if np.std(v)>0 else None for k,v in feats.items()})
    except ImportError: print('no numpy')
    if len(sys.argv)>2:
        for r in R:
            if r['category'] in ('special','chosen-u') :
                print(f"   {r['category']:9s} {r['name']:34s} c={r['compressed']} gas {r['gas']:>8} {r['error'][-28:]}")
        for r in R:
            if r['category']=='invalid':
                print(f"   invalid {r['name']:28s} c={r['compressed']} gas {r['gas']:>8} idx {r['gas_idx']:>8} {r['error'].split('message: ')[-1][:40]}")
