#!/usr/bin/env python3
"""State deltas through a restart (doc/consensus/state-deltas.md, "Through
a restart").

  a  a psinode-rs that produces
  b  a psinode-rs that takes a's blocks as a peer and checks every header
     against the delta it made itself

Both run with PSINODE_RS_TEST_STATE_DELTA_LATE_MS: the delta thread is that
late with every block's file, so that a node killed shortly after a block
has a head whose delta is in no file, every time.

  1  a is killed (SIGKILL) with nothing else going on
  2  a is killed while transactions are being pushed to it
  3  b is killed just after its head moved
  4  a is stopped cleanly (SIGTERM) just after its head moved

(1 and 2 are repeated, up to six times each, until a kill found a's head
without the file of its delta: with the thread late that is most moments.)

After each, the node is started again. Checked: a killed with a head that
has no delta file makes it again at start (its log says so) and produces;
the headers it then makes name deltas b made too (b accepts the blocks and
has a's state); a node stopped cleanly, and b however it was stopped, has
the file and makes nothing again.

  state_deltas_restart_live.py --build <cmake build dir> --psinode-rs <binary> --work <empty dir>
"""
import argparse
import os
import random
import signal
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import socket_paths  # noqa: E402
from state_deltas_live import Node, same_state, wait  # noqa: E402

AGAIN = 'made the state delta of the head again'


def log_count(node, text):
    with open(os.path.join(node.dir, 'psinode-rs.log'), errors='replace') as f:
        return f.read().count(text)


def delta_files(node):
    d = os.path.join(node.dir, 'state', 'state-deltas')
    return set(f for f in os.listdir(d) if f.endswith('.delta')) if os.path.isdir(d) else set()


def after_head_moves(node, sig, delay=0.1):
    """Signals the node `delay` s after its head moved. Returns the head."""
    before = node.head()
    deadline = time.time() + 30
    while time.time() < deadline:
        head = node.head()
        if head != before:
            time.sleep(delay)
            node.child.send_signal(sig)
            node.child.wait(120)
            node.child = None
            return head
        time.sleep(0.01)
    raise Exception('%s: the head did not move' % node.name)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--build', required=True)
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--work', required=True)
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--late-ms', type=int, default=700)
    parser.add_argument('--packages', nargs='*', default=['Minimal', 'Explorer', 'AuthSig'])
    args = parser.parse_args()
    args.work = os.path.abspath(args.work)
    os.makedirs(args.work, exist_ok=True)
    if os.listdir(args.work):
        sys.exit('--work must be empty')
    os.environ['PSINODE_RS_TEST_STATE_DELTA_LATE_MS'] = str(args.late_ms)
    psibase = os.path.join(args.build, 'rust', 'release', 'psibase')
    nodes, failures = [], []

    def check(ok, text):
        print(('ok    ' if ok else 'FAIL  ') + text, flush=True)
        if not ok:
            failures.append(text)

    def create(a, name, tries=1):
        for _ in range(tries):
            r = subprocess.run([psibase, 'create'] + a.node_args() + ['-i', name], capture_output=True, text=True, timeout=120)
            if r.returncode == 0:
                return True
            time.sleep(1)
        return False

    def follows(a, b, what):
        """a produces again, b accepts what it produces and has its state."""
        start = a.head()[0]
        try:
            wait('a produces', lambda: a.head()[0] >= start + 3, limit=60)
            wait('b follows', lambda: b.head()[0] >= start + 3, limit=60)
            ok = True
        except Exception as e:
            print('      %r' % (e,))
            ok = False
        check(ok, '%s: a produces from block %d on and b accepts its blocks' % (what, start + 1))
        check(ok and create(a, 'r%d' % int(time.time() * 10 % 10**9), tries=5) and same_state(a, b),
              '%s: after a transaction b has a\'s state at a\'s head' % what)
        check(log_count(b, 'as the state delta of the block before it') == 0, '%s: b refused no header' % what)

    try:
        a = Node(args, 'a', producer=True).start()
        nodes.append(a)
        source = '--package-source=' + os.path.join(args.build, 'share', 'psibase', 'packages')
        r = subprocess.run([psibase, 'boot'] + a.node_args() + ['-p', 'a', source] + args.packages,
                           capture_output=True, text=True, timeout=900)
        check(r.returncode == 0, 'boot' + ('' if r.returncode == 0 else ': ' + (r.stdout + r.stderr)[-400:]))
        wait('a has a chain', lambda: a.head()[0] >= 3)
        check(create(a, 'first', tries=20), 'a transaction')
        b = Node(args, 'b', peers=[a.socket]).start()
        nodes.append(b)
        wait('b reaches a', lambda: b.head()[0] >= a.head()[0] - 1)

        def kill_a(pushing):
            """Kills a at a moment of no particular kind and starts it
            again. Whether it made its head's delta again."""
            stop = threading.Event()

            def push():
                while not stop.is_set():
                    create(a, 'p%d' % (int(time.time() * 1000) % 10**10))
            pusher = threading.Thread(target=push)
            if pushing:
                pusher.start()
            time.sleep(2 + random.random())
            a.child.send_signal(signal.SIGKILL)
            a.child.wait(120)
            a.child = None
            stop.set()
            if pushing:
                pusher.join()
            before = log_count(a, AGAIN)
            a.start()
            return log_count(a, AGAIN) - before == 1

        # 1, 2: the producer, with nothing going on and with transactions
        # coming in. The delta thread is late, so most moments are ones
        # where the head's delta has no file yet; each is repeated until
        # one such was hit.
        for case, pushing in (('1', False), ('2', True)):
            again = []
            for attempt in range(6):
                again.append(kill_a(pushing))
                follows(a, b, '%s (kill %d, head\'s delta made again: %s)' % (case, attempt + 1, again[-1]))
                if again[-1]:
                    break
            check(any(again), '%s: a killed with a head whose delta had no file made it again at start (%d kills)' % (case, len(again)))
            check(log_count(a, 'cannot produce or check') == 0, '%s: a could always name the delta of its head' % case)

        # 3: the node that checks, just after a block
        head = after_head_moves(b, signal.SIGKILL)
        check(head[1].upper() + '.delta' in delta_files(b), '3: b was killed with block %d as its head and has the file of its delta' % head[0])
        b.start()
        check(log_count(b, AGAIN) == 0, '3: b made no delta again')
        follows(a, b, '3')

        # 4: a clean stop of the producer, just after a block
        before = log_count(a, AGAIN)
        head = after_head_moves(a, signal.SIGTERM)
        last = max(delta_files(a))
        check(int(last[:8], 16) >= head[0], '4: after a clean stop a has the file of its head\'s delta (block %d, newest file block %d)' % (head[0], int(last[:8], 16)))
        a.start()
        check(log_count(a, AGAIN) == before, '4: a made no delta again')
        follows(a, b, '4')
    except Exception as e:
        check(False, 'the run: %r' % (e,))
    finally:
        for node in nodes:
            node.stop()
    socket_paths.finish(args.work, not failures, args.keep)
    print('FAILED: %d' % len(failures) if failures else 'PASSED')
    sys.exit(1 if failures else 0)


if __name__ == '__main__':
    main()
