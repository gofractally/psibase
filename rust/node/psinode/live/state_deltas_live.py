#!/usr/bin/env python3
"""State deltas on real nodes (doc/consensus/state-deltas.md).

  a  a psinode-rs that produces a chain booted from the build's packages,
     with accounts created on it afterwards
  b  a psinode-rs that takes a's blocks as a peer: it runs every block,
     makes every block's delta, and accepts each header only if it names
     the delta it made
  c  a database that psinode-rs-delta-sync fills from a's deltas, running
     no service; then a psinode-rs on it, as a's peer, runs the blocks from
     there

Checked: a serves every block's delta and the header after it; b, and c
once it runs blocks, have a's state checksum at a's head, also after a
further transaction. Printed: the bytes of the deltas, and what the sync
took.

  state_deltas_live.py --build <cmake build dir> --psinode-rs <binary> --work <empty dir>

The build directory gives `rust/release/psibase` and
`share/psibase/packages`. Nothing listens on TCP: every node is reached
through the unix socket in its directory.
"""
import argparse
import json
import os
import socket
import subprocess
import sys
import time

HOST = 'x-admin.psibase.localhost'


def unix_get(path, target, timeout=120, raw=False):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    try:
        s.connect(path)
        s.sendall(('GET %s HTTP/1.1\r\nHost: %s\r\nConnection: close\r\n\r\n' % (target, HOST)).encode())
        data = b''
        while True:
            chunk = s.recv(1 << 20)
            if not chunk:
                break
            data += chunk
    finally:
        s.close()
    head, _, body = data.partition(b'\r\n\r\n')
    if head.startswith(b'HTTP/1.1 404'):
        return None
    if not head.startswith(b'HTTP/1.1 200'):
        raise Exception('%s: %r' % (target, head[:80]))
    return body if raw else json.loads(body)


class Node:
    def __init__(self, args, name, producer=False, peers=()):
        self.args = args
        self.name = name
        self.dir = os.path.join(args.work, name)
        os.makedirs(self.dir, exist_ok=True)
        self.socket = os.path.join(self.dir, 'socket')
        self.producer = producer
        self.peers = list(peers)
        self.child = None

    def start(self):
        argv = [self.args.psinode_rs, self.dir, '-l', self.socket, '--host', 'psibase.localhost', '--p2p',
                '--reconnect-seconds', '1', '--artifacts', os.path.join(self.args.work, 'artifacts')]
        if self.producer:
            argv += ['-p', self.name]
        for peer in self.peers:
            argv += ['--peer', peer]
        env = dict(os.environ, PSINODE_RS_PREFIX=self.args.build)
        log = open(os.path.join(self.dir, 'psinode-rs.log'), 'a')
        self.child = subprocess.Popen(argv, stdout=log, stderr=log, env=env)
        deadline = time.time() + 120
        while time.time() < deadline:
            if self.child.poll() is not None:
                raise Exception('%s stopped: see %s' % (self.name, log.name))
            try:
                if self.status() is not None:
                    return self
            except Exception:
                pass
            time.sleep(0.2)
        raise Exception('%s did not answer' % self.name)

    def stop(self):
        if self.child is not None and self.child.poll() is None:
            self.child.terminate()
            try:
                self.child.wait(60)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait()
        self.child = None

    def status(self):
        return unix_get(self.socket, '/native/admin/rs/status', timeout=10)

    def head(self):
        head = self.status()['head']
        return head['blockNum'], head['id']

    def checksum(self):
        return unix_get(self.socket, '/native/admin/rs/state-checksum')

    def node_args(self):
        return ['-a', 'http://psibase.localhost/', '--proxy', 'unix:' + self.socket]


def settled(node):
    """(head, state checksum) of a node, taken while its head did not move."""
    for _ in range(40):
        before = node.head()
        checksum = node.checksum()
        if node.head() == before:
            return before, (checksum['serviceRoot'], checksum['nativeRoot'])
    raise Exception('%s: the head moved under every checksum' % node.name)


def same_state(a, b, limit=90):
    """Whether two nodes have the same state checksum at the same head
    (looked for until both are at one block: a sole producer makes blocks
    all the time)."""
    deadline = time.time() + limit
    seen = None
    while time.time() < deadline:
        seen = (settled(a), settled(b))
        if seen[0][0] == seen[1][0]:
            if seen[0][1] != seen[1][1]:
                print('      block %d: %s is not %s' % (seen[0][0][0], seen[0][1], seen[1][1]))
            return seen[0][1] == seen[1][1]
        time.sleep(0.3)
    print('      never at one block: %r' % (seen,))
    return False


def wait(what, f, limit=300):
    deadline = time.time() + limit
    while time.time() < deadline:
        try:
            value = f()
            if value:
                return value
        except Exception:
            pass
        time.sleep(0.5)
    raise Exception('timed out: ' + what)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--build', required=True)
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--work', required=True)
    parser.add_argument('--accounts', type=int, default=12)
    parser.add_argument('--packages', nargs='*', default=['Minimal', 'Explorer', 'AuthSig'])
    args = parser.parse_args()
    args.work = os.path.abspath(args.work)
    os.makedirs(args.work, exist_ok=True)
    if os.listdir(args.work):
        sys.exit('--work must be empty')
    psibase = os.path.join(args.build, 'rust', 'release', 'psibase')
    sync = os.path.join(os.path.dirname(args.psinode_rs), 'psinode-rs-delta-sync')
    nodes = []
    failures = []

    def check(ok, text):
        print(('ok    ' if ok else 'FAIL  ') + text, flush=True)
        if not ok:
            failures.append(text)

    try:
        a = Node(args, 'a', producer=True).start()
        nodes.append(a)
        source = '--package-source=' + os.path.join(args.build, 'share', 'psibase', 'packages')
        started = time.time()
        r = subprocess.run([psibase, 'boot'] + a.node_args() + ['-p', 'a', source] + args.packages,
                           capture_output=True, text=True, timeout=900)
        check(r.returncode == 0, 'boot %s in %.0f s%s' % (' '.join(args.packages), time.time() - started,
                                                          '' if r.returncode == 0 else ': ' + (r.stdout + r.stderr)[-400:]))
        wait('a has a chain', lambda: a.head()[0] >= 3)
        boot_head = a.head()[0]
        for i in range(args.accounts):
            name = 'delta%02d' % i
            # (`psibase boot` returns before the last boot block is the
            # head: the first transaction after it may name a block the
            # chain does not have yet)
            for attempt in range(20 if i == 0 else 1):
                r = subprocess.run([psibase, 'create'] + a.node_args() + ['-i', name], capture_output=True, text=True, timeout=120)
                if r.returncode == 0:
                    break
                time.sleep(1)
            if r.returncode != 0:
                check(False, 'create %s: %s' % (name, (r.stdout + r.stderr)[-300:]))
                break
        else:
            check(True, 'created %d accounts' % args.accounts)

        # b: every block is run and every header checked against b's own deltas
        b = Node(args, 'b', peers=[a.socket]).start()
        nodes.append(b)
        target = a.head()
        wait('b reaches block %d' % target[0], lambda: b.head()[0] >= target[0])
        time.sleep(1.5)
        ha, hb = a.head(), b.head()
        check(hb[0] >= target[0] and (hb == ha or hb[0] != ha[0]), 'b follows a: a at %d, b at %d' % (ha[0], hb[0]))

        # the deltas a serves, and the blocks beside them
        head = a.head()[0]
        delta_bytes, sizes = 0, []
        for n in range(2, head):
            delta = unix_get(a.socket, '/native/admin/rs/state-delta/%d' % n, raw=True)
            header = unix_get(a.socket, '/native/admin/rs/state-delta/%d/next-header' % n, raw=True)
            block = unix_get(a.socket, '/native/admin/rs/state-delta/%d/block' % n, raw=True)
            if delta is None or header is None or block is None:
                check(False, 'a serves the delta of block %d, the block and the header after it' % n)
                break
            sizes.append((n, len(block), len(delta)))
            delta_bytes += len(delta)
        else:
            check(True, 'a serves the deltas of blocks 2 to %d: %d bytes' % (head - 1, delta_bytes))
        check(unix_get(a.socket, '/native/admin/rs/state-delta/%d' % (head + 50), raw=True) is None,
              'a block a does not have is 404')

        def table(title, rows):
            if rows:
                blocks, deltas = sum(r[1] for r in rows), sum(r[2] for r in rows)
                print('      %s: %d blocks, %d block bytes, %d delta bytes (%.2f of the blocks)'
                      % (title, len(rows), blocks, deltas, deltas / blocks))
        table('the boot (blocks 2 to %d)' % boot_head, [r for r in sizes if r[0] <= boot_head])
        after = [r for r in sizes if r[0] > boot_head]
        table('after the boot, blocks with a transaction besides the block\'s own', [r for r in after if r[1] > 400])
        table('after the boot, blocks without', [r for r in after if r[1] <= 400])
        print('      block, block bytes, delta bytes: %s' % sizes)

        check(same_state(a, b), 'b, which ran every block, has a\'s state at a\'s head')

        # c: joined by deltas, then a peer of a
        c = Node(args, 'c', peers=[a.socket])
        started = time.time()
        r = subprocess.run([sync, c.dir, a.socket], capture_output=True, text=True, timeout=900)
        check(r.returncode == 0, 'psinode-rs-delta-sync in %.1f s: %s' % (time.time() - started, (r.stdout + r.stderr).strip().replace('\n', ' | ')))
        synced_to = None
        for line in r.stdout.splitlines():
            if line.startswith('Head: block '):
                synced_to = int(line.split()[2])
        check(synced_to is not None and synced_to >= head - 1, 'the deltas took c to block %s (a was at %d)' % (synced_to, head))
        c.start()
        nodes.append(c)
        wait('c reaches a', lambda: c.head()[0] >= a.head()[0] - 1)
        check(same_state(a, c), 'c, joined by deltas at block %s and run from there, has a\'s state at a\'s head' % synced_to)
        r = subprocess.run([psibase, 'create'] + a.node_args() + ['-i', 'afterjoin'], capture_output=True, text=True, timeout=120)
        check(r.returncode == 0, 'a transaction after c joined')
        time.sleep(2)
        check(same_state(a, c) and same_state(a, b), 'and after another transaction, b and c too')
    except Exception as e:
        check(False, 'the run: %r' % (e,))
    finally:
        for node in nodes:
            node.stop()
    print('FAILED: %d' % len(failures) if failures else 'PASSED')
    sys.exit(1 if failures else 0)


if __name__ == '__main__':
    main()
