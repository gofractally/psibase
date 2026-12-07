#!/usr/bin/env python3
"""Reads a PSINODE_BLOCK_TIMING file (psinode-native/src/block_timing.rs,
branch claude/bench-block-finalize) and prints, for blocks grouped by their
number of transactions, each phase's time per block (median, min, p90) and
its share of the block's chain-thread total.

    block_timing_report.py FILE [--kind produced|applied] [--bucket LO-HI ...] [--skip N]

The total of a produced block is the sum of: start_block,
next_transaction, push_transaction, timer.save_consensus_record(before),
finish_block, and after.consensus+gc+record (which a line carries for the
block BEFORE it: the next block is started before those run). The total of
an applied block is execute_block + head.* (the replay tool's set_head).
"""
import re
import statistics
import sys

PRODUCED_TOTAL = ['start_block', 'next_transaction(callback)', 'push_transaction(proofs+execution+onTransaction)',
                  'timer.save_consensus_record(before)', 'finish_block', 'after.consensus+gc+record']
APPLIED_TOTAL = ['execute_block', 'head.link_entry+head_key', 'head.set_top_root(commit at database-sync)',
                 'head.set_head_cache+publish']
FIELD = re.compile(r' (\S[^=]*?)=(\d+)/(\d+)(?= \S[^=]*?=\d+/\d+|$)')


def parse(path, kind):
    blocks = []
    for line in open(path):
        line = line.rstrip('\n')
        m = re.match(r'kind=(\S+) block=(\d+) trx=(\d+) bytes=(\d+)', line)
        if not m or m.group(1) != kind:
            continue
        phases = {name: (int(ns), int(count)) for name, ns, count in FIELD.findall(line[m.end():])}
        blocks.append({'block': int(m.group(2)), 'trx': int(m.group(3)), 'bytes': int(m.group(4)), 'phases': phases})
    return blocks


def report(blocks, kind, label):
    if not blocks:
        print('%s: no blocks' % label)
        return
    total_names = PRODUCED_TOTAL if kind == 'produced' else APPLIED_TOTAL
    names = []
    for b in blocks:
        for n in b['phases']:
            if n not in names:
                names.append(n)
    totals = [sum(b['phases'].get(n, (0, 0))[0] for n in total_names) for b in blocks]
    trx = [b['trx'] for b in blocks]
    size = [b['bytes'] for b in blocks]
    print('\n== %s: %d blocks, transactions per block median %d (min %d, max %d), block bytes median %d ==' % (
        label, len(blocks), statistics.median(trx), min(trx), max(trx), statistics.median(size)))
    print('%-62s %10s %10s %10s %8s %7s' % ('phase', 'median us', 'min us', 'p90 us', 'share', 'calls'))

    def row(name, values, calls=''):
        values = sorted(values)
        med = statistics.median(values)
        p90 = values[int((len(values) - 1) * 0.9)]
        share = statistics.median([v / t if t else 0 for v, t in zip(per_block[name], totals)]) if name in per_block else 1.0
        print('%-62s %10.1f %10.1f %10.1f %7.2f%% %7s' % (name[:62], med / 1000, values[0] / 1000, p90 / 1000, share * 100, calls))

    per_block = {n: [b['phases'].get(n, (0, 0))[0] for b in blocks] for n in names}
    print('%-62s %10.1f %10.1f %10.1f %7s' % ('TOTAL (chain thread, see --help)', statistics.median(totals) / 1000,
                                             min(totals) / 1000, sorted(totals)[int((len(totals) - 1) * 0.9)] / 1000, '100%'))
    for n in names:
        calls = statistics.median([b['phases'].get(n, (0, 0))[1] for b in blocks])
        if n.endswith('(count)'):
            v = per_block[n]
            print('%-62s %10d %10d %10d' % (n, statistics.median(v), min(v), sorted(v)[int((len(v) - 1) * 0.9)]))
            continue
        row(n, per_block[n], '%d' % calls)


def main():
    args = sys.argv[1:]
    path, kind, buckets, skip = None, 'produced', [], 0
    while args:
        a = args.pop(0)
        if a == '--kind':
            kind = args.pop(0)
        elif a == '--bucket':
            lo, hi = args.pop(0).split('-')
            buckets.append((int(lo), int(hi)))
        elif a == '--skip':
            skip = int(args.pop(0))
        else:
            path = a
    blocks = parse(path, kind)[skip:]
    print('%s: %d %s blocks' % (path, len(blocks), kind))
    counts = {}
    for b in blocks:
        counts[b['trx']] = counts.get(b['trx'], 0) + 1
    print('transactions per block: histogram (count: blocks) %s' % ' '.join(
        '%d:%d' % kv for kv in sorted(counts.items())[:40]))
    for lo, hi in buckets or [(0, 10 ** 9)]:
        report([b for b in blocks if lo <= b['trx'] <= hi], kind, '%s blocks with %d..%d transactions' % (kind, lo, hi))


main()
