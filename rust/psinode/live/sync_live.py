#!/usr/bin/env python3
"""The M1 gate (doc/rust-node-port-plan.md, T17): `psinode-rs` against live
C++ nodes.

C++ nodes are booted from an existing build (never written to) in a new
scratch directory `/tmp/psinode-rs-integ-*`, every node on a unix socket
inside it. The Rust node is started as the C++ test harness starts a C++
node (a config file in its database directory with a logger section, the
same command line, `--peer` for its peers); it connects to the C++ nodes,
syncs, follows, is stopped and restarted, and is compared with them.

  sync_live.py --build <C++ build tree> --phase single|bad|cluster|through|kill [options]

Phases (one chain each; run them one at a time, each under a time limit):

  single   One C++ producer with a signing key and signed state checkpoints
           every second, a few hundred blocks of activity. Then:
           1. catch-up: a Rust node with an empty database syncs to the head;
           2. kill and restart mid-sync: a second Rust node gets SIGTERM
              part of the way, is restarted and resumes;
           3. live follow: transactions for --follow-seconds, the lag is
              sampled every second; SIGTERM and restart mid-follow;
           4. the end: everything stops at one block; the state of each
              Rust node is compared row for row with the C++ producer's;
  kill     One C++ producer as in `single`. For each `database-sync` mode
           (none, flush) a Rust node is killed with SIGKILL --kills times
           at random moments while it syncs from an empty database, and
           --kills times while it follows. After every kill it is started
           on the same directory: it must recover its store, read a head
           that is not behind any head it had reported, and go on. At the
           end every node is compared with the C++ producer (block ids,
           state rows), and its store is read by the C++ psitest.
  bad      A relay between the C++ producer and the node under test changes
           one block (its signature, a header field, its producer, a
           transaction). A Rust node and a C++ node are put behind the same
           kind of relay and what each does is compared.
  through  A C++ node with an empty database whose only peer is a Rust node.
  cluster  Four C++ producers: CFT with three, BFT with four, the BFT
           leader stopped (a view change) and restarted, CFT again, the CFT
           leader stopped (an election). A Rust node and a C++ node that
           does not produce follow the same two producers; irreversibility
           is compared in time, state at the end.

Every child is killed by PID however the script ends; at the end the script
lists any process whose command line names the scratch directory and fails
if there is one. Run it under a time limit as well:

  perl -e 'alarm 1500; exec @ARGV' python3 rust/psinode/live/sync_live.py ...
"""
import argparse
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
RUST = os.path.abspath(os.path.join(HERE, '..', '..'))
sys.path.insert(0, os.path.join(RUST, 'psinode-difftest', 'capture'))

import capture_chain as cc   # noqa: E402  (also puts the C++ test harness on sys.path)
import psinode               # noqa: E402
import predicates            # noqa: E402

LOG_FORMAT = ('[{TimeStamp}] [{Severity}]{?: [{Channel}]}{?: [peer {PeerId}]}{?: [{RemoteEndpoint}]}: {Message}'
              '{?: {TransactionId}}{?: {BlockId}}'
              '{?RequestMethod:: {RequestMethod} {RequestHost}{RequestTarget}{?: {ResponseStatus}{?: {ResponseBytes}}}}')
SNAPSHOT_MAGIC = 0x7388cf00
# The same lines in the logs of both kinds of node (the Rust node logs
# through the loggers of its config file, in the C++ format).
ACCEPTED = r'\]: (?:Produced block|Accepted block)[^0-9A-F\n]*([0-9A-F]{64})\s*$'
COMMITTING = r'^\[(\S+)\] \[debug\][^\n]*: Committing block (\d+)'


def unix_get(path, target, timeout=10):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    try:
        s.connect(path)
        s.sendall(('GET %s HTTP/1.1\r\nHost: x-admin.psibase.localhost\r\nConnection: close\r\n\r\n' % target).encode())
        data = b''
        while True:
            chunk = s.recv(65536)
            if not chunk:
                break
            data += chunk
    finally:
        s.close()
    head, _, body = data.partition(b'\r\n\r\n')
    if not head.startswith(b'HTTP/1.1 200'):
        raise Exception('%s: %r' % (target, head[:80]))
    return json.loads(body)


def parse_time(text):
    # 2026-12-02T08:13:25.297Z
    m = re.match(r'(\d+)-(\d+)-(\d+)T(\d+):(\d+):(\d+)\.(\d+)', text)
    if not m:
        return None
    import calendar
    y, mo, d, h, mi, s, frac = m.groups()
    return calendar.timegm((int(y), int(mo), int(d), int(h), int(mi), int(s))) + float('0.' + frac)


def read_dump(path):
    """Rows of a state dump: [(db, key, value)]."""
    with open(path, 'rb') as f:
        data = f.read()
    magic = int.from_bytes(data[0:4], 'little')
    if magic != SNAPSHOT_MAGIC:
        raise Exception('%s is not a state dump' % path)
    pos = 8
    rows = []
    while pos < len(data):
        db = int.from_bytes(data[pos:pos + 4], 'little')
        n = int.from_bytes(data[pos + 4:pos + 8], 'little')
        key = data[pos + 8:pos + 8 + n]
        pos += 8 + n
        n = int.from_bytes(data[pos:pos + 4], 'little')
        value = data[pos + 4:pos + 4 + n]
        pos += 4 + n
        rows.append((db, key, value))
    return rows


# The config file a Rust node is given: the one the C++ test harness writes
# for a C++ node (programs/psinode/tests/psinode.py, `_default_config`), with
# the logger the C++ nodes of this script have (LOG_FORMAT, the capture's
# filter). Its three options have no subsystem in psinode-rs yet and are
# reported in its log as "not implemented in psinode-rs yet".
RS_CONFIG = '''# psinode config
mount  = $PSIBASE_DATADIR/packages

http-timeout = 4
usage-flush-interval = 1
%s
[logger.stderr]
type   = console
filter = %s
format = %s
'''
NOT_IMPLEMENTED = 'not implemented in psinode-rs yet'


class RustNode:
    """A psinode-rs process on a database directory, started as the C++ test
    harness starts a C++ node: a `config` file in the directory, `-l
    <dir>/socket --host psibase.localhost --p2p` on the command line; and
    `--peer <url>` for each peer, which the C++ takes too (x-admin reads
    it). Only the last line of options is psinode-rs's own."""

    def __init__(self, live, scenario, name, peers, extra=None, sync=None, env=None, hosts=()):
        self.live = live
        self.name = name
        self.dir = os.path.join(live.work, scenario, name)
        os.makedirs(self.dir, exist_ok=True)
        self.socketpath = os.path.join(self.dir, 'socket')
        self.logpath = os.path.join(self.dir, 'psinode-rs.log')
        self.outpath = os.path.join(self.dir, 'psinode-rs.out')
        self.peers = list(peers)
        self.extra = list(extra or [])
        self.sync = sync
        self.hosts = list(hosts)
        self.env = dict(env or {})
        self.child = None
        self.starts = 0
        config = os.path.join(self.dir, 'config')
        if not os.path.exists(config):
            with open(config, 'x') as f:
                f.write(RS_CONFIG % ('database-sync = %s\n' % sync if sync else '', cc.LOG_FILTER, LOG_FORMAT))

    def start(self):
        argv = [self.live.psinode_rs, self.dir, '-l', self.socketpath]
        for host in self.hosts:
            argv += ['--host', host]
        argv += ['--host', 'psibase.localhost', '--p2p']
        for peer in self.peers:
            argv += ['--peer', peer]
        argv += ['--status-interval', '1', '--reconnect-seconds', '2', '--artifacts', self.live.rs_artifacts]
        argv += self.extra
        env = dict(os.environ)
        # The installation: share/psibase/packages has the node-local
        # services, with which the node serves HTTP on its socket (the
        # status targets below are answered by that server, through x-http
        # and x-admin, like the C++ node's /native/admin/status).
        env['PSINODE_RS_PREFIX'] = self.live.build
        env.update(self.env)
        with open(self.logpath, 'a') as log, open(self.outpath, 'a') as out:
            log.write('==== start %d\n' % self.starts)
            log.flush()
            self.child = subprocess.Popen(argv, stdout=out, stderr=log, env=env)
        self.starts += 1
        self.live.children.append(self.child)
        return self

    def alive(self):
        return self.child is not None and self.child.poll() is None

    def status(self):
        try:
            return unix_get(self.socketpath, '/native/admin/rs/status')
        except Exception:
            return None

    def checksum(self):
        c = unix_get(self.socketpath, '/native/admin/rs/state-checksum', timeout=120)
        c.setdefault('blockNum', (self.status() or {'head': {}})['head'].get('blockNum'))
        return c

    def head(self):
        s = self.status()
        return s['head']['blockNum'] if s else None

    def wait_head(self, num, timeout=300):
        deadline = time.time() + timeout
        last = None
        while time.time() < deadline:
            if not self.alive():
                raise Exception('%s exited with %s' % (self.name, self.child.returncode))
            s = self.status()
            if s is not None:
                last = s
                if s['head']['blockNum'] >= num:
                    return s
            time.sleep(0.25)
        raise TimeoutError('%s did not reach block %d (at %s)' % (self.name, num, last and last['head']))

    def stop(self, sig=signal.SIGTERM, timeout=60):
        """Sends a signal and waits. Returns the exit status."""
        if self.child is None:
            return None
        if self.child.poll() is None:
            started = time.time()
            self.child.send_signal(sig)
            try:
                self.child.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait()
                return 'did not exit in %d s' % timeout
            self.live.stop_seconds.append((self.name, round(time.time() - started, 2)))
        return self.child.returncode

    def log_text(self):
        with open(self.logpath, errors='replace') as f:
            return f.read()

    def accepted(self, text=None):
        """{blockNum: id} of every "Accepted block" line (the C++ line: the
        id after the text; a block's number is the first four bytes of its
        id)."""
        ids = {}
        for m in re.finditer(ACCEPTED, self.log_text() if text is None else text, re.M):
            ids[int(m.group(1)[:8], 16)] = m.group(1)
        return ids

    def read_heads(self):
        """The block number of every "Read head block" line: one per start."""
        return [int(m.group(1)[:8], 16)
                for m in re.finditer(r'\]: Read head block ([0-9A-F]{64})\s*$', self.log_text(), re.M)]

    def complaints(self):
        """Lines above info, without the options that are not implemented."""
        return [line for line in self.log_text().splitlines()
                if re.search(r'\] \[(warning|error|critical)\]', line) and NOT_IMPLEMENTED not in line]

    def commits(self):
        """[(time, N)] of every "Committing block N" line."""
        out = []
        for m in re.finditer(COMMITTING, self.log_text(), re.M):
            out.append((parse_time(m.group(1)), int(m.group(2))))
        return out

    def dump(self, path, dbs='0,2'):
        r = subprocess.run([self.live.psinode_rs, self.dir, '--dump-state', path, '--dump-dbs', dbs,
                            '--artifacts', 'none'],
                           capture_output=True, text=True, timeout=180)
        if r.returncode != 0:
            raise Exception('--dump-state failed: %s %s' % (r.stdout[-500:], r.stderr[-500:]))
        return r.stdout.strip()


class Live(cc.Capture):
    def __init__(self, args):
        super().__init__(args)
        self.psinode_rs = os.path.abspath(args.psinode_rs)
        self.rs_artifacts = os.path.join(self.work, 'rs-artifacts')
        self.checks = []
        self.report = {}
        self.stop_seconds = []   # (node, seconds from SIGTERM to exit)

    # ---- reporting -------------------------------------------------------

    def say(self, text):
        print(text, flush=True)

    def check(self, ok, text):
        self.checks.append((bool(ok), text))
        self.say('  %s %s' % ('PASS ' if ok else 'FAIL ', text))
        return bool(ok)

    def note(self, text):
        self.say('  note  ' + text)

    # ---- C++ nodes ---------------------------------------------------------

    def cpp_node(self, cluster, name=None, **kw):
        return self.node(cluster, name, log_format=LOG_FORMAT, **kw)

    def cpp_log(self, node):
        with open(node.logpath, errors='replace') as f:
            return f.read()

    def cpp_ids(self, node):
        """{blockNum: id} a C++ node logged for blocks it produced or accepted."""
        ids = {}
        for m in re.finditer(ACCEPTED, self.cpp_log(node), re.M):
            ids[int(m.group(1)[:8], 16)] = m.group(1)
        return ids

    def cpp_commits(self, node):
        out = []
        for m in re.finditer(COMMITTING, self.cpp_log(node), re.M):
            out.append((parse_time(m.group(1)), int(m.group(2))))
        return out

    def cpp_complaints(self, node, since=0):
        """Lines above info in a C++ node's log."""
        text = self.cpp_log(node)[since:]
        return [line for line in text.splitlines() if re.search(r'\] \[(warning|error|critical|fatal)\]', line)]

    def cpp_statedump(self, directory, path, dbs=('0', '2')):
        tool = self.args.state_dump
        if not os.path.exists(tool):
            raise Exception('%s not built (see psinode-difftest/state-dump)' % tool)
        r = subprocess.run([os.path.join(self.build, 'psitest'), tool, directory, path] + list(dbs),
                           capture_output=True, text=True, timeout=180)
        if r.returncode != 0 or not os.path.exists(path):
            raise Exception('state-dump of %s failed: %s' % (directory, (r.stdout + r.stderr)[-600:]))

    def compare_dumps(self, what, cpp_path, other_path):
        """Row for row. Returns (equal, rows, text)."""
        with open(cpp_path, 'rb') as f:
            a = f.read()
        with open(other_path, 'rb') as f:
            b = f.read()
        rows_a = read_dump(cpp_path)
        rows_b = read_dump(other_path)
        counts = {}
        for db, _, _ in rows_a:
            counts[db] = counts.get(db, 0) + 1
        if a == b:
            return True, len(rows_a), '%s: %d rows equal (%s), files byte-identical (%d bytes)' % (
                what, len(rows_a), ', '.join('db %d: %d' % kv for kv in sorted(counts.items())), len(a))
        first = None
        for i in range(max(len(rows_a), len(rows_b))):
            ra = rows_a[i] if i < len(rows_a) else None
            rb = rows_b[i] if i < len(rows_b) else None
            if ra != rb:
                first = (i, ra, rb)
                break

        def show(row):
            if row is None:
                return 'no row'
            db, key, value = row
            return 'db %d key %s value (%d bytes) %s' % (db, key.hex(), len(value), value[:64].hex())
        return False, len(rows_a), '%s: DIFFERENT: %d rows in C++, %d here; first difference at row %d:\n      C++:  %s\n      here: %s' % (
            what, len(rows_a), len(rows_b), first[0], show(first[1]), show(first[2]))

    def head_of_dump(self, path):
        """The block number of a dump's status row (native, key 00 01 00): the
        greatest block id found in it (the head's)."""
        for db, key, value in read_dump(path):
            if db == 2 and key == b'\x00\x01\x00':
                return value
        return None

    def push_account(self, node, i, tag):
        # names are at least 8 characters; letters only here
        letters = ''
        for _ in range(5):
            letters = chr(ord('a') + i % 26) + letters
            i //= 26
        name = '%s%s' % (tag, letters)   # 8 characters
        return node.push_action('root', 'accounts', 'newAccount',
                                {'name': name, 'authService': 'auth-any', 'mode': 2})

    def stable_head(self, getter, seconds=4, timeout=60):
        """Waits until a head stops changing for `seconds`."""
        deadline = time.time() + timeout
        last, since = None, time.time()
        while time.time() < deadline:
            h = getter()
            if h != last:
                last, since = h, time.time()
            elif time.time() - since >= seconds:
                return last
            time.sleep(0.5)
        return last

    # ---- phase: single -----------------------------------------------------

    def single(self):
        scenario = 'single'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        a = self.cpp_node(cluster, 'a')
        self.say('single: booting the C++ producer')
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)
        # The operations of the capture's `single` scenario.
        self.workload(a)
        key2 = self.new_key(a)

        def rotate():
            last = None
            for _ in range(10):
                try:
                    return a.set_producers([{'name': 'a', 'auth': key2}], algorithm='cft')
                except psinode.TransactionError as e:
                    last = e
                    time.sleep(2)
            raise last
        if not self.args.no_conformance:
            self.failures(a, key1)
            self.conformance(a)
        self.step('producer a changes its key', rotate)
        self.step('blocks after the key change', lambda: self.wait_blocks(a, 4))
        self.workload(a, suffix='b')
        self.say('single: %d s of transfers before the Rust node starts' % self.args.before_seconds)
        self.follow(a, self.args.before_seconds)
        failed_steps = [s for s in self.steps if not s['ok']]
        self.check(not failed_steps, 'the workload on the C++ chain ran (%d steps, %d failed)' % (len(self.steps), len(failed_steps)))
        for s in failed_steps[:5]:
            self.note('failed step: %s: %s' % (s['step'], s.get('error', '')[:200]))

        # ---- 1. catch-up ----
        target = self.head(a)['blockNum']
        self.say('single: catch-up; the C++ head is %d' % target)
        rs1 = RustNode(self, scenario, 'rs1', [a.socketpath]).start()
        t0 = time.time()
        s = rs1.wait_head(target, timeout=600)
        t_catch = time.time() - t0
        ids_a = self.cpp_ids(a)
        self.check(s['head']['id'].upper() == ids_a.get(s['head']['blockNum']),
                   'catch-up: rs1 synced %d blocks from an empty database in %.1f s; head %d has the id the C++ node logged'
                   % (s['head']['blockNum'] - 1, t_catch, s['head']['blockNum']))
        self.report['catch_up'] = {'blocks': s['head']['blockNum'] - 1, 'seconds': round(t_catch, 1)}

        # ---- 4a. SIGTERM mid-sync ----
        rs2 = RustNode(self, scenario, 'rs2', [a.socketpath]).start()
        mid = max(20, target // 3)
        s = rs2.wait_head(mid, timeout=300)
        code = rs2.stop(signal.SIGTERM)
        with open(rs2.outpath) as f:
            last_line = [line for line in f.read().splitlines() if line.startswith('status ')][-1]
        stopped_at = int(re.search(r'head=(\d+)', last_line).group(1))
        self.check(code == 0, 'SIGTERM mid-sync: rs2 exited with status %s at block %d (the C++ head was %d)' % (code, stopped_at, target))
        self.check(stopped_at < target, 'the SIGTERM came mid-sync (block %d of %d)' % (stopped_at, target))
        rs2.start()
        s = rs2.wait_head(self.head(a)['blockNum'], timeout=600)
        resumed = rs2.read_heads()
        self.check(len(resumed) == 2 and int(resumed[1]) == stopped_at,
                   'rs2 restarted from its stored head %s (not from genesis) and reached the C++ head %d' % (resumed[1:], s['head']['blockNum']))
        reexecuted = [n for n in rs2.accepted(rs2.log_text().split('==== start 1')[1]) if n <= stopped_at]
        self.check(not reexecuted, 'no block at or below the stored head was executed again after the restart')

        # A C++ node that does not produce, for reference.
        b = self.cpp_node(cluster)
        self.step('C++ node b connects to a', lambda: b.connect(a), required=True)
        self.step('b syncs', lambda: self.wait_head(b, self.head(a)['blockNum'], timeout=300), required=True)

        # ---- 2. live follow, with 4b in the middle ----
        seconds = self.args.follow_seconds
        self.say('single: live follow for %d s' % seconds)
        samples = []
        started = time.time()
        i = 0
        term_done = False
        restart_at = None
        term_code = None
        term_head = None
        while time.time() - started < seconds:
            tick = time.time()
            self.transfers(a, 1, 'live %d' % i)
            i += 1
            ha = self.head(a)
            s1 = rs1.status()
            sb = self.head(b)
            if ha and s1:
                samples.append((time.time() - started, ha['blockNum'], s1['head']['blockNum'],
                                s1['irreversible']['blockNum'], sb['blockNum'] if sb else None))
            if not term_done and time.time() - started > seconds / 3:
                s2 = rs2.status()
                term_head = s2['head']['blockNum'] if s2 else None
                term_code = rs2.stop(signal.SIGTERM)
                term_done = True
                restart_at = time.time() + 8
            if restart_at and time.time() >= restart_at:
                rs2.start()
                restart_at = None
            time.sleep(max(0.0, 1.0 - (time.time() - tick)))
        lags = [h - r for _, h, r, _, _ in samples]
        lags_b = [h - bb for _, h, _, _, bb in samples if bb is not None]
        self.check(len(samples) >= seconds * 0.7, 'live follow: %d samples in %d s' % (len(samples), seconds))
        self.check(max(lags) <= 3, 'live follow: rs1 was at most %d blocks behind the C++ head (mean %.2f; C++ node b: at most %d, mean %.2f)'
                   % (max(lags), sum(lags) / len(lags), max(lags_b) if lags_b else -1, sum(lags_b) / max(1, len(lags_b))))
        self.check(all(r - irr <= 2 for _, _, r, irr, _ in samples),
                   'live follow: the irreversible block of rs1 was within 2 of its head at every sample')
        self.report['follow'] = {'seconds': seconds, 'samples': len(samples), 'max_lag': max(lags),
                                 'blocks': samples[-1][1] - samples[0][1]}
        self.check(term_code == 0, 'SIGTERM mid-follow: rs2 exited with status %s at block %s' % (term_code, term_head))
        s = rs2.wait_head(self.head(a)['blockNum'], timeout=300)
        resumed = rs2.read_heads()
        self.check(len(resumed) == 3 and term_head is not None and abs(int(resumed[2]) - term_head) <= 1,
                   'rs2 restarted mid-follow from its stored head %s and caught up to %d' % (resumed[2:], s['head']['blockNum']))

        # ---- a C++ node that syncs *through* a Rust node (not required for M1) ----
        x = rs3 = None
        if not self.args.no_through:
            self.say('single: a C++ node with an empty database whose only peer is a Rust node')
            x = self.cpp_node(cluster)
            rs3 = RustNode(self, scenario, 'rs3', [a.socketpath, x.socketpath]).start()
            t0 = time.time()
            try:
                want = self.head(a)['blockNum']
                self.wait_head(x, want, timeout=420)
                self.check(True, 'a C++ node synced %d blocks through the Rust node rs3 in %.0f s' % (want - 1, time.time() - t0))
                self.report['through'] = {'blocks': want - 1, 'seconds': round(time.time() - t0, 1)}
            except Exception as e:
                self.check(False, 'a C++ node synced through the Rust node rs3: %s' % str(e)[:200])
            # rs3 started hundreds of blocks behind and gains on the chain
            # by two or three blocks a second (a debug build): wait until it
            # and the node behind it are at the producer's head.
            deadline = time.time() + 300
            while time.time() < deadline:
                self.transfers(a, 1, 'through')
                ha, hx, s3 = self.head(a), self.head(x), rs3.status()
                if ha and hx and s3 and hx['blockNum'] >= ha['blockNum'] - 1 and s3['head']['blockNum'] >= ha['blockNum'] - 1:
                    break
                time.sleep(0.5)

        # As cross_engine.py: a snapshot file is of the newest *signed*
        # checkpoint, and the producer has its newest one before anyone
        # else. Stop making checkpoints and let a few blocks through, so that
        # the newest one is the same on every node.
        self.step('setSnapTime off',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}))
        settle = self.head(a)['blockNum'] + 6
        try:
            self.wait_head(a, settle, timeout=60)
            for rs in (rs1, rs2) + ((rs3,) if rs3 else ()):
                rs.wait_head(settle, timeout=120)
            if x:
                self.wait_head(x, settle, timeout=120)
        except Exception as e:
            self.note('settling: %s' % str(e)[:200])

        # ---- the end: one block for everybody ----
        complaints_before_stop = {n.hostname: self.cpp_complaints(n) for n in (a, b) + ((x,) if x else ())}
        final_a = self.head(a)['blockNum']
        a.shutdown()
        time.sleep(1.0)
        ids_a = self.cpp_ids(a)
        final_a = max(ids_a)
        for rs in (rs1, rs2) + ((rs3,) if rs3 else ()):
            try:
                rs.wait_head(final_a, timeout=60)
            except Exception as e:
                self.note('%s did not reach the last block of a (%d): %s' % (rs.name, final_a, e))
        self.stable_head(lambda: self.head(b), seconds=3, timeout=30)
        b.shutdown()
        head_x = None
        if x:
            self.stable_head(lambda: self.head(x), seconds=3, timeout=30)
            head_x = self.head(x)
            x.shutdown()
            s3 = rs3.status()
            code = rs3.stop(signal.SIGTERM)
            self.check(code == 0, 'rs3 stopped on SIGTERM with status %s' % code)
            if s3:
                self.note('rs3: %d blocks received, %d messages received, %d sent' % (s3['blocksReceived'], s3['messagesReceived'], s3['messagesSent']))
        final = {}
        for rs in (rs1, rs2):
            s = rs.status()
            final[rs.name] = s
            try:
                c = rs.checksum()
                self.note('%s state checksum at head %d: service %s native %s' % (rs.name, c['blockNum'], c['serviceRoot'][:16], c['nativeRoot'][:16]))
            except Exception as e:
                self.note('%s: no state checksum: %s' % (rs.name, e))
            code = rs.stop(signal.SIGTERM)
            self.check(code == 0, '%s stopped on SIGTERM with status %s' % (rs.name, code))
        for child in self.children:
            self.stop(child)

        # ---- ids at equal heights ----
        ids_b = self.cpp_ids(b)
        for rs in (rs1, rs2):
            mine = rs.accepted()
            common = sorted(set(mine) & set(ids_a))
            differ = [n for n in common if mine[n] != ids_a[n]]
            self.check(len(common) > 0 and not differ,
                       '%s: %d block ids equal to the ids the C++ producer logged at the same heights (blocks %d..%d)%s'
                       % (rs.name, len(common), common[0] if common else 0, common[-1] if common else 0,
                          '' if not differ else '; first difference at block %d' % differ[0]))
            self.report.setdefault('ids', {})[rs.name] = len(common)
            s = final[rs.name]
            self.check(s is not None and s['head']['blockNum'] == final_a and s['head']['id'].upper() == ids_a[final_a],
                       '%s ended on the last block of the C++ producer (%d)' % (rs.name, final_a))
            if s:
                self.check(s['lastRejected'] is None and s['peersDisconnectedForError'] == 0,
                           '%s rejected no block and disconnected no peer' % rs.name)
                self.check(s['checksumsComputed'] > 0 and s['stateSignaturesVerified'] > 0,
                           '%s since its last start: %d state checksums computed, %d signed checksums of the C++ producer verified and compared, %d reached the threshold with an equal checksum, no mismatch'
                           % (rs.name, s['checksumsComputed'], s['stateSignaturesVerified'], s['checksumsVerified']))
        # The whole run, from the logs.
        for rs in (rs1, rs2):
            text = rs.log_text()
            self.report.setdefault('checksums', {})[rs.name] = {
                'computed': len(re.findall(r'Calculating state checksum', text)),
                'verified': len(re.findall(r'Verified state checksum', text)),
                'failures': len(re.findall(r'Consensus failure', text))}
            self.check(self.report['checksums'][rs.name]['failures'] == 0 and self.report['checksums'][rs.name]['verified'] > 0,
                       '%s over the whole run: %d state checksums computed, %d verified against the signed one, 0 consensus failures'
                       % (rs.name, self.report['checksums'][rs.name]['computed'], self.report['checksums'][rs.name]['verified']))
        cpp_b_verified = len(re.findall(r'Verified state checksum', self.cpp_log(b)))
        self.note('C++ node b verified %d state checksums' % cpp_b_verified)

        # ---- state, row for row ----
        dump_a = os.path.join(out, 'a.statedump')
        self.cpp_statedump(a.dir, dump_a)
        dump_b = os.path.join(out, 'b.statedump')
        self.cpp_statedump(b.dir, dump_b)
        ok, rows, text = self.compare_dumps('C++ b against C++ a (reference)', dump_a, dump_b)
        self.note(text)
        for rs in (rs1, rs2):
            path = os.path.join(out, rs.name + '.statedump')
            line = rs.dump(path)
            self.note(line)
            ok, rows, text = self.compare_dumps('%s against the C++ producer' % rs.name, dump_a, path)
            self.check(ok, text)
            self.report.setdefault('rows', {})[rs.name] = rows
            # The same database read by the C++ storage code.
            try:
                path_cpp = os.path.join(out, rs.name + '.by-cpp.statedump')
                self.cpp_statedump(rs.dir, path_cpp)
                ok, rows, text = self.compare_dumps("%s's database read by the C++ psitest, against the C++ producer" % rs.name, dump_a, path_cpp)
                self.check(ok, text)
            except Exception as e:
                self.note("the C++ psitest could not read %s's database: %s" % (rs.name, str(e)[:300]))

        # ---- cross_engine.py's final check: `psibase create-snapshot` of each
        # node's directory (the C++ tool reads the Rust node's database),
        # compared byte for byte ----
        import hashlib
        digests = {}
        for name, directory in (('a', a.dir), ('b', b.dir), ('rs1', rs1.dir), ('rs2', rs2.dir)):
            path = os.path.join(out, name + '.snapshot')
            try:
                r = a.run_psibase(['create-snapshot', directory, path], check=False, capture_output=True, text=True)
                if r.returncode != 0 or not os.path.exists(path):
                    digests[name] = 'failed: %s' % (r.stdout + r.stderr)[-300:]
                    if os.path.exists(path):
                        os.remove(path)
                    continue
                with open(path, 'rb') as f:
                    data = f.read()
                digests[name] = (len(data), hashlib.sha256(data).hexdigest())
                os.remove(path)
            except Exception as e:
                digests[name] = 'failed: %r' % (e,)
        self.note('create-snapshot: %s' % digests)
        self.report['create_snapshot'] = {k: (v if isinstance(v, str) else list(v)) for k, v in digests.items()}
        for name in ('rs1', 'rs2'):
            self.check(isinstance(digests['a'], tuple) and digests[name] == digests['a'],
                       "`psibase create-snapshot` of %s's directory is byte-identical to that of the C++ producer's (%s)"
                       % (name, digests[name] if isinstance(digests[name], str) else '%d bytes, sha256 %s...' % (digests[name][0], digests[name][1][:16])))

        if x:
            ids_x = self.cpp_ids(x)
            common = sorted(set(ids_x) & set(ids_a))
            differ = [n for n in common if ids_x[n] != ids_a[n]]
            self.check(head_x is not None and head_x['blockNum'] == final_a and not differ,
                       'the C++ node behind rs3 ended on block %s (the producer: %d); %d block ids equal to the producer\'s'
                       % (head_x and head_x['blockNum'], final_a, len(common)))
            dump_x = os.path.join(out, 'x.statedump')
            self.cpp_statedump(x.dir, dump_x)
            ok, rows, text = self.compare_dumps('the C++ node that got every block from rs3, against the C++ producer', dump_a, dump_x)
            self.check(ok, text)
            sent = len(re.findall(r'Sending message: block:', rs3.log_text()))
            self.note('rs3 sent %d block messages' % sent)
            self.report.setdefault('through', {})['blocks_sent_by_rs3'] = sent

        # ---- the C++ nodes are content ----
        for n in (a, b) + ((x,) if x else ()):
            lines = complaints_before_stop[n.hostname]
            p2p = [line for line in lines if '[p2p]' in line or '[peer ' in line or '[consensus]' in line]
            self.check(not p2p, 'C++ node %s logged nothing above info about a peer or consensus (%d lines above info in all)' % (n.hostname, len(lines)))
            for line in lines[:8]:
                self.note('%s: %s' % (n.hostname, line[:260]))

        self.save(scenario, cluster, [rs1, rs2] + ([rs3] if rs3 else []))

    # ---- phase: http -------------------------------------------------------

    def http_phase(self):
        """The requests of psinode-http/live/http_diff.py's corpus, sent to a
        C++ node and to the Rust node while both follow a producer that
        keeps making blocks with transactions in them. An answer names the
        block it was computed at (`Psibase-Block`); a pair of answers is
        compared when both name the same block, and the request is sent
        again when they do not."""
        sys.path.insert(0, os.path.join(RUST, 'psinode-http', 'live'))
        import http_diff
        scenario = 'http'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        a = self.cpp_node(cluster, 'a')
        self.say('http: booting the C++ producer')
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)
        self.workload(a)
        b = self.cpp_node(cluster)
        self.step('C++ node b connects to a', lambda: b.connect(a), required=True)
        rs = RustNode(self, scenario, 'rs', [a.socketpath], hosts=[b.hostname]).start()
        target = self.head(a)['blockNum']
        self.wait_head(b, target, timeout=300)
        rs.wait_head(target, timeout=600)
        self.say('http: both followers are at block %d; the producer goes on' % target)

        def block_of(resp):
            for name, value in resp.get('headers', []):
                if name.lower() == 'psibase-block':
                    return value
            return None

        results = []
        heads = set()
        last_transfer = 0.0
        n = 0
        cases = http_diff.corpus()
        # Twice, a tenth of a second apart, so that the run spans a hundred
        # blocks or so.
        for name, raw, opts in cases + cases:
            time.sleep(0.1)
            if time.time() - last_transfer > 0.9:
                self.transfers(a, 1, 'http %d' % n)
                n += 1
                last_transfer = time.time()
            attempts = 0
            while True:
                attempts += 1
                cpp = http_diff.exchange(b.socketpath, raw, 30)
                rust = http_diff.exchange(rs.socketpath, raw, 30)
                own = opts.get('own', False)
                equal = (http_diff.normalized(cpp, opts.get('volatile'), b.socketpath if own else None, opts.get('trace', False)) ==
                         http_diff.normalized(rust, opts.get('volatile'), rs.socketpath if own else None, opts.get('trace', False)))
                hc, hr = block_of(cpp), block_of(rust)
                # Different heads: not a comparison. Equal heads or no head
                # named: the answers must be equal; one more look if not,
                # for an answer that depends on the head without naming it.
                if equal or attempts >= 12 or (hc == hr and attempts >= 3):
                    break
                time.sleep(0.25)
            if hc:
                heads.add(hc)
            results.append({'name': name, 'request': raw.hex(), 'cpp': cpp, 'rust': rust, 'equal': equal,
                            'attempts': attempts, 'block_cpp': hc, 'block_rust': hr, 'volatile': opts.get('volatile')})
        end = self.head(a)['blockNum']
        different = [r for r in results if not r['equal']]
        retried = [r for r in results if r['attempts'] > 1]
        named = [r for r in results if r['block_cpp']]
        self.report['http'] = {'requests': len(results), 'equal': len(results) - len(different), 'different': len(different),
                               'retried': len(retried), 'answers_naming_a_block': len(named), 'blocks_named': len(heads),
                               'producer_head_start': target, 'producer_head_end': end}
        with open(os.path.join(out, 'http-exchanges.json'), 'w') as f:
            json.dump(results, f, indent=1)
        self.check(end - target >= 40 and len(heads) >= 20,
                   'the chain moved while the requests were sent: the producer went from block %d to %d; the answers name %d different blocks'
                   % (target, end, len(heads)))
        self.note('%d requests; %d answers name a block (Psibase-Block); %d requests were sent again because the two answers were at different heads or differed'
                  % (len(results), len(named), len(retried)))
        known = [r for r in different if 'pssz' in bytes.fromhex(r['rust'].get('body', '')).decode('latin1').lower()
                 or 'pssz' in bytes.fromhex(r['cpp'].get('body', '')).decode('latin1').lower()]
        # `GET /peers` on x-peers: the C++ node lists its connection to the
        # producer; the Rust node's connection is its native connector's,
        # which x-peers does not know (plan T20).
        peers = [r for r in different if r not in known and b'GET /peers ' in bytes.fromhex(r['request'])]
        other = [r for r in different if r not in known and r not in peers]
        self.check(not other, '%d of %d requests answered alike by the C++ follower and the Rust node while both followed the producer; %d differ in a PSSZ error text, %d are x-peers\' list of peers (the Rust node\'s is empty), %d differ otherwise'
                   % (len(results) - len(different), len(results), len(known), len(peers), len(other)))
        self.report['http'].update({'pssz_wording': len(known), 'peers_list': len(peers), 'other': len(other)})
        for r in different[:12]:
            self.note('DIFFERENT%s: %s (attempts %d, blocks %s / %s)\n      C++:  %s\n      Rust: %s' % (
                ' (PSSZ wording)' if r in known else '', r['name'], r['attempts'], r['block_cpp'], r['block_rust'],
                http_diff.describe(r['cpp'])[:300], http_diff.describe(r['rust'])[:300]))
        # SIGTERM with open connections and a query in flight.
        import threading
        idle = [socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) for _ in range(4)]
        for c in idle:
            c.connect(rs.socketpath)
        half = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        half.connect(rs.socketpath)
        half.sendall(b'GET /common/tapos/head HTTP/1.1\r\nHost: psibase.localhost\r\n')   # a head that never ends
        flying = {}

        def fly():
            try:
                flying['answer'] = http_diff.exchange(rs.socketpath, cases[0][1], 10)
            except Exception as e:
                flying['answer'] = repr(e)
        threads = [threading.Thread(target=fly) for _ in range(3)]
        for t in threads:
            t.start()
        t0 = time.time()
        code = rs.stop(signal.SIGTERM)
        took = time.time() - t0
        for t in threads:
            t.join(15)
        for c in idle + [half]:
            c.close()
        self.check(code == 0 and took < 5, 'SIGTERM with 5 open HTTP connections (one with half a request) and requests in flight: status %s in %.2f s' % (code, took))
        final_a = self.head(a)['blockNum']
        complaints = self.cpp_complaints(b)
        a.shutdown()
        b.shutdown()
        self.note('lines above info in the C++ follower\'s log: %d' % len(complaints))
        self.save(scenario, cluster, [rs])

    # ---- phase: kill -------------------------------------------------------

    def kill_once(self, rs, why):
        """SIGKILL now. Returns the last head the node reported before it
        (None if it had not answered yet)."""
        s = rs.status()
        seen = s['head']['blockNum'] if s else None
        # The status is answered between two blocks; a kill right after it
        # would always land at the start of the next one. Up to 80 ms later
        # it lands anywhere in a block's execution or publication.
        wait = self.kill_rng.uniform(0.0, 0.08)
        time.sleep(wait)
        rs.child.kill()
        rs.child.wait()
        self.kills.append({'node': rs.name, 'when': why, 'head_seen': seen, 'ms_after_status': round(wait * 1000)})
        return seen

    def kill_phase(self):
        """SIGKILL at random points, mid-sync and mid-follow, for
        `database-sync` none and flush. After every kill the node is started
        again on the same directory: it must recover its store, read a head
        that is not behind any head it had reported, and go on. At the end
        each node must be equal to the C++ producer, and its store readable
        by the C++ psitest."""
        import random
        scenario = 'kill'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        seed = self.args.seed if self.args.seed is not None else int(time.time())
        rng = random.Random(seed)
        self.kill_rng = rng
        self.say('kill: seed %d' % seed)
        self.report['seed'] = seed
        self.kills = []
        want = self.args.kills
        cluster = self.cluster(scenario)
        a = self.cpp_node(cluster, 'a')
        self.say('kill: booting the C++ producer')
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)
        self.workload(a)
        self.say('kill: %d s of transfers before the Rust nodes start' % self.args.before_seconds)
        self.follow(a, self.args.before_seconds)
        failed_steps = [x for x in self.steps if not x['ok']]
        self.check(not failed_steps, 'the workload on the C++ chain ran (%d steps, %d failed)' % (len(self.steps), len(failed_steps)))

        modes = self.args.sync_modes.split(',')
        nodes = {}
        generation = {}
        behind = []      # (node, head read after a kill, head it had reported)
        notsaid = []     # starts on a killed store that did not say "recovering"

        def restart(rs, seen):
            """Starts a killed node again and checks what it read."""
            before = len(rs.read_heads())
            rs.start()
            deadline = time.time() + 180
            while time.time() < deadline:
                heads = rs.read_heads()
                if len(heads) > before:
                    break
                if not rs.alive():
                    raise Exception('%s did not start after SIGKILL (exit status %s): %s'
                                    % (rs.name, rs.child.returncode, rs.log_text().splitlines()[-3:]))
                time.sleep(0.05)
            else:
                raise TimeoutError('%s did not read its head in 180 s after SIGKILL' % rs.name)
            read = heads[-1]
            self.kills[-1]['head_read'] = read
            if seen is not None and read < seen:
                behind.append((rs.name, read, seen))
            last_start = rs.log_text().split('==== start %d' % (rs.starts - 1))[1]
            if 'The database was not shut down cleanly; recovering it' not in last_start:
                notsaid.append((rs.name, rs.starts - 1))
            return read

        # ---- mid-sync ----
        for mode in modes:
            done = 0
            generation[mode] = 0
            while done < want:
                # A directory gives kills until its node has caught up; then
                # a new one starts from an empty database.
                name = 'rs-%s%s' % (mode, '' if generation[mode] == 0 else '-%d' % generation[mode])
                generation[mode] += 1
                rs = RustNode(self, scenario, name, [a.socketpath], sync=mode)
                nodes.setdefault(mode, []).append(rs)
                rs.start()
                self.say('kill: %s (database-sync %s) syncs from an empty database' % (name, mode))
                while done < want:
                    # A random moment: before it answers at all (the first
                    # blocks take seconds), or some blocks further on.
                    delay = rng.choice([rng.uniform(0.05, 1.0), rng.uniform(1.0, 4.0), rng.uniform(4.0, 9.0)])
                    end = time.time() + delay
                    caught_up = False
                    while time.time() < end:
                        self.transfers(a, 1, 'sync')
                        s = rs.status()
                        ha = self.head(a)
                        if s and ha and s['head']['blockNum'] >= ha['blockNum'] - 3:
                            caught_up = True
                            break
                        if not rs.alive():
                            raise Exception('%s exited by itself with status %s' % (rs.name, rs.child.returncode))
                        time.sleep(0.2)
                    if caught_up:
                        break
                    seen = self.kill_once(rs, 'sync')
                    read = restart(rs, seen)
                    done += 1
                    self.say('  kill %d/%d mid-sync of %s: head seen %s, head read after the restart %d (C++ head %s)'
                             % (done, want, rs.name, seen, read, (self.head(a) or {}).get('blockNum')))
            self.check(done >= want, 'database-sync %s: %d SIGKILLs mid-sync (in %d directories), each followed by a restart that recovered the store'
                       % (mode, done, generation[mode]))
        # Everybody to the head.
        for mode in modes:
            for rs in nodes[mode]:
                s = rs.wait_head(self.head(a)['blockNum'], timeout=600)
                ids_a = self.cpp_ids(a)
                self.check(s['head']['id'].upper() == ids_a.get(s['head']['blockNum']),
                           '%s reached the C++ head after its kills mid-sync; block %d has the id the C++ node logged' % (rs.name, s['head']['blockNum']))

        # ---- mid-follow ----
        followers = [nodes[mode][0] for mode in modes]
        done = {rs.name: 0 for rs in followers}
        self.say('kill: mid-follow')
        i = 0
        while min(done.values()) < want:
            rs = followers[i % len(followers)]
            i += 1
            if done[rs.name] >= want:
                continue
            # The node is following: at the head or one behind.
            deadline = time.time() + 240
            while time.time() < deadline:
                self.transfers(a, 1, 'follow')
                s, ha = rs.status(), self.head(a)
                if s and ha and s['head']['blockNum'] >= ha['blockNum'] - 1:
                    break
                time.sleep(0.3)
            else:
                raise TimeoutError('%s did not catch up before a kill mid-follow' % rs.name)
            end = time.time() + rng.uniform(0.0, 2.5)
            while time.time() < end:
                self.transfers(a, 1, 'follow')
                time.sleep(rng.uniform(0.0, 0.3))
            seen = self.kill_once(rs, 'follow')
            # The chain goes on while it is down.
            for _ in range(rng.randint(0, 3)):
                self.transfers(a, 1, 'down')
                time.sleep(0.5)
            read = restart(rs, seen)
            done[rs.name] += 1
            self.say('  kill %d/%d mid-follow of %s: head seen %s, head read after the restart %d'
                     % (done[rs.name], want, rs.name, seen, read))
        for rs in followers:
            self.check(done[rs.name] >= want, '%s: %d SIGKILLs mid-follow, each followed by a restart that recovered the store' % (rs.name, done[rs.name]))
        self.check(not behind, 'after no kill was the stored head behind a head the node had reported (%d kills)%s'
                   % (len(self.kills), '' if not behind else ': %s' % behind[:5]))
        self.check(not notsaid, 'every start after a kill said that it recovers the database (%d starts)%s'
                   % (len(self.kills), '' if not notsaid else ': not %s' % notsaid[:5]))

        # ---- the end: one block for everybody ----
        everyone = [rs for mode in modes for rs in nodes[mode]]
        self.step('setSnapTime off',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}))
        settle = self.head(a)['blockNum'] + 6
        self.wait_head(a, settle, timeout=60)
        for rs in everyone:
            rs.wait_head(settle, timeout=300)
        complaints = self.cpp_complaints(a)
        a.shutdown()
        time.sleep(1.0)
        ids_a = self.cpp_ids(a)
        final_a = max(ids_a)
        final = {}
        for rs in everyone:
            try:
                rs.wait_head(final_a, timeout=120)
            except Exception as e:
                self.note('%s did not reach the last block of a (%d): %s' % (rs.name, final_a, e))
            final[rs.name] = rs.status()
            code = rs.stop(signal.SIGTERM)
            self.check(code == 0, '%s stopped on SIGTERM with status %s' % (rs.name, code))
        dump_a = os.path.join(out, 'a.statedump')
        self.cpp_statedump(a.dir, dump_a)
        for rs in everyone:
            s = final[rs.name]
            self.check(s is not None and s['head']['blockNum'] == final_a and s['head']['id'].upper() == ids_a[final_a],
                       '%s ended on the last block of the C++ producer (%d)' % (rs.name, final_a))
            # Every block it ever accepted, over all its lives: the C++ id.
            mine = rs.accepted()
            common = sorted(set(mine) & set(ids_a))
            differ = [n for n in common if mine[n] != ids_a[n]]
            missing = [n for n in range(2, final_a + 1) if n not in mine]
            self.check(len(common) > 0 and not differ and not missing,
                       '%s: %d block ids equal to the ids the C++ producer logged (blocks %d..%d), none missing over %d starts%s'
                       % (rs.name, len(common), common[0] if common else 0, common[-1] if common else 0, rs.starts,
                          '' if not differ else '; first difference at block %d' % differ[0]))
            self.report.setdefault('ids', {})[rs.name] = len(common)
            text = rs.log_text()
            failures = len(re.findall(r'Consensus failure', text))
            self.check(failures == 0 and s is not None and s['lastRejected'] is None,
                       '%s: no consensus failure, no block rejected (%d state checksums verified against the signed ones over the run)'
                       % (rs.name, len(re.findall(r'Verified state checksum', text))))
            path = os.path.join(out, rs.name + '.statedump')
            self.note(rs.dump(path))
            ok, rows, text = self.compare_dumps('%s against the C++ producer' % rs.name, dump_a, path)
            self.check(ok, text)
            self.report.setdefault('rows', {})[rs.name] = rows
            path_cpp = os.path.join(out, rs.name + '.by-cpp.statedump')
            try:
                self.cpp_statedump(rs.dir, path_cpp)
                ok, rows, text = self.compare_dumps("%s's database read by the C++ psitest, against the C++ producer" % rs.name, dump_a, path_cpp)
                self.check(ok, text)
            except Exception as e:
                self.check(False, "the C++ psitest reads %s's database: %s" % (rs.name, str(e)[:300]))
        p2p = [line for line in complaints if '[p2p]' in line or '[peer ' in line or '[consensus]' in line]
        self.note('lines above info about a peer in the C++ producer\'s log (its peers were killed %d times): %d' % (len(self.kills), len(p2p)))
        for line in p2p[:4]:
            self.note('  ' + line[:240])
        self.report['kills'] = self.kills
        per = {}
        for k in self.kills:
            key = '%s %s' % (k['node'], k['when'])
            per[key] = per.get(key, 0) + 1
        self.report['kills_per_node'] = per
        self.note('kills: %s' % per)
        self.save(scenario, cluster, everyone)

    def save(self, scenario, cluster, rust_nodes):
        logs = os.path.join(self.out, scenario, 'logs')
        os.makedirs(logs, exist_ok=True)
        for name, node in cluster.nodes.items():
            if os.path.exists(node.logpath):
                shutil.copyfile(node.logpath, os.path.join(logs, 'node-%s.log' % name))
        for rs in rust_nodes:
            for path in (rs.logpath, rs.outpath):
                if os.path.exists(path):
                    shutil.copyfile(path, os.path.join(logs, '%s-%s' % (rs.name, os.path.basename(path))))
        with open(os.path.join(self.out, scenario, 'report.json'), 'w') as f:
            json.dump({'checks': self.checks, 'report': self.report, 'steps': self.steps}, f, indent=1, sort_keys=True)

    # ---- phase: through ----------------------------------------------------

    def through(self):
        """A C++ node with an empty database whose only peer is a Rust node
        that follows a C++ producer: does it get the chain? (Not required
        for M1.)"""
        scenario = 'through'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        a = self.cpp_node(cluster, 'a')
        self.step('boot', lambda: a.boot(packages=self.args.packages), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)
        self.step('blocks', lambda: self.wait_blocks(a, self.args.through_blocks, timeout=600), required=True)
        x = self.cpp_node(cluster)
        rs = RustNode(self, scenario, 'rs', [a.socketpath, x.socketpath], extra=self.args.rs_extra.split(),
                      env={'PSINODE_RS_TRACE': '1'} if self.args.rs_trace else None).start()
        t0 = time.time()
        want = self.head(a)['blockNum']
        try:
            self.wait_head(x, want, timeout=self.args.through_timeout)
            self.check(True, 'a C++ node synced %d blocks through the Rust node in %.0f s' % (want - 1, time.time() - t0))
        except Exception as e:
            self.check(False, 'a C++ node synced through the Rust node: %s' % str(e)[:200])
        for i in range(10):
            try:
                self.push_account(a, i, 'thr')
            except Exception as e:
                self.note('push: %s' % str(e)[:100])
            time.sleep(0.8)
        # Both are at the producer's head before it stops (they got there
        # at their own speed: the node behind is one hop further).
        try:
            rs.wait_head(self.head(a)['blockNum'], timeout=120)
            self.wait_head(x, self.head(a)['blockNum'], timeout=120)
        except Exception as e:
            self.note('catching up: %s' % str(e)[:200])
        final_a = self.head(a)['blockNum']
        a.shutdown()
        time.sleep(1)
        ids_a = self.cpp_ids(a)
        final_a = max(ids_a)
        try:
            rs.wait_head(final_a, timeout=30)
            self.wait_head(x, final_a, timeout=30)
        except Exception as e:
            self.note('settling: %s' % str(e)[:200])
        head_x = self.head(x)
        complaints = self.cpp_complaints(x)
        x.shutdown()
        s = rs.status()
        t = time.time()
        code = rs.stop(signal.SIGTERM)
        took = time.time() - t
        self.check(code == 0 and took < 5, 'the Rust node stopped on SIGTERM with status %s in %.1f s (its peers were gone)' % (code, took))
        ids_x = self.cpp_ids(x)
        common = sorted(set(ids_x) & set(ids_a))
        differ = [n for n in common if ids_x[n] != ids_a[n]]
        self.check(head_x is not None and head_x['blockNum'] == final_a and not differ,
                   'the C++ node behind the Rust node ended on block %s (the producer: %d); %d block ids equal to the producer\'s'
                   % (head_x and head_x['blockNum'], final_a, len(common)))
        dump_a = os.path.join(out, 'a.statedump')
        dump_x = os.path.join(out, 'x.statedump')
        self.cpp_statedump(a.dir, dump_a)
        self.cpp_statedump(x.dir, dump_x)
        ok, rows, text = self.compare_dumps('the C++ node that got every block from the Rust node, against the C++ producer', dump_a, dump_x)
        self.check(ok, text)
        sent = len(re.findall(r'Sending message: block:', rs.log_text()))
        self.note('the Rust node sent %d block messages; %s' % (sent, s and 'received %d' % s['blocksReceived']))
        # How long the link took over each large write (--rs-trace only).
        text = rs.log_text()
        starts = [(parse_time(m.group(1)), int(m.group(2))) for m in re.finditer(r'^\[(\S+)\] \[debug\] \[p2p-link\][^\n]*?: write of (\d+) bytes starts', text, re.M)]
        ends = [(parse_time(m.group(1)), int(m.group(2))) for m in re.finditer(r'^\[(\S+)\] \[debug\] \[p2p-link\][^\n]*?: write of (\d+) bytes ended', text, re.M)]
        slow = sorted(((e[0] - s0[0], s0[1]) for s0, e in zip(starts, ends) if s0[1] == e[1]), reverse=True)[:1]
        if slow:
            self.check(slow[0][0] < 10, 'the slowest of %d writes took %.2f s (%d bytes)' % (len(ends), slow[0][0], slow[0][1]))
            self.report.setdefault('through', {})['slowest_write_seconds'] = round(slow[0][0], 2)
        p2p = [line for line in complaints if '[p2p]' in line or '[peer ' in line or '[consensus]' in line]
        self.check(not p2p, 'the C++ node whose only peer is the Rust node logged nothing above info about it (%d lines above info in all)' % len(complaints))
        for line in complaints[:6]:
            self.note('x: ' + line[:260])
        self.report.setdefault('through', {}).update({'blocks': final_a - 1, 'blocks_sent': sent, 'rows': rows, 'sigterm_seconds': round(took, 2)})
        self.save(scenario, cluster, [rs])

    # ---- phase: bad --------------------------------------------------------

    def bad(self):
        scenario = 'bad'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        a = self.cpp_node(cluster, 'a')
        self.say('bad: booting the C++ producer')
        self.step('boot', lambda: a.boot(packages=['Minimal', 'Explorer', 'AuthSig']), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('blocks', lambda: self.wait_blocks(a, 4), required=True)
        counter = [0]

        def busy(seconds):
            end = time.time() + seconds
            while time.time() < end:
                counter[0] += 1
                try:
                    self.push_account(a, counter[0], 'bad')
                except Exception as e:
                    self.note('push failed: %s' % str(e)[:120])
                time.sleep(0.8)

        rust_nodes = []
        results = {}
        reasons = ('signature invalid', 'Invalid producer for block', 'blockId does not match',
                   'proofs and claims', 'invalid argument encoding', 'aborted with message')
        fatal = 'Consensus failure: failed to switch forks, because there is no viable head block'

        def reason_of(lines):
            for line in lines:
                for text in reasons:
                    if text in line:
                        return text
            return None

        for kind in self.args.kinds.split(','):
            self.say('bad: %s' % kind)
            n = self.head(a)['blockNum'] + 8
            relay = {}
            for who in ('rs', 'cpp'):
                name = 'relay-%s-%s' % (kind, who)
                path = os.path.join(self.work, scenario, name + '.sock')
                self.spawn([self.tool('ws-relay'), '--listen', path, '--target', a.socketpath,
                            '--out', os.path.join(out, name + '.p2pcap'), '--seconds', str(self.args.time_limit),
                            '--corrupt', '%s@%d' % (kind, n)],
                           os.path.join(out, 'logs', name + '.log'))
                for _ in range(100):
                    if os.path.exists(path):
                        break
                    time.sleep(0.05)
                relay[who] = path
            rs = RustNode(self, scenario, 'rs-' + kind, [relay['rs']]).start()
            rust_nodes.append(rs)
            v = self.cpp_node(cluster)
            self.connect_via(v, relay['cpp'])

            def relay_note(who):
                with open(os.path.join(out, 'logs', 'relay-%s-%s.log' % (kind, who))) as f:
                    return re.search(r'corrupted block (\d+): \S+ id (\S+) -> (\S+)', f.read())

            def warnings_rs():
                return rs.complaints()

            def warnings_cpp():
                return [line for line in self.cpp_log(v).splitlines()
                        if re.search(r'\] \[(warning|error|critical)\]', line) and 'History events' not in line]

            # Transactions keep coming until both nodes have had the bad block
            # and said something about it.
            deadline = time.time() + 90
            while time.time() < deadline:
                busy(2)
                if relay_note('rs') and relay_note('cpp') and reason_of(warnings_rs()) and reason_of(warnings_cpp()):
                    break
            busy(3)
            corrupted = {who: relay_note(who) for who in relay}
            self.check(all(corrupted.values()), '%s: each relay changed one block (%s)' % (
                kind, ', '.join('%s: block %s' % (who, m.group(1) if m else '-') for who, m in corrupted.items())))
            if not all(corrupted.values()):
                rs.stop(signal.SIGTERM)
                continue
            bad_num = {who: int(m.group(1)) for who, m in corrupted.items()}
            same_id = {who: m.group(2) == m.group(3) for who, m in corrupted.items()}
            rs_lines, v_lines = warnings_rs(), warnings_cpp()
            rs_exit = rs.child.poll()
            v_exit = v.child.poll()
            s = rs.status()
            res = {'bad_block': bad_num, 'id_unchanged': same_id['rs'],
                   'rust': {'exit': rs_exit, 'said': [line[:300] for line in rs_lines[:4]]},
                   'cpp': {'exit': v_exit, 'said': [line[:300] for line in v_lines[:4]]}}
            self.note('%s: block %d changed (%s); the C++ producer is at %d' % (
                kind, bad_num['rs'], 'same id' if same_id['rs'] else 'another id', self.head(a)['blockNum']))
            for line in rs_lines[:4]:
                self.note('    rs:  ' + line[:300])
            for line in v_lines[:4]:
                self.note('    c++: ' + line[:300])
            # 1. the reason
            self.check(reason_of(rs_lines) is not None and reason_of(rs_lines) == reason_of(v_lines),
                       '%s: the Rust node refused the block for the reason the C++ node gave: %r (C++: %r)' % (
                           kind, reason_of(rs_lines), reason_of(v_lines)))
            res['reason'] = {'rust': reason_of(rs_lines), 'cpp': reason_of(v_lines)}
            # 2. what it did: disconnected the peer (the refusal is logged on
            # the peer's channel and the connection is closed), or took the
            # block, failed to execute it, and stopped with a consensus
            # failure.
            rs_fatal = any(fatal in line for line in rs_lines)
            v_fatal = any(fatal in line for line in v_lines)
            rs_dropped_peer = any(re.search(r'\[warning\] \[p2p\] \[peer \d+\]', line) for line in rs_lines)
            v_dropped_peer = any(re.search(r'\[warning\] \[p2p\] \[peer \d+\]', line) for line in v_lines)
            res['consensus_failure'] = {'rust': rs_fatal, 'cpp': v_fatal}
            res['disconnected_peer'] = {'rust': rs_dropped_peer, 'cpp': v_dropped_peer}
            self.check(rs_fatal == v_fatal and rs_dropped_peer == v_dropped_peer,
                       '%s: the Rust node did what the C++ node did: %s (Rust: peer dropped %s, consensus failure %s; C++: %s, %s)' % (
                           kind, 'stopped with a consensus failure' if v_fatal else 'disconnected the peer' if v_dropped_peer else 'neither',
                           rs_dropped_peer, rs_fatal, v_dropped_peer, v_fatal))
            if v_fatal or rs_fatal:
                self.check((rs_exit == 1) == (v_exit is not None and v_exit != 0),
                           '%s: both processes exited (Rust status %s, C++ status %s)' % (kind, rs_exit, v_exit))
            else:
                self.check(rs_exit is None, '%s: the Rust node is running after the bad block' % kind)
                # It never had the bad block as its head.
                ids = self.cpp_ids(a)
                mine = rs.accepted()
                wrong = [num for num in mine if ids.get(num) != mine[num]]
                self.check(not wrong, '%s: the Rust node accepted no block that is not a block of the C++ producer (%d accepted)' % (kind, len(mine)))
            # 3. recovery. A node that dropped the peer gets the real block
            # on a new connection (the Rust node reconnects by itself, the
            # C++ node was connected once with POST /connect and is told
            # again). A node that stopped is started again, which forgets
            # the bad block.
            if rs_exit is not None:
                rs.start()
            if v_exit is not None:
                try:
                    del v.child
                except Exception:
                    pass
                v.start()
            try:
                self.connect_via(v, relay['cpp'])
            except Exception as e:
                self.note('reconnect of the C++ node: %s' % str(e)[:200])
            busy(6)
            target = self.head(a)['blockNum']
            ok_rs = ok_v = False
            try:
                s = rs.wait_head(target, timeout=90)
                ids = self.cpp_ids(a)
                ok_rs = s['head']['id'].upper() == ids.get(s['head']['blockNum'])
            except Exception as e:
                self.note('%s: Rust node: %s' % (kind, str(e)[:200]))
            try:
                self.wait_head(v, target, timeout=90)
                ok_v = True
            except Exception as e:
                self.note('%s: C++ node: %s' % (kind, str(e)[:200]))
            res['recovered'] = {'rust': ok_rs, 'cpp': ok_v}
            self.check(ok_rs and ok_v, '%s: both recovered and reached block %d (Rust %s, C++ %s)' % (kind, target, ok_rs, ok_v))
            if rs_exit is not None:
                resumed = rs.read_heads()
                self.note('%s: the Rust node restarted at block %s' % (kind, resumed[-1:]))
            code = rs.stop(signal.SIGTERM)
            self.check(code == 0, '%s: the Rust node stopped on SIGTERM (status %s)' % (kind, code))
            try:
                v.shutdown()
            except Exception:
                pass
            results[kind] = res
        self.report['bad'] = results
        lines = self.cpp_complaints(a)
        kinds_seen = {}
        for line in lines:
            key = re.sub(r'\d+', 'N', re.sub(r'^\[\S+\] ', '', line))[:120]
            kinds_seen[key] = kinds_seen.get(key, 0) + 1
        self.note('the C++ producer logged %d lines above info:' % len(lines))
        for key, count in sorted(kinds_seen.items(), key=lambda kv: -kv[1]):
            self.note('  a x%d: %s' % (count, key))
        a.shutdown()
        for child in self.children:
            self.stop(child)
        self.save(scenario, cluster, rust_nodes)

    def aux_evidence(self, out, g, rs_aux):
        """Both followers behind the proof-rewriting relays: did irreversibility
        advance on proofs that hold one producer's commit repeated?"""
        result = {}
        for who, commits, complaints in (
                ('cpp', self.cpp_commits(g), self.cpp_complaints(g)),
                ('rs', rs_aux.commits(), rs_aux.complaints())):
            with open(os.path.join(out, 'logs', 'relay-aux-%s.log' % who)) as f:
                notes = re.findall(r'aux rewritten in block (\d+): proof of block (\d+): (\d+) commits, all now the commit of (\S+)', f.read())
            proofs = [(int(blk), int(of), int(n), prod) for blk, of, n, prod in notes]
            multi = [p for p in proofs if p[2] >= 2]
            first = multi[0][1] if multi else None
            last = multi[-1][1] if multi else None
            numbers = [n for _, n in commits]
            reached = [n for n in numbers if first is not None and n >= first]
            result[who] = {'proofs_rewritten': len(multi), 'first_proof_of': first, 'last_proof_of': last,
                           'commits_at_or_after': len(reached), 'last_commit': numbers[-1] if numbers else None,
                           'complaints': [line[:200] for line in complaints[:4]]}
            self.note('aux %s: %d proofs rewritten to one producer repeated (of blocks %s..%s); it committed up to block %s (%d commit steps at or after block %s); complaints: %s'
                      % (who, len(multi), first, last, numbers[-1] if numbers else None, len(reached), first, result[who]['complaints']))
        self.report['aux'] = result
        c, r = result['cpp'], result['rs']
        self.check(c['proofs_rewritten'] >= 3 and c['commits_at_or_after'] >= 3,
                   'the C++ follower behind the rewriting relay advanced irreversibility on proofs that hold one producer\'s commit repeated (%d proofs, last commit %s)'
                   % (c['proofs_rewritten'], c['last_commit']))
        self.check(r['proofs_rewritten'] >= 3 and (r['commits_at_or_after'] >= 3) == (c['commits_at_or_after'] >= 3),
                   'the Rust node behind the same kind of relay did the same (%d proofs, last commit %s)'
                   % (r['proofs_rewritten'], r['last_commit']))

    # ---- phase: cluster ----------------------------------------------------

    def cluster_phase(self):
        scenario = 'cluster'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        names = ['a', 'b', 'c', 'd']
        nodes = [self.cpp_node(cluster, n) for n in names]
        a, b, c, d = nodes
        self.say('cluster: booting')
        self.step('boot', lambda: a.boot(packages=['Minimal', 'Explorer', 'AuthSig']), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        # A line a - b - c - d, and the triangle a - c closed from the start,
        # so that stopping any one producer leaves the others connected.
        for lower, upper in ((a, b), (b, c), (c, d), (a, c), (b, d)):
            self.step('%s connects to %s' % (upper.hostname, lower.hostname),
                      lambda upper=upper, lower=lower: upper.connect(lower), required=True)
        for n in (b, c, d):
            self.step('%s syncs' % n.hostname, lambda n=n: self.wait_head(n, self.head(a)['blockNum']), required=True)
        # The two followers, each connected to a and c: a C++ node that does
        # not produce, and the Rust node (from an empty database).
        f = self.cpp_node(cluster)
        for peer in (a, c):
            self.step('C++ follower f connects to %s' % peer.hostname, lambda peer=peer: f.connect(peer), required=True)
        rs = RustNode(self, scenario, 'rs', [a.socketpath, c.socketpath]).start()
        self.step('f syncs', lambda: self.wait_head(f, self.head(a)['blockNum']), required=True)
        self.step('rs syncs', lambda: rs.wait_head(self.head(a)['blockNum'], timeout=300), required=True)
        auth = [{'name': n.producer, 'auth': self.new_key(n)} for n in nodes]
        phases = []
        samples = []

        # A second pair of followers, each behind a relay to b that rewrites
        # every irreversibility proof to hold one producer's commit repeated
        # and withholds the bare prepares and commits (NOTES.md, "In the
        # C++", 1): what a C++ node accepts as a proof, and that the Rust
        # node accepts the same.
        aux = {}
        if not self.args.no_aux:
            for who in ('rs', 'cpp'):
                name = 'relay-aux-%s' % who
                path = os.path.join(self.work, scenario, name + '.sock')
                self.spawn([self.tool('ws-relay'), '--listen', path, '--target', b.socketpath,
                            '--out', os.path.join(out, name + '.p2pcap'), '--seconds', str(self.args.time_limit),
                            '--corrupt', 'aux@1'],
                           os.path.join(out, 'logs', name + '.log'))
                for _ in range(100):
                    if os.path.exists(path):
                        break
                    time.sleep(0.05)
                aux[who] = path
            g = self.cpp_node(cluster)
            self.connect_via(g, aux['cpp'])
            rs_aux = RustNode(self, scenario, 'rs-aux', [aux['rs']]).start()

        def sample(tag):
            s = rs.status()
            hf = self.head(f)
            front = self.front
            hfr = self.head(front)
            if s and hfr:
                samples.append((time.time(), tag, hfr['blockNum'], s['head']['blockNum'], s['irreversible']['blockNum'],
                                hf['blockNum'] if hf else None, s['term'], s['producers']))

        def blocks(n, tag, timeout=120):
            """Waits for n more blocks on the front node, sampling."""
            start = self.head(self.front)['blockNum']
            deadline = time.time() + timeout
            while time.time() < deadline:
                sample(tag)
                h = self.head(self.front)
                if h and h['blockNum'] >= start + n:
                    return h
                time.sleep(0.5)
            raise TimeoutError('%s did not produce %d blocks (%s)' % (self.front.hostname, n, tag))

        def producers(which, algorithm, timeout=120):
            self.front.set_producers(which, algorithm=algorithm)
            self.front.wait(predicates.producers_are([p['name'] for p in which]), timeout=timeout)

        def phase(name):
            s = rs.status()
            phases.append((name, time.time(), s and s['head']['blockNum']))
            self.say('cluster: %s (rs at %s)' % (name, s and (s['head']['blockNum'], s['irreversible']['blockNum'], s['term'], s['producers'])))

        self.front = a
        phase('cft with a, b, c')
        self.step('cft with a, b, c', lambda: producers(auth[0:3], 'cft'), required=True)
        self.step('setSnapTime 2', lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 2}))
        self.step('blocks (cft)', lambda: blocks(8, 'cft'))
        phase('bft with a, b, c, d')
        self.step('bft with a, b, c, d', lambda: producers(auth, 'bft'), required=True)
        self.step('blocks (bft)', lambda: blocks(10, 'bft'))
        if aux:
            # The pair behind the relays started when the chain was some
            # fifty blocks long, and the Rust node (a debug build) takes
            # about 25 s over the first nine, which install packages: it
            # may still be catching up. Both are compared once the Rust
            # node has every block the C++ one had at this moment.
            try:
                rs_aux.wait_head(self.head(g)['blockNum'], timeout=120)
            except Exception as e:
                self.note('rs-aux: %s' % str(e)[:200])
            self.aux_evidence(out, g, rs_aux)
            try:
                g.shutdown()
            except Exception:
                pass
            code = rs_aux.stop(signal.SIGTERM)
            self.check(code == 0, 'rs-aux stopped on SIGTERM with status %s' % code)
        for name in ('alicecap', 'bobbycap'):
            self.step('new account %s' % name,
                      lambda name=name: self.front.push_action('root', 'accounts', 'newAccount',
                                                               {'name': name, 'authService': 'auth-any', 'mode': 2}))
        # Stop the BFT leader: the others time out (10 s) and change view.
        leader_name = (self.head(a) or {}).get('producer')
        leader = cluster.nodes.get(leader_name)
        term_before = (self.head(a) or {}).get('term')
        phase('bft, leader %s stopped' % leader_name)
        self.front = [n for n in (a, c) if n is not leader][0]
        self.step('stop the bft leader %s' % leader_name, lambda: leader.shutdown(), required=True)
        self.step('blocks after the view change', lambda: blocks(6, 'bft-viewchange', timeout=180), required=True)
        term_after = (self.head(self.front) or {}).get('term')
        self.check(term_after is not None and term_before is not None and term_after > term_before,
                   'the view changed: term %s before the leader stopped, %s after' % (term_before, term_after))
        phase('bft, %s restarted' % leader_name)

        def restart():
            leader.start()
            for other in nodes:
                if other is not leader:
                    try:
                        leader.connect(other)
                    except Exception:
                        pass
            # The C++ follower was connected to a and c once (POST /connect);
            # the Rust node reconnects by itself.
            if leader in (a, c):
                try:
                    f.connect(leader)
                except Exception:
                    pass
            self.wait_head(leader, self.head(self.front)['blockNum'], timeout=180)
        self.step('restart %s' % leader_name, restart)
        self.step('blocks (bft, all four)', lambda: blocks(5, 'bft-again', timeout=180))
        self.step('new account carolcap',
                  lambda: self.front.push_action('root', 'accounts', 'newAccount',
                                                 {'name': 'carolcap', 'authService': 'auth-any', 'mode': 2}))
        phase('cft with a, b, c again')
        self.step('cft with a, b, c again', lambda: producers(auth[0:3], 'cft', timeout=180), required=True)
        self.step('blocks (cft again)', lambda: blocks(6, 'cft-again', timeout=180))
        # A CFT election: stop whoever leads.
        leader_name2 = (self.head(self.front) or {}).get('producer')
        leader2 = cluster.nodes.get(leader_name2)
        term_before2 = (self.head(self.front) or {}).get('term')
        phase('cft, leader %s stopped' % leader_name2)
        survivors = [n for n in (a, b, c) if n is not leader2]
        self.front = [n for n in (a, c, b) if n is not leader2][0]
        self.step('stop the cft leader %s' % leader_name2, lambda: leader2.shutdown(), required=True)
        self.step('blocks after the election', lambda: blocks(6, 'cft-election', timeout=180), required=True)
        term_after2 = (self.head(self.front) or {}).get('term')
        self.check(term_after2 is not None and term_before2 is not None and term_after2 > term_before2,
                   'an election: term %s before the leader stopped, %s after' % (term_before2, term_after2))
        self.step('setSnapTime off',
                  lambda: self.front.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}))
        self.step('blocks', lambda: blocks(5, 'end', timeout=120))
        phase('end')
        failed_steps = [s for s in self.steps if not s['ok']]
        self.check(not failed_steps, 'the cluster went through every phase (%d steps, %d failed)' % (len(self.steps), len(failed_steps)))
        for s in failed_steps[:6]:
            self.note('failed step: %s: %s' % (s['step'], s.get('error', '')[:200]))

        # ---- the end: stop the producers, the followers settle ----
        alive = [n for n in nodes if getattr(n, 'child', None) is not None and n.child.poll() is None]
        complaints = {n.hostname: self.cpp_complaints(n) for n in nodes + [f]}
        for n in alive:
            if n is not self.front:
                try:
                    n.shutdown()
                except Exception:
                    pass
        final_front = self.head(self.front)
        self.front.shutdown()
        time.sleep(1.5)
        self.stable_head(lambda: self.head(f), seconds=3, timeout=30)
        s_final = None
        last = None
        for _ in range(40):
            s_final = rs.status()
            if s_final and last and s_final['head'] == last['head']:
                break
            last = s_final
            time.sleep(0.5)
        hf = self.head(f)
        f.shutdown()
        code = rs.stop(signal.SIGTERM)
        self.check(code == 0, 'rs stopped on SIGTERM with status %s' % code)

        # ---- compare ----
        ids = {}
        for n in nodes:
            ids.update(self.cpp_ids(n))
        mine = rs.accepted()
        common = sorted(set(mine) & set(ids))
        # A height can have blocks of more than one fork; compare against
        # the follower's chain.
        ids_f = self.cpp_ids(f)
        common_f = sorted(set(mine) & set(ids_f))
        differ = [n for n in common_f if mine[n] != ids_f[n]]
        self.check(len(common_f) > 0 and not differ,
                   'rs: %d block ids equal to the ids the C++ follower f logged at the same heights (blocks %d..%d)%s'
                   % (len(common_f), common_f[0] if common_f else 0, common_f[-1] if common_f else 0,
                      '' if not differ else '; differences at %s' % differ[:5]))
        self.report['ids'] = len(common_f)
        self.check(s_final is not None and hf is not None and s_final['head']['blockNum'] == hf['blockNum']
                   and s_final['head']['id'].upper() == ids_f.get(hf['blockNum']),
                   'rs and the C++ follower f ended on the same block: %s / %s' % (s_final and s_final['head']['blockNum'], hf and hf['blockNum']))
        if s_final:
            self.check(s_final['lastRejected'] is None and s_final['peersDisconnectedForError'] == 0,
                       'rs rejected no block and disconnected no peer (%s, %s)' % (s_final['lastRejected'], s_final['lastPeerError']))
            self.note('rs: %d messages received, %d sent, %d envelopes forwarded, %d blocks received, %d executed, %d checksums computed, %d signed checksums verified'
                      % (s_final['messagesReceived'], s_final['messagesSent'], s_final['envelopesForwarded'], s_final['blocksReceived'],
                         s_final['blocksExecuted'], s_final['checksumsComputed'], s_final['stateSignaturesVerified']))
            self.report['stats'] = s_final

        # Irreversibility in time: the commit index of each follower as a
        # step function of time (from the "Committing block N" lines both
        # log); at every commit of one, when did the other reach it.
        cf = self.cpp_commits(f)
        cr = rs.commits()

        def reached(events, n):
            for t, m in events:
                if m >= n:
                    return t
            return None
        t_start = phases[0][1]
        deltas = []
        missing = []
        for t, n in cf:
            if t < t_start:
                continue
            tr = reached(cr, n)
            if tr is None:
                missing.append(n)
            else:
                deltas.append((tr - t, n))
        self.check(len(deltas) > 10, 'irreversibility: %d commits of the C++ follower f after the first producer change, each reached by rs' % len(deltas))
        if deltas:
            worst = max(deltas, key=lambda d: abs(d[0]))
            late = [d for d in deltas if d[0] > 3.0]
            self.check(not late and not [n for n in missing if n < (cr[-1][1] if cr else 0)],
                       'irreversibility: rs reached every commit of f within 3 s of f (worst %+.2f s at block %d; mean %+.3f s; %d never reached, which are the last before the stop: %s)'
                       % (worst[0], worst[1], sum(d[0] for d in deltas) / len(deltas), len(missing), missing[:5]))
            self.report['irreversibility'] = {'compared': len(deltas), 'worst_seconds': round(worst[0], 3),
                                              'mean_seconds': round(sum(d[0] for d in deltas) / len(deltas), 3),
                                              'final_f': cf[-1][1] if cf else None, 'final_rs': cr[-1][1] if cr else None}
        self.check(bool(cf) and bool(cr) and abs(cf[-1][1] - cr[-1][1]) <= 1,
                   'irreversibility: the last committed block is %s on f and %s on rs' % (cf[-1][1] if cf else None, cr[-1][1] if cr else None))
        # The sequences of commit numbers.
        seq_f = [n for t, n in cf if t >= t_start]
        seq_r = [n for t, n in cr if t >= t_start]
        self.note('commit sequences after the first producer change: f %d steps, rs %d steps; equal: %s' % (len(seq_f), len(seq_r), seq_f == seq_r))
        if seq_f != seq_r:
            only_f = [n for n in seq_f if n not in seq_r]
            only_r = [n for n in seq_r if n not in seq_f]
            self.note('  commit numbers only f logged: %s; only rs logged: %s' % (only_f[:12], only_r[:12]))
        self.report['commit_sequence_equal'] = seq_f == seq_r
        # Phases followed.
        text = rs.log_text()
        actives = re.findall(r'Active producers: ([^\n]*)', text)
        self.note('rs followed these producer sets: %s' % actives)
        self.check(any(x.startswith('BFT:') for x in actives) and sum(1 for x in actives if x.startswith('CFT:[a,b,c]')) >= 2,
                   'rs followed CFT (3 producers), BFT (4), and CFT again')
        views = re.findall(r'\[consensus\][^\n]*?: view change: term=(\d+) leader=(\S+)', text)
        self.note('rs logged view changes to terms %s' % views)
        lagmax = max((s[2] - s[3]) for s in samples) if samples else None
        self.note('head lag of rs behind the front producer over %d samples: at most %s blocks' % (len(samples), lagmax))
        self.report['max_lag'] = lagmax
        self.report['phases'] = [(n, h) for n, _, h in phases]
        self.check(len(re.findall(r'Consensus failure', text)) == 0, 'rs logged no consensus failure')

        # ---- state ----
        dump_f = os.path.join(out, 'f.statedump')
        self.cpp_statedump(f.dir, dump_f)
        path = os.path.join(out, 'rs.statedump')
        self.note(rs.dump(path))
        ok, rows, text = self.compare_dumps('rs against the C++ follower f', dump_f, path)
        self.check(ok, text)
        self.report['rows'] = rows

        # ---- the C++ nodes are content ----
        total = 0
        for name, lines in sorted(complaints.items()):
            total += len(lines)
            kinds = {}
            for line in lines:
                key = re.sub(r'[0-9A-Fa-f]{16,}', '#', re.sub(r'^\[\S+\] ', '', line))
                key = re.sub(r'\d+', 'N', key)[:140]
                kinds[key] = kinds.get(key, 0) + 1
            for key, count in sorted(kinds.items(), key=lambda kv: -kv[1])[:8]:
                self.note('%s x%d: %s' % (name, count, key))
        self.report['cpp_complaints'] = {k: len(v) for k, v in complaints.items()}
        self.note('lines above info in the C++ logs: %s' % self.report['cpp_complaints'])
        self.save(scenario, cluster, [rs])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='the C++ build tree (psinode, psitest, rust/release/psibase, share/)')
    parser.add_argument('--phase', required=True, choices=['single', 'bad', 'cluster', 'through', 'kill', 'http'])
    parser.add_argument('--psinode-rs', default=os.path.join(RUST, 'psinode-vm', 'target', 'debug', 'psinode-rs'))
    parser.add_argument('--tools', default=os.path.join(RUST, 'psinode-vm', 'target', 'debug'),
                        help='where ws-relay is (cargo build -p psinode-difftest --bins)')
    parser.add_argument('--state-dump', required=True, help='the state-dump wasm tool (psinode-difftest/state-dump), run under <build>/psitest')
    parser.add_argument('--work', help='scratch directory (default: a new /tmp/psinode-rs-sync-*)')
    parser.add_argument('--out', help='where reports and logs go (default: <work>/out)')
    parser.add_argument('--keep', action='store_true', help='keep the scratch directory')
    parser.add_argument('--time-limit', type=int, default=1400)
    parser.add_argument('--before-seconds', type=int, default=150, help='single: seconds of transfers before the Rust node starts')
    parser.add_argument('--follow-seconds', type=int, default=130, help='single: seconds of live follow')
    parser.add_argument('--kinds', default='signature,header,producer,transaction,startblock', help='bad: the corruptions')
    parser.add_argument('--packages', nargs='*', default=['Minimal', 'Explorer', 'AuthSig', 'TokenUsers'])
    parser.add_argument('--install', nargs='*', default=['Nop', 'Kvtests', 'Chainmail', 'Docs'])
    parser.add_argument('--transfers', type=int, default=10)
    parser.add_argument('--no-conformance', action='store_true')
    parser.add_argument('--rs-extra', default='', help='through: extra options for psinode-rs')
    parser.add_argument('--rs-trace', action='store_true', help='through: PSINODE_RS_TRACE=1 (the link logs every write)')
    parser.add_argument('--through-timeout', type=int, default=240)
    parser.add_argument('--through-blocks', type=int, default=10, help='through: blocks before the two nodes start')
    parser.add_argument('--kills', type=int, default=5, help='kill: SIGKILLs mid-sync and again mid-follow, per database-sync mode')
    parser.add_argument('--sync-modes', default='none,flush', help='kill: the database-sync modes')
    parser.add_argument('--seed', type=int, help='kill: the seed of the random moments (default: the time)')
    parser.add_argument('--no-through', action='store_true', help='single: without the C++ node that syncs through a Rust node')
    parser.add_argument('--no-aux', action='store_true', help='cluster: without the pair of followers behind proof-rewriting relays')
    parser.add_argument('--aot-cache', default='/tmp/psinode-rs-fixtures-cache/native-aot',
                        help="the C++ nodes' cache of compiled services")
    args = parser.parse_args()
    if args.work is None:
        args.work = tempfile.mkdtemp(prefix='psinode-rs-integ-', dir='/tmp')
    args.work = os.path.realpath(args.work)
    if args.out is None:
        args.out = os.path.join(args.work, 'out')
    os.makedirs(args.aot_cache, exist_ok=True)
    os.environ['PSIBASE_NATIVE_AOT_CACHE'] = args.aot_cache
    live = Live(args)

    def bail(signum, frame):
        raise SystemExit('stopped by signal %d' % signum)
    for s in (signal.SIGALRM, signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(s, bail)
    signal.alarm(args.time_limit)
    status = 0
    try:
        os.makedirs(live.out, exist_ok=True)
        {'single': live.single, 'bad': live.bad, 'cluster': live.cluster_phase, 'through': live.through,
         'kill': live.kill_phase, 'http': live.http_phase}[args.phase]()
    except BaseException as e:
        status = 1
        print('FAILED: %r' % (e,), flush=True)
        import traceback
        traceback.print_exc()
        try:
            for cluster in live.clusters:
                live.save(os.path.basename(cluster.dir), cluster, [])
        except Exception:
            pass
    finally:
        signal.alarm(0)
        live.cleanup()
        left = live.leftovers()
        if left:
            print('processes still running:\n  ' + '\n  '.join(left), flush=True)
            status = 1
        else:
            print('no process of this run is running', flush=True)
    if live.stop_seconds:
        worst = max(live.stop_seconds, key=lambda x: x[1])
        live.check(worst[1] < 5, 'every stop on a signal took less than 5 s: %d stops, the longest %.2f s (%s)' % (len(live.stop_seconds), worst[1], worst[0]))
        live.report['stops'] = live.stop_seconds
    failed = [text for ok, text in live.checks if not ok]
    print('%d checks, %d failed' % (len(live.checks), len(failed)), flush=True)
    for text in failed:
        print('  FAILED: ' + text[:400], flush=True)
    if failed:
        status = 1
    print('report: %s' % json.dumps(live.report, sort_keys=True, default=str)[:3000], flush=True)
    if not args.keep and status == 0:
        # Logs and reports are kept; the databases are not.
        for name in os.listdir(args.work):
            if name != 'out':
                shutil.rmtree(os.path.join(args.work, name), ignore_errors=True)
    print('scratch directory: %s' % args.work, flush=True)
    sys.exit(status)


if __name__ == '__main__':
    main()
