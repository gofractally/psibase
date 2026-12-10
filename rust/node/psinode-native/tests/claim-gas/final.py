import csv, sys, numpy as np, collections
data=collections.defaultdict(list); cats=collections.defaultdict(list)
for r in csv.reader(open(sys.argv[1])):
    if len(r)!=16 or r[0]=='service': continue
    if r[2]=='random' and not r[4]: data[(r[0],r[10])].append(int(r[5]))
    if r[2] in('same-key','same-hash','same-key-and-hash','chosen-u','search-any','search-valid') : cats[(r[0],r[2],r[10])].append(int(r[5]))
def q(g,p): return int(g[min(len(g)-1,int(np.ceil((len(g)-1)*p)))])
for (svc,comp),g in sorted(data.items()):
    g=np.sort(np.array(g)); m=g.mean(); sd=g.std()
    sk=((g-m)**3).mean()/sd**3 if sd else 0; ku=((g-m)**4).mean()/sd**4-3 if sd else 0
    print(f"{svc} comp={comp} n={len(g)} min {g[0]} med {q(g,.5)} p99 {q(g,.99)} p99.9 {q(g,.999)} max {g[-1]} mean {m:.0f} sd {sd:.0f} skew {sk:.2f} exkurt {ku:.2f} distinct {len(set(g))} max-mean={(g[-1]-m)/sd if sd else 0:.2f}sd")
    if svc!='verify-br1':
        lo,hi=g[0],g[-1]; nb=12; w=(hi-lo)//nb+1; c=collections.Counter(((g-lo)//w).tolist())
        print('   hist: '+' '.join(f"{lo+b*w}:{c[b]}" for b in range(nb)))
    else: print('   values:',sorted(collections.Counter(g.tolist()).items()))
for svc in ['verify-k1','verify-r1','verify-br1']:
    allg=np.sort(np.array(data[(svc,'0')]+data[(svc,'1')]))
    print(f"{svc} both encodings n={len(allg)} min {allg[0]} med {q(allg,.5)} p99 {q(allg,.99)} p99.9 {q(allg,.999)} max {allg[-1]}")
for k,g in sorted(cats.items()):
    print(k,'n',len(g),'min',min(g),'max',max(g))
