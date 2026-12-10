import sys, csv, numpy as np, random
sys.argv=[sys.argv[0],'/tmp/claim-gas/empty.csv']
open('/tmp/claim-gas/empty.csv','w').write('service,category\n')
exec(open('/tmp/claim-gas/model.py').read().split("for svc,n in [('verify-k1',NK)")[0])
random.seed(1)
V=[]
for r in csv.reader(open('/tmp/claim-gas/n100000.csv')):
    if r[0]=='verify-k1' and r[2]=='random' and r[10]=='1' and random.random()<0.4: V.append(r)
f=[k1feat(int(r[14],16),int(r[15],16))+divsteps(int(r[13],16)) for r in V]
import collections
print('N dist',sorted(collections.Counter(x[3] for x in f).items()), 'J max',max(x[4] for x in f))
fit('k1 random valid compressed',f,[int(r[5]) for r in V],['nA','nG','bits','N','J'])
