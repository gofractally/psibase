#!/usr/bin/env python3
"""Merged state deltas and joining from a delta set, on real nodes
(doc/consensus/state-deltas.md, sections 10 to 12).

Every node runs with a fan-out of 4 and a lowest level of 1
(PSINODE_RS_STATE_DELTA_MERGE), so a checkpoint comes every 4 blocks, a
delta of level 2 every 16, of level 3 every 64, and with a small rate, so
that the larger merges take their place several checkpoints after they
are decided. Every merge waits a quarter of a second with its file
written and not yet named (PSINODE_RS_TEST_STATE_DELTA_MERGE_LATE_MS), so
that a node can be killed in the middle of a merge.

  a  a psinode-rs that produces a chain booted from the build's packages,
     while accounts are created on it all the time
  b  a psinode-rs that takes a's blocks as a peer from the first block
     and runs every one (it "replayed"); it merges by the same rule
  c  a database that psinode-rs-delta-sync fills from a's delta set (the
     base, the merged deltas after it) and then the block deltas after
     the checkpoint; then a psinode-rs on it, as a's peer
  d  the same as c, after a was killed in the middle of a merge and
     started again

Checked: a's sets come to hold a base that moved and deltas of two
levels or more; b's set at every checkpoint is a's, byte for byte; c and
d are joined from a set (not from block 2) and have the state of a and b
at a's head; c, which goes on merging from the state it was given, has
a's set at later checkpoints; a killed (SIGKILL) while a merge's file is
half written starts again, and its sets at every checkpoint, before and
after, are still b's, which was never stopped.

  state_delta_merge_live.py --build <cmake build dir> --psinode-rs <binary> --work <empty dir>
"""
import argparse
import hashlib
import os
import re
import signal
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import socket_paths  # noqa: E402
from state_deltas_live import Node, same_state, unix_get, wait  # noqa: E402

FAN_OUT, LOWEST_LEVEL = 4, 1
NAME = re.compile(rb'[0-9a-f]{8}-[0-9a-f]{8}')


def deltas_dir(node):
    return os.path.join(node.dir, 'state', 'state-deltas')


def sets_of(node):
    """checkpoint -> the bytes of the set's directory block."""
    d = os.path.join(deltas_dir(node), 'sets')
    out = {}
    if os.path.isdir(d):
        for f in os.listdir(d):
            if f.endswith('.set'):
                with open(os.path.join(d, f), 'rb') as fh:
                    out[int(f[:8], 16)] = fh.read()
    return out


def ranges_of(block):
    return [(int(n[:8], 16), int(n[9:], 16)) for n in NAME.findall(block)]


def the_set(node):
    return unix_get(node.socket, '/native/admin/rs/state-delta-set', timeout=10)


def partial_files(node):
    d = os.path.join(deltas_dir(node), 'merged')
    return [f for f in os.listdir(d) if f.endswith('.partial')] if os.path.isdir(d) else []


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--build', required=True)
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--work', required=True)
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--packages', nargs='*', default=['Minimal', 'Explorer', 'AuthSig'])
    # bytes a block: small, so that the merges of the boot's deltas take
    # their place several checkpoints after they are decided
    parser.add_argument('--rate', type=int, default=3000000)
    parser.add_argument('--late-ms', type=int, default=250)
    parser.add_argument('--blocks', type=int, default=150, help='how far a runs before c joins')
    args = parser.parse_args()
    args.work = os.path.abspath(args.work)
    os.makedirs(args.work, exist_ok=True)
    if os.listdir(args.work):
        sys.exit('--work must be empty')
    psibase = os.path.join(args.build, 'rust', 'release', 'psibase')
    sync = os.path.join(os.path.dirname(args.psinode_rs), 'psinode-rs-delta-sync')
    env = {'PSINODE_RS_STATE_DELTA_MERGE': '%d,%d,%d' % (FAN_OUT, LOWEST_LEVEL, args.rate),
           'PSINODE_RS_TEST_STATE_DELTA_MERGE_LATE_MS': str(args.late_ms),
           # (every set is kept: the sets of every checkpoint are compared)
           'PSINODE_RS_STATE_DELTA_SLOWEST_RATE': '1'}
    nodes = []
    failures = []
    stop_load = threading.Event()

    def check(ok, text):
        print(('ok    ' if ok else 'FAIL  ') + text, flush=True)
        if not ok:
            failures.append(text)

    def node(name, **kw):
        n = Node(args, name, **kw)
        n.env = dict(env)
        return n

    def same_sets(x, y, what, least=1):
        sx, sy = sets_of(x), sets_of(y)
        both = sorted(set(sx) & set(sy))
        differ = [c for c in both if sx[c] != sy[c]]
        check(len(both) >= least and not differ,
              '%s: %d checkpoints of both (%s to %s)%s' % (what, len(both), both[0] if both else '-', both[-1] if both else '-',
                                                           ', differing at %s' % differ[:5] if differ else ''))
        return both

    try:
        a = node('a', producer=True).start()
        nodes.append(a)
        b = node('b', peers=[a.socket]).start()
        nodes.append(b)
        source = '--package-source=' + os.path.join(args.build, 'share', 'psibase', 'packages')
        started = time.time()
        r = subprocess.run([psibase, 'boot'] + a.node_args() + ['-p', 'a', source] + args.packages,
                           capture_output=True, text=True, timeout=900)
        check(r.returncode == 0, 'boot %s in %.0f s%s' % (' '.join(args.packages), time.time() - started,
                                                          '' if r.returncode == 0 else ': ' + (r.stdout + r.stderr)[-400:]))
        wait('a has a chain', lambda: a.head()[0] >= 3)

        created = [0]

        def load():
            i = 0
            while not stop_load.is_set():
                r = subprocess.run([psibase, 'create'] + a.node_args() + ['-i', 'merge%04d' % i], capture_output=True, text=True, timeout=120)
                if r.returncode == 0:
                    created[0] += 1
                    i += 1
                else:
                    time.sleep(0.5)
        loader = threading.Thread(target=load, daemon=True)
        loader.start()

        wait('a reaches block %d' % args.blocks, lambda: a.head()[0] >= args.blocks, limit=args.blocks * 3 + 120)
        wait('a has a set with a delta of level 2 or more',
             lambda: any(d['kind'] != 'base' and d['kind'] >= 2 for d in the_set(a)['deltas']), limit=300)
        status = the_set(a)
        print('      a\'s set at block %d: %s' % (status['checkpoint'], ' '.join(
            '%d-%d:%s:%d' % (d['first'], d['last'], d['kind'], d['size']) for d in status['deltas'])))
        history = sets_of(a)
        firsts = []
        for c in sorted(history):
            first = ranges_of(history[c])[0]
            if not firsts or firsts[-1] != first:
                firsts.append(first)
        levels = set()
        for c in sorted(history):
            for first, last in ranges_of(history[c])[1:]:
                levels.add(last - first + 1)
        check(len(firsts) >= 2 and firsts[0] == (2, FAN_OUT ** LOWEST_LEVEL - 1),
              'the base came to be (the first delta of the first set, blocks %d-%d) and moved: the first delta of a\'s sets was %s' % (firsts[0] + (firsts,)))
        check(len([n for n in levels if n in (4, 16, 64, 256)]) >= 2, 'deltas of two levels or more stood after the base: of %s blocks' % sorted(levels))
        check(status['deltas'][0]['kind'] == 'base' and status['id'] == hashlib.sha256(history[status['checkpoint']]).hexdigest(),
              'the set id a gives is the sha256 of the set\'s block, and its first delta is the base')
        wait('b has a\'s checkpoint', lambda: max(sets_of(b), default=0) >= status['checkpoint'], limit=180)
        same_sets(a, b, 'b, which ran every block, has a\'s set at every checkpoint', least=10)

        # c: from a's set, then the block deltas after it
        c = node('c', peers=[a.socket])
        started = time.time()
        r = subprocess.run([sync, c.dir, a.socket], capture_output=True, text=True, timeout=900)
        out = (r.stdout + r.stderr).strip()
        check(r.returncode == 0, 'psinode-rs-delta-sync from a\'s set in %.1f s: %s' % (time.time() - started, out.replace('\n', ' | ')))
        joined = re.search(r'Delta set at block (\d+) ([0-9a-f]+): (\d+) deltas, (\d+) bytes', out)
        check(joined is not None and int(joined.group(1)) >= 100, 'c took a delta set: %s' % (joined.group(0) if joined else 'none'))
        if joined:
            at = int(joined.group(1))
            check(joined.group(2) == hashlib.sha256(sets_of(a)[at]).hexdigest(), 'the set c took is a\'s set at block %d' % at)
        tail = re.search(r'Applied (\d+) state deltas', out)
        check(tail is not None and int(tail.group(1)) < 40, 'and then %s block deltas, not every block\'s' % (tail.group(1) if tail else '?'))
        c.start()
        nodes.append(c)
        wait('c reaches a', lambda: c.head()[0] >= a.head()[0] - 1)
        check(same_state(a, c), 'c, joined from the set and run from there, has a\'s state at a\'s head')
        check(same_state(a, b), 'and so has b, which ran every block')
        joined_at = int(joined.group(1)) if joined else 0
        wait('c merges on', lambda: max(sets_of(c), default=0) >= joined_at + 24 and max(sets_of(a), default=0) >= joined_at + 24, limit=240)
        same_sets(a, c, 'c, merging on from the state it was given, has a\'s set at the checkpoints since', least=5)

        # a is killed while a merge's file is half written
        killed = False
        deadline = time.time() + 300
        while time.time() < deadline and not killed:
            partial = partial_files(a)
            if partial:
                a.child.send_signal(signal.SIGKILL)
                a.child.wait()
                a.child = None
                left = partial_files(a)
                killed = bool(left)
                check(killed, 'a killed with a merge under way: %s' % (left or partial))
                if not killed:
                    break
            else:
                time.sleep(0.01)
        if not killed and a.child is not None:
            check(False, 'a was never found in the middle of a merge')
        before = max(sets_of(a), default=0)
        a.start()
        check(a.child.poll() is None, 'a started again')
        wait('a makes sets again', lambda: max(sets_of(a), default=0) >= before + 24, limit=300)
        wait('b follows', lambda: max(sets_of(b), default=0) >= before + 24, limit=300)
        same_sets(a, b, 'a, killed in a merge and started again, still has b\'s set at every checkpoint', least=20)
        same_sets(a, c, 'and c\'s', least=8)

        d = node('d', peers=[a.socket])
        r = subprocess.run([sync, d.dir, a.socket], capture_output=True, text=True, timeout=900)
        out = (r.stdout + r.stderr).strip()
        joined = re.search(r'Delta set at block (\d+)', out)
        check(r.returncode == 0 and joined is not None and int(joined.group(1)) > before, 'd joins from a set a made after it started again: %s' % out.replace('\n', ' | '))
        d.start()
        nodes.append(d)
        wait('d reaches a', lambda: d.head()[0] >= a.head()[0] - 1)
        stop_load.set()
        loader.join(150)
        time.sleep(2)
        check(same_state(a, d) and same_state(a, b) and same_state(a, c), 'd, b and c have a\'s state at a\'s head (%d accounts were created meanwhile)' % created[0])
        final = the_set(a)
        print('      a\'s set at block %d: %s' % (final['checkpoint'], ' '.join(
            '%d-%d:%s:%d' % (x['first'], x['last'], x['kind'], x['size']) for x in final['deltas'])))
        print('      decided and not yet in place: %s' % final['decided'])
    except Exception as e:
        check(False, 'the run: %r' % (e,))
    finally:
        stop_load.set()
        for n in nodes:
            n.stop()
    socket_paths.finish(args.work, not failures, args.keep)
    print('FAILED: %d' % len(failures) if failures else 'PASSED')
    sys.exit(1 if failures else 0)


if __name__ == '__main__':
    main()
