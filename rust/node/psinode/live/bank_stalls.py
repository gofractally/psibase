#!/usr/bin/env python3
"""Watches a psinode-rs that makes blocks for stalls: an interval between
two "Produced block" lines of its log that is longer than --gap seconds.

  bank_stalls.py <node directory> <pid> <seconds> <output directory>

Every 0.25 s it reads the new lines of <node directory>/log and the sizes
of the files of the database (state/segs, state/header, state/ptrs/*).
When no block was produced for --gap seconds it runs `sample <pid> 1` at
once (one second, 1 ms apart), so the sample is of the stall itself, and
notes the CPU time of every thread before and after.

Writes <output directory>/stalls.json: the rows (time, last block, sizes),
the stalls (block, seconds, sample file, the threads' CPU in it) and each
change of a file's size with the block it came at.
"""
import json
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from tps_bench import PRODUCED, parse_time  # noqa: E402
from bank_bench import thread_cpu  # noqa: E402


def sizes(state):
    out = {}
    for name in ('segs', 'header'):
        try:
            st = os.stat(os.path.join(state, name))
            out[name] = st.st_size
            out[name + '_disk'] = st.st_blocks * 512
        except OSError:
            pass
    for sub in ('ptrs', 'iref'):
        d = os.path.join(state, sub)
        try:
            out[sub] = sum(os.path.getsize(os.path.join(d, f)) for f in os.listdir(d))
        except OSError:
            pass
    return out


def main():
    gap = 1.3
    argv = sys.argv[1:]
    if '--gap' in argv:
        i = argv.index('--gap')
        gap = float(argv[i + 1])
        del argv[i:i + 2]
    directory, pid, seconds, out_dir = argv[0], int(argv[1]), float(argv[2]), argv[3]
    os.makedirs(out_dir, exist_ok=True)
    log = open(os.path.join(directory, 'log'), errors='replace')
    log.seek(0, 2)
    state = os.path.join(directory, 'state')
    rows, stalls, changes = [], [], []
    last_block, last_time, last_sizes = None, time.time(), sizes(state)
    sampled_for, pending_stall = None, {}
    pending = ''
    end = time.time() + seconds
    while time.time() < end:
        time.sleep(0.25)
        pending += log.read()
        whole, _, pending = pending.rpartition('\n')
        for m in PRODUCED.finditer(whole + '\n'):
            block, at = int(m.group(2)[:8], 16), parse_time(m.group(1))
            if last_block is not None and at - last_time > gap:
                stalls.append({'block': block, 'seconds': at - last_time})
                if sampled_for == last_block and 'sample' in pending_stall:
                    stalls[-1].update(pending_stall)
            last_block, last_time = block, at
        now = time.time()
        current = sizes(state)
        if current != last_sizes:
            changes.append({'t': now, 'after_block': last_block,
                            'grew': {k: current[k] - last_sizes.get(k, 0) for k in current if current[k] != last_sizes.get(k)}})
            last_sizes = current
        rows.append({'t': now, 'block': last_block, **current})
        if last_block is not None and now - last_time > gap and sampled_for != last_block:
            sampled_for = last_block
            name = os.path.join(out_dir, 'stall-after-%d.txt' % last_block)
            before = thread_cpu(pid)
            t = time.time()
            subprocess.run(['sample', str(pid), '1', '1', '-file', name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            after = thread_cpu(pid)
            wall = time.time() - t
            busy = {k: round((after.get(k, 0) - before.get(k, 0)) / wall, 3) for k in after}
            pending_stall = {'sample': name, 'sampled_after_seconds_without_a_block': now - last_time,
                             'threads_cores_in_sample': {k: v for k, v in sorted(busy.items(), key=lambda kv: -kv[1])[:10] if v > 0.005}}
    with open(os.path.join(out_dir, 'stalls.json'), 'w') as f:
        json.dump({'gap': gap, 'stalls': stalls, 'changes': changes, 'rows': rows}, f)
    print(json.dumps({'stalls': len(stalls), 'size_changes': len(changes), 'samples': len(os.listdir(out_dir)) - 1}))


if __name__ == '__main__':
    main()
