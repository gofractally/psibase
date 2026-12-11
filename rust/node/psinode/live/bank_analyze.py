#!/usr/bin/env python3
"""bank_analyze.py <work dir> [first block] [last block] [node]: the merge thread and the sizes of a bank_bench.py
chain, from a node's files and log (the node may run): the block deltas, how long after each checkpoint block its
set's file was written, the schedule (merge-state.txt), and every delta any set named with its size beside the sum
of its block deltas. `node` is the node's directory under the work directory (default prod)."""
import json, os, re, sys, statistics
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bank_bench as b
work = sys.argv[1]; node = os.path.join(work, sys.argv[4] if len(sys.argv) > 4 else 'prod')
log = open(os.path.join(node, 'log'), errors='replace').read()
produced = {int(m.group(2)[:8], 16): b.parse_time(m.group(1)) for m in b.PRODUCED.finditer(log)}
sets = [(b.parse_time(m.group(1)), int(m.group(2)), m.group(3), int(m.group(4))) for m in b.DELTA_SET.finditer(log)]
deltas = os.path.join(node, 'state', 'state-deltas')
sizes = {int(f[:8], 16): os.path.getsize(os.path.join(deltas, f)) for f in os.listdir(deltas) if f.endswith('.delta')}
lo = int(sys.argv[2]) if len(sys.argv) > 2 else 2
hi = int(sys.argv[3]) if len(sys.argv) > 3 else max(sizes)
print('block deltas: %d files, %d bytes; blocks %d..%d: %d bytes' % (len(sizes), sum(sizes.values()), lo, hi, sum(v for k, v in sizes.items() if lo <= k <= hi)))
setdir = os.path.join(deltas, 'sets')
lags = sorted(((os.path.getmtime(os.path.join(setdir, f)) - produced[int(f[:8], 16)], int(f[:8], 16), len(re.findall(rb'[0-9a-f]{8}-[0-9a-f]{8}', open(os.path.join(setdir, f), 'rb').read())))
        for f in os.listdir(setdir) if f.endswith('.set') and int(f[:8], 16) in produced), key=lambda x: x[1])
if lags:
    v = [l[0] for l in lags]
    print('checkpoints finished: %d (blocks %d..%d); seconds from the checkpoint block being produced to the file of its set being written (file time - log time): median %.2f, max %.2f (at block %d)' % (
        len(lags), lags[0][1], lags[-1][1], statistics.median(v), max(v), max(lags)[1]))
    print('  per checkpoint (block: seconds, deltas in the set):', ' '.join('%d:%.1f/%d' % (c, t, n) for (t, c, n) in lags))
state = open(os.path.join(deltas, 'merge-state.txt')).read()
print('merge-state.txt:'); print(state[:3000])
merged = os.path.join(deltas, 'merged')
files = {f[:-6]: os.path.getsize(os.path.join(merged, f)) for f in os.listdir(merged) if f.endswith('.delta')}
print('merged/: %d files, %d bytes' % (len(files), sum(files.values())))
# every set's block names its deltas: name -> (id) ; sizes from the files
import hashlib
seen = {}
for f in sorted(os.listdir(os.path.join(deltas, 'sets'))):
    data = open(os.path.join(deltas, 'sets', f), 'rb').read()
    i = 0
    for m in re.finditer(rb'\x0a\x24\x01[\x55\x70]\x12\x20(.{32})\x12\x11([0-9a-f]{8})-([0-9a-f]{8})', data, re.S):
        seen[(int(m.group(2), 16), int(m.group(3), 16))] = m.group(1).hex()
print('every delta any set named (range: bytes, of the sum of its block deltas):')
for (a, z), ident in sorted(seen.items(), key=lambda kv: (kv[0][0], kv[0][1])):
    size = files.get(ident)
    if size is None and a == z: size = sizes.get(a)
    total = sum(sizes.get(n, 0) for n in range(a, z + 1))
    print('  %6d-%6d %5d blocks: %12s bytes; block deltas %12d; ratio %s' % (a, z, z - a + 1, size, total, '%.3f' % (size / total) if size and total else '-'))
