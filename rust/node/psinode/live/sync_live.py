#!/usr/bin/env python3
"""The M1 gate (doc/rust-node-port-plan.md, T17): `psinoder` against live
C++ nodes.

C++ nodes are booted from an existing build (never written to) in a new
scratch directory `/tmp/psinoder-integ-*`, every node on a unix socket
inside it. The Rust node is started as the C++ test harness starts a C++
node (a config file in its database directory with a logger section, the
same command line, `--peer` for its peers); it connects to the C++ nodes,
syncs, follows, is stopped and restarted, and is compared with them.

  sync_live.py --build <C++ build tree> --phase single|bad|cluster|through|kill|http|snapshot|snapshot-cluster|
                                                peers|produce|produce-dev|produce-cft|produce-bft|
                                                produce-peers|produce-cft-mesh|produce-bft-mesh|run-pool|
                                                snapshot-make|storage-full [options]

Phases (one chain each; run them one at a time, each under a time limit):

  single   One C++ producer with a signing key and signed state checkpoints
           every second, a few hundred blocks of activity. Then:
           1. catch-up: a Rust node with an empty database syncs to the head;
           2. kill and restart mid-sync: a second Rust node gets SIGTERM
              while it executes a block a third of the way (by its log: a
              node that catches up publishes its head at the end of a run
              of blocks), is restarted and resumes; a third gets SIGKILL at
              the same point, starts again from the head it had published
              and executes again what it had executed past it;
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
           state rows), and its store is read by the build's tester.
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

  snapshot (plan T26) One C++ producer with signed state checkpoints. At a
           few hundred blocks `psibase create-snapshot` of its directory.
           1. file: `psinoder-load-snapshot` loads it into an empty Rust
              database; the state is compared with what the C++
              `load-snapshot` loads; corrupted files go to both tools and
              what they say is compared; the Rust node then follows;
           2. receive: an empty Rust node whose peer is a C++ node that was
              loaded from the file gets a snapshot over p2p; two more sit
              behind relays that change one part / one signature, beside
              C++ nodes behind the same relays;
           3. serve: an empty C++ node whose only peer is a Rust node that
              was loaded from the file, and one whose only peer is the Rust
              node that got its snapshot over p2p;
           4. create: at the end `psibase create-snapshot` of every
              directory, compared byte for byte with the producer's.

  snapshot-cluster (plan T26) programs/psinode/tests/test_snapshot.py with
           Rust nodes: four C++ producers go CFT, BFT, CFT, so the snapshot
           needs a BFT irreversibility proof; the file is loaded by both
           tools; a Rust node receives a snapshot from a C++ node; C++
           nodes receive one from Rust nodes; create-snapshot at the end.

  produce  (plan T23) A chain booted and produced by a Rust node
           (`psinoder -p a`, driven through its HTTP like a C++ node:
           `psibase boot`, push_transaction, the key endpoint). It dials
           two C++ nodes: one follows from genesis, one starts late and
           syncs the whole chain. The capture's `single` activity
           (accounts, a signed transaction, a package, transfers, a
           producer key rotation, failing transactions, the native
           conformance cases, an endless loop), the psibase command line,
           SIGKILL twice mid-production, SIGTERM. At the end: block ids,
           signed state checksums, state rows and `create-snapshot` files
           compared; `psinode-replay` of the chain; then the same activity
           on a C++ producer of a second chain and every answer compared.
  produce-dev  (plan T23) `psibase boot` with the dev packages and a block
           signing key against a Rust producer and against a C++ producer,
           a C++ follower behind each, and the same psibase commands
           against both.
  produce-cft  (plan T24) Rust (r*) and C++ (c*) producers in one CFT
           set: [ra,ca,cb], then [ra,rb,ca], then [ra,rb,rc]. A C++ node
           that does not produce is the hub every producer is connected
           to. In each set the leader is stopped (a Rust one and a C++ one
           where the set has both), the others elect a leader, it comes
           back. Committed chains, state and the logs compared at the end.
           In each set a Rust producer is also killed right after it has
           voted in an election (PSINODE_RS_CRASH_AFTER=vote:1) and
           restarted: it must come back with the term and the vote of its
           consensus record, and vote for one candidate per term over all
           its lives (--no-crash-points: without).
  produce-bft  (plan T25) CFT [ra,ca,cb], then BFT with four producers of
           which 1, 2, then 3 are Rust, then CFT [ra,rb,ca]. In each BFT
           set a Rust producer is killed with SIGKILL mid-round and
           restarted, and the leader is stopped (a view change). Also
           checked from the Rust producers' logs: what each signed (one
           block per height and term). In each BFT set a Rust producer is
           also killed right after its third prepare, and again right
           after its third commit (PSINODE_RS_CRASH_AFTER), and restarted:
           it must come back with the block of its consensus record
           (--no-crash-points: without).

  peers    (plan T20) The Rust node's peers are x-peers': C++ nodes dial a
           Rust node (unix socket, TCP), `POST /connect` and `/disconnect`,
           the reconnect schedule, duplicate connections, a snapshot for a
           C++ node that dials in, clients that misbehave on /p2p.

  produce-peers  (the merge of T20 with T23 to T25) A Rust producer with
           incoming peers: C++ and Rust nodes dial it over its unix socket
           and over TCP and follow from genesis; transactions pushed to
           nodes that do not produce (compared with a C++ pair); SIGKILL
           and SIGTERM of the producer with its peers connected (who
           comes back, compared with a chain whose producer is a C++
           node); a C++ node far behind that dials a Rust producer whose
           block log starts at a snapshot and is sent one the Rust
           producer signed.
  produce-cft-mesh, produce-bft-mesh  produce-cft and produce-bft without
           the hub: every two producers are direct neighbours, with
           connections in both directions between the two kinds (C++
           dials Rust, Rust dials C++, Rust dials Rust, C++ dials C++); a
           transaction pushed to every producer that is not the leader
           (all four pairings); no connection of a Rust node may go
           silent.

  run-pool The run queue's workers (`service-threads`): transfers pushed
           at once to a Rust producer with 2 workers (service-threads = 4:
           the run queue has at most 2), and the same ones
           one at a time to one with 1 worker (the same answers; each in
           exactly one block); results that arrive after the head moved;
           an endless loop cut off on a worker while the node goes on;
           SIGTERM with a run in flight.

  snapshot-make  (gap 12) `psinoder-create-snapshot` against `psibase
           create-snapshot` on the directories of a C++ producer, a C++
           follower and a Rust follower, byte for byte; the Rust-made file
           loaded by both load programs; `psinoder-truncate-block-log`
           of a Rust and of a C++ node's directory (the log before and
           after, read by both nodes' tools); empty C++ and Rust nodes
           behind the truncated nodes are sent a snapshot; a Rust node
           started from the Rust-made file becomes the producer.
           (Every phase that makes a snapshot file also compares the two
           programs: `create_snapshot`.)
  storage-full  (gap 12) A Rust node and a C++ node with a
           `database-max-size` below what the chain needs: each stops by
           itself with the two critical lines and status 1; the Rust
           node's store verifies, it stops again with the same limit, and
           catches up without it.

Every child is killed by PID however the script ends; at the end the script
lists any process whose command line names the scratch directory and fails
if there is one. Run it under a time limit as well:

  perl -e 'alarm 1500; exec @ARGV' python3 rust/node/psinode/live/sync_live.py ...
"""
import argparse
import filecmp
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

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import socket_paths  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
NODE = os.path.abspath(os.path.join(HERE, '..', '..'))
sys.path.insert(0, os.path.join(NODE, 'psinode-difftest', 'capture'))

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
# What the transport (not the peer protocol) says in a C++ node's log when a
# connection breaks or a dial fails.
TRANSPORT = (r'Broken pipe|Connection reset|End of file|Socket is not connected|Connection refused|'
             r'No such file or directory|Operation canceled|stream truncated|Could not open p2p connection')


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


def free_port():
    """A free loopback port (a high one: the system picks it)."""
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.bind(('127.0.0.1', 0))
    port = s.getsockname()[1]
    s.close()
    return port


def open_stream(where, timeout=10):
    """A connection to a unix socket (a path) or to (host, port)."""
    if isinstance(where, str):
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    else:
        s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.settimeout(timeout)
    s.connect(where)
    return s


def http_request(where, method, target, host='x-peers.psibase.localhost', body=None, content_type=None, timeout=15):
    """One request on a connection of its own. Returns (status, headers,
    body): the status line's number, the header fields in lower case, the
    body's bytes."""
    s = open_stream(where, timeout)
    try:
        head = '%s %s HTTP/1.1\r\nHost: %s\r\nConnection: close\r\n' % (method, target, host)
        if content_type is not None:
            head += 'Content-Type: %s\r\n' % content_type
        if body is not None:
            head += 'Content-Length: %d\r\n' % len(body)
        s.sendall(head.encode() + b'\r\n' + (body or b''))
        data = b''
        while True:
            chunk = s.recv(65536)
            if not chunk:
                break
            data += chunk
    finally:
        s.close()
    head, _, rest = data.partition(b'\r\n\r\n')
    lines = head.decode('latin-1').split('\r\n')
    status = int(lines[0].split(' ')[1]) if lines and len(lines[0].split(' ')) > 1 else 0
    headers = {}
    for line in lines[1:]:
        name, _, value = line.partition(':')
        headers[name.strip().lower()] = value.strip()
    return status, headers, rest


def ws_binary_frames(s, pending=b'', timeout=10.0):
    """The payloads of the frames a server sends on an open WebSocket, one
    at a time (a generator): (opcode, payload). Ends when the connection
    closes or nothing arrives for `timeout` seconds. Server frames are not
    masked."""
    data = pending
    s.settimeout(timeout)
    while True:
        while True:
            if len(data) >= 2:
                n = data[1] & 0x7f
                head = 2
                if n == 126 and len(data) >= 4:
                    n, head = int.from_bytes(data[2:4], 'big'), 4
                elif n == 127 and len(data) >= 10:
                    n, head = int.from_bytes(data[2:10], 'big'), 10
                elif n >= 126:
                    n = None
                if n is not None and len(data) >= head + n:
                    opcode, payload = data[0] & 0x0f, data[head:head + n]
                    data = data[head + n:]
                    yield opcode, payload
                    continue
            break
        try:
            chunk = s.recv(65536)
        except socket.timeout:
            return
        if not chunk:
            return
        data += chunk


def ws_upgrade(where, host='x-peers.psibase.localhost', target='/p2p', timeout=10):
    """Opens a WebSocket by hand. Returns (socket, status, what was read
    after the reply's head)."""
    import base64
    s = open_stream(where, timeout)
    key = base64.b64encode(os.urandom(16)).decode()
    s.sendall(('GET %s HTTP/1.1\r\nHost: %s\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n'
               'Sec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n\r\n' % (target, host, key)).encode())
    data = b''
    while b'\r\n\r\n' not in data:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    head, _, rest = data.partition(b'\r\n\r\n')
    parts = head.split(b' ')
    return s, (int(parts[1]) if len(parts) > 1 else 0), rest


def ws_frame(payload, opcode=2, mask=None):
    """A masked frame, as a client sends it. (`mask=bytes(4)` leaves a big
    payload as it is.)"""
    mask = os.urandom(4) if mask is None else mask
    n = len(payload)
    head = bytes([0x80 | opcode])
    if n < 126:
        head += bytes([0x80 | n])
    elif n < 65536:
        head += bytes([0x80 | 126]) + n.to_bytes(2, 'big')
    else:
        head += bytes([0x80 | 127]) + n.to_bytes(8, 'big')
    if mask == bytes(4):
        return head + mask + payload
    return head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(payload))


def ws_read_until_closed(s, timeout, answer_close=True):
    """Reads frames until the peer closes the connection or `timeout`
    passes. A close frame is answered with one, as a WebSocket client
    does (a C++ node waits for that answer before it closes the
    connection). Returns (close frame seen, connection closed, seconds)."""
    started = time.time()
    data = b''
    close_frame = False
    s.settimeout(0.5)
    while time.time() - started < timeout:
        try:
            chunk = s.recv(65536)
        except socket.timeout:
            continue
        except OSError:
            return close_frame, True, time.time() - started
        if not chunk:
            return close_frame, True, time.time() - started
        data += chunk
        # Frames of a server are not masked.
        while len(data) >= 2:
            opcode, n, head = data[0] & 0x0f, data[1] & 0x7f, 2
            if n == 126:
                if len(data) < 4:
                    break
                n, head = int.from_bytes(data[2:4], 'big'), 4
            elif n == 127:
                if len(data) < 10:
                    break
                n, head = int.from_bytes(data[2:10], 'big'), 10
            if len(data) < head + n:
                break
            payload, data = data[head:head + n], data[head + n:]
            if opcode == 8 and not close_frame:
                close_frame = True
                if answer_close:
                    try:
                        s.sendall(ws_frame(payload[:2], opcode=8))
                    except OSError:
                        pass
    return close_frame, False, time.time() - started


# The config file a Rust node is given: the one the C++ test harness writes
# for a C++ node (programs/psinode/tests/psinode.py, `_default_config`), with
# the logger the C++ nodes of this script have (LOG_FORMAT, the capture's
# filter). Its three options have no subsystem in psinoder yet and are
# reported in its log as "not implemented in psinoder yet".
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
NOT_IMPLEMENTED = 'not implemented in psinoder yet'


# The cost of the row that records a transaction that is not sequenced
# (gofractally/psibase#2512): key + value are 35 bytes, and
# `storage_cost` of 35 is 35 + 12 + 35 * 35 // 256 = 51
# (doc/consensus/storage-billing.md). A transaction removes at most two
# such rows whose expiration has passed before its own is written.
RECORD_ROW_COST = 35 + 12 + 35 * 35 // 256
EXPIRED_RECORD_ROWS_REMOVED = (0, RECORD_ROW_COST, 2 * RECORD_ROW_COST)


class RustNode:
    """A psinoder process on a database directory, started as the C++ test
    harness starts a C++ node: a `config` file in the directory, `-l
    <dir>/socket --host psibase.localhost --p2p` on the command line; and
    `--peer <url>` for each peer, which the C++ takes too (x-admin reads
    it). Only the last line of options is psinoder's own."""

    def __init__(self, live, scenario, name, peers, extra=None, sync=None, env=None, hosts=(), p2p=True):
        self.live = live
        self.name = name
        self.dir = os.path.join(live.work, scenario, name)
        os.makedirs(self.dir, exist_ok=True)
        self.socketpath = socket_paths.socket_path(os.path.join(self.dir, 'socket'))
        self.logpath = os.path.join(self.dir, 'psinoder.log')
        self.outpath = os.path.join(self.dir, 'psinoder.out')
        self.peers = list(peers)
        self.extra = list(extra or [])
        self.sync = sync
        self.hosts = list(hosts)
        self.p2p = p2p
        self.env = dict(env or {})
        self.child = None
        self.starts = 0
        config = os.path.join(self.dir, 'config')
        if not os.path.exists(config):
            with open(config, 'x') as f:
                f.write(RS_CONFIG % ('database-sync = %s\n' % sync if sync else '', cc.LOG_FILTER, LOG_FORMAT))

    def start(self):
        argv = [self.live.psinoder, self.dir, '--insecure-test-mode', '-l', self.socketpath]
        for host in self.hosts:
            argv += ['--host', host]
        argv += ['--host', 'psibase.localhost'] + (['--p2p'] if self.p2p else [])
        for peer in self.peers:
            argv += ['--peer', peer]
        argv += ['--status-interval', '1', '--reconnect-seconds', '2', '--artifacts', self.live.rs_artifacts]
        # More options for every psinoder of the run (plan T32: service-threads and the thread options)
        argv += os.environ.get('PSINODE_RS_EXTRA', '').split()
        argv += self.extra
        env = dict(os.environ)
        # The installation: share/psibase/packages has the node-local
        # services, with which the node serves HTTP on its socket (the
        # status targets below are answered by that server, through x-http
        # and x-admin, like the C++ node's /native/admin/status).
        env['PSINODE_RS_PREFIX'] = self.live.build
        # A TCP listener (`-l` in `extra`): the one-time password, without
        # which x-admin does not let the node start (capture_chain.py)
        listen = [argv[i + 1] for i in range(len(argv) - 1) if argv[i] in ('-l', '--listen')]
        env.update(cc.admin_env([spec for spec in listen if spec != self.socketpath]))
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

    def request(self, method, target, service='x-peers', **kw):
        """(status, headers, body) of a request to one of the node's services."""
        return http_request(self.socketpath, method, target, host='%s.psibase.localhost' % service, **kw)

    def peer_list(self):
        """`GET /peers` on x-peers: the node's peer connections."""
        status, _, body = self.request('GET', '/peers')
        if status != 200:
            raise Exception('GET /peers: %s %r' % (status, body[:200]))
        return json.loads(body)

    def sockets(self):
        return unix_get(self.socketpath, '/native/admin/rs/sockets')

    def p2p_log(self):
        """(connects, disconnects) the peer manager logged: [(time, line)]."""
        connects, disconnects = [], []
        for line in self.log_text().splitlines():
            m = re.match(r'\[(\S+)\] \[info\] \[p2p\] \[peer (\d+)\][^:]*: (Connected|Disconnected)', line)
            if m:
                (connects if m.group(3) == 'Connected' else disconnects).append((parse_time(m.group(1)), line))
        return connects, disconnects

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

    def wait_accepted(self, num, timeout=300):
        """Waits until the node has logged that it executed block `num` or
        a later one ("Accepted block"), whether or not it has published it
        as its head: a node that catches up executes a run of blocks before
        its head moves. Returns the highest block executed so far."""
        deadline = time.time() + timeout
        while time.time() < deadline:
            if not self.alive():
                raise Exception('%s exited with %s' % (self.name, self.child.returncode))
            executed = self.accepted()
            if executed and max(executed) >= num:
                return max(executed)
            time.sleep(0.005)
        raise TimeoutError('%s did not execute block %d' % (self.name, num))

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
        r = subprocess.run([self.live.psinoder, self.dir, '--dump-state', path, '--dump-dbs', dbs,
                            '--artifacts', 'none'],
                           capture_output=True, text=True, timeout=180)
        if r.returncode != 0:
            raise Exception('--dump-state failed: %s %s' % (r.stdout[-500:], r.stderr[-500:]))
        return r.stdout.strip()


# The nodes this script names "C++" (ca, cb, the "C++ producer", ...) run
# the executable of --cpp-psinode. Without that option they run psinoder
# like every other node (cc.Capture: the node of a run with --psinoder is
# the Rust node), and what the script prints and records says so: a run of
# Rust nodes alone is not a run against a C++ node.
CPP_ROLE = 'Rust-as-C++'
CPP_LABELS = [
    # (not what is C++ whatever the nodes are: the tools, the tester, the build)
    (re.compile(r'C\+\+(?= (?!tools?\b|psitest|tests?\b|tester|build|reference|load\b|programs?\b|psinode|binary|executable)\w)'), CPP_ROLE),
    (re.compile(r'\(C\+\+(?=[,):])'), '(' + CPP_ROLE),
    (re.compile(r'-> C\+\+'), '-> ' + CPP_ROLE),
    (re.compile(r'C\+\+ ->'), CPP_ROLE + ' ->'),
    (re.compile(r'\bC\+\+(?=:)'), CPP_ROLE),
]


def cpp_role(text):
    """`text` with a node called C++ named as what it is in a run without
    a C++ node."""
    for pattern, label in CPP_LABELS:
        text = pattern.sub(label, text)
    return text


class RoleNamingOutput:
    """What is printed, with `cpp_role` applied to every line."""
    def __init__(self, out):
        self.out = out

    def write(self, text):
        return self.out.write(cpp_role(text))

    def __getattr__(self, name):
        return getattr(self.out, name)


class Live(cc.Capture):
    def __init__(self, args):
        super().__init__(args)
        self.psinoder = os.path.abspath(args.psinoder)
        # What the nodes the script calls C++ run
        self.cpp_is_rust = not args.cpp_psinode
        if args.cpp_psinode:
            self.psinode = os.path.abspath(args.cpp_psinode)
            if not (os.path.isfile(self.psinode) and os.access(self.psinode, os.X_OK)):
                sys.exit('--cpp-psinode %s: there is no such executable; a C++ node was asked for and none is run in its place'
                         % args.cpp_psinode)
            print('the nodes called C++ run %s' % self.psinode, flush=True)
        else:
            print('NO C++ NODE IN THIS RUN: --cpp-psinode was not given, so every node runs %s. The nodes the script '
                  'names as the C++ side (ca, cb, ..., "the C++ producer") are printed and recorded as "%s".'
                  % (self.psinoder, CPP_ROLE), flush=True)
            sys.stdout = RoleNamingOutput(sys.stdout)
        self.rs_artifacts = os.path.join(self.work, 'rs-artifacts')
        self.checks = []
        self.report = {}
        self.stop_seconds = []   # (node, seconds from SIGTERM to exit)

    # ---- reporting -------------------------------------------------------

    def say(self, text):
        print(text, flush=True)

    def check(self, ok, text):
        if self.cpp_is_rust:
            text = cpp_role(text)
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
        """Lines above info in a C++ node's log.

        Without one that is the harness's own doing: the first start of a
        producer in a new directory is given --skip-consensus-record-wait
        (programs/psinode/tests/psinode.py, new_producer), and a node that
        has the option says at warning level that it was used. One such
        line for each node is not a complaint (it is noted); a second one
        is returned like any other line."""
        text = self.cpp_log(node)[since:]
        lines = [line for line in text.splitlines() if re.search(r'\] \[(warning|error|critical|fatal)\]', line)]
        # Nor is the line a test node says at its start: the harness
        # starts every node with --insecure-test-mode.
        lines = [line for line in lines if ']: INSECURE TEST MODE: ' not in line]
        override = [line for line in lines if '--skip-consensus-record-wait was given: it signs without waiting' in line]
        if len(override) == 1:
            lines.remove(override[0])
            noted = self.__dict__.setdefault('override_noted', set())
            if node.hostname not in noted:
                noted.add(node.hostname)
                self.note('%s (C++) reported the --skip-consensus-record-wait of its first start' % node.hostname)
        return lines

    def tester_statedump(self, directory, path, dbs=('0', '2')):
        """The databases of a stopped node's directory, read by state-dump.wasm
        under the build's tester (--tester): the C++ psitestc in a build that
        chose it, psitestr in every other. Under psitestr a Rust node's
        directory is read by the node's own storage code a second time, not
        by C++ code."""
        tool = self.args.state_dump
        if not os.path.exists(tool):
            raise Exception('%s not built (see psinode-difftest/state-dump)' % tool)
        r = subprocess.run([self.args.tester, tool, directory, path] + list(dbs),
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
        # (ONE KEY FOR THE ONE PRODUCER. A producer takes a key of its own
        # at most once a day (`takeKey`), and nothing else gives a seated
        # producer another key: the change from one key to a second that
        # this run made here is no longer in it.)
        if not self.args.no_conformance:
            self.failures(a, key1)
            self.conformance(a)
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

        # ---- 4a. SIGTERM and SIGKILL mid-sync ----
        # A node that catches up executes the blocks it is sent in runs and
        # publishes its head at the end of a run (fork_db, "Catch-up"), so
        # its head says nothing about where it is in a run: the signal is
        # sent when its log shows it executing a block a third of the way
        # to the C++ head.
        mid = max(20, target // 3)
        rs2 = RustNode(self, scenario, 'rs2', [a.socketpath]).start()
        executing = rs2.wait_accepted(mid, timeout=300)
        code = rs2.stop(signal.SIGTERM)
        with open(rs2.outpath) as f:
            last_line = [line for line in f.read().splitlines() if line.startswith('status ')][-1]
        stopped_at = int(re.search(r'head=(\d+)', last_line).group(1))
        executed = max(rs2.accepted())
        self.check(code == 0, 'SIGTERM mid-sync: rs2 exited with status %s at block %d (the C++ head was %d)' % (code, stopped_at, target))
        self.check(executing < target and stopped_at < target,
                   'the SIGTERM came mid-sync (rs2 was executing block %d and stopped at block %d of %d)' % (executing, stopped_at, target))
        # Stopped in good order, a node finishes the run it is in and
        # stores where it got to: nothing it executed is lost.
        self.check(stopped_at == executed, 'rs2 stored the last block it executed before it stopped (head %d, executed %d)' % (stopped_at, executed))
        rs2.start()
        s = rs2.wait_head(self.head(a)['blockNum'], timeout=600)
        resumed = rs2.read_heads()
        self.check(len(resumed) == 2 and int(resumed[1]) == stopped_at,
                   'rs2 restarted from its stored head %s (not from genesis) and reached the C++ head %d' % (resumed[1:], s['head']['blockNum']))
        reexecuted = [n for n in rs2.accepted(rs2.log_text().split('==== start 1')[1]) if n <= stopped_at]
        self.check(not reexecuted, 'no block at or below the stored head was executed again after the restart')

        # Killed, the same node loses the run it was in: it starts again from
        # the head it last published, executes again what it had executed
        # past that, and ends where the producer is.
        rs2k = RustNode(self, scenario, 'rs2k', [a.socketpath]).start()
        rs2k.wait_accepted(mid, timeout=300)
        rs2k.stop(signal.SIGKILL)
        executed = rs2k.accepted()
        reached = max(executed)
        rs2k.start()
        s = rs2k.wait_head(self.head(a)['blockNum'], timeout=600)
        resumed = rs2k.read_heads()
        stored = int(resumed[1]) if len(resumed) == 2 else None
        self.check(stored is not None and stored <= reached,
                   'SIGKILL mid-sync: rs2k had executed up to block %d of %d; it restarted from a head it had published, block %s'
                   % (reached, target, stored))
        self.check(stored is not None and stored < target, 'the SIGKILL came mid-sync (the stored head is %s of %d)' % (stored, target))
        if stored is not None:
            again = rs2k.accepted(rs2k.log_text().split('==== start 1')[1])
            self.check(not [n for n in again if n <= stored], 'rs2k: no block at or below the stored head was executed again after the restart')
            lost = [n for n in executed if n > stored]
            # Where the kill falls is chance: a block is published right
            # after it is executed, so the kill often finds none in between.
            # That is no failure of the node, only a run in which the check
            # below had nothing to look at.
            if lost:
                self.note('the SIGKILL came inside a run (%d blocks executed and not yet published)' % len(lost))
            else:
                self.note('the SIGKILL found no block executed and not yet published: re-execution after a kill was not exercised in this run')
            self.check(all(n in again and again[n] == executed[n] for n in lost),
                       'rs2k: the %d blocks it had executed past its stored head were executed again, the same blocks' % len(lost))
        ids_a = self.cpp_ids(a)
        self.check(s['head']['id'].upper() == ids_a.get(s['head']['blockNum']),
                   'rs2k reached the C++ head %d with the id the C++ node logged' % s['head']['blockNum'])
        mine = rs2k.accepted()
        common = sorted(set(mine) & set(ids_a))
        differ = [n for n in common if mine[n] != ids_a[n]]
        self.check(len(common) > 0 and not differ,
                   'rs2k: %d block ids, before and after the kill, equal to the ids the C++ producer logged at the same heights%s'
                   % (len(common), '' if not differ else '; first difference at block %d' % differ[0]))
        # The state: the checksums of the blocks with a scheduled snapshot
        # are computed again after the restart and compared with the ones
        # the C++ producer signed (a mismatch is a consensus failure).
        st = rs2k.status()
        self.check(st is not None and st['lastRejected'] is None and st['peersDisconnectedForError'] == 0
                   and st['checksumsComputed'] > 0,
                   'rs2k after the kill: rejected no block and disconnected no peer; %s state checksums computed, %s signed checksums of the C++ producer verified, no mismatch'
                   % (st and st['checksumsComputed'], st and st['stateSignaturesVerified']))
        code = rs2k.stop(signal.SIGTERM)
        self.check(code == 0, 'rs2k stopped on SIGTERM with status %s' % code)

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
        self.tester_statedump(a.dir, dump_a)
        dump_b = os.path.join(out, 'b.statedump')
        self.tester_statedump(b.dir, dump_b)
        ok, rows, text = self.compare_dumps('C++ b against C++ a (reference)', dump_a, dump_b)
        self.note(text)
        for rs in (rs1, rs2):
            path = os.path.join(out, rs.name + '.statedump')
            line = rs.dump(path)
            self.note(line)
            ok, rows, text = self.compare_dumps('%s against the C++ producer' % rs.name, dump_a, path)
            self.check(ok, text)
            self.report.setdefault('rows', {})[rs.name] = rows
            # The same database read through the build's tester.
            try:
                path_tester = os.path.join(out, rs.name + '.by-tester.statedump')
                self.tester_statedump(rs.dir, path_tester)
                ok, rows, text = self.compare_dumps("%s's database read by the build's tester, against the C++ producer" % rs.name, dump_a, path_tester)
                self.check(ok, text)
            except Exception as e:
                self.note("the build's tester could not read %s's database: %s" % (rs.name, str(e)[:300]))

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
            self.tester_statedump(x.dir, dump_x)
            ok, rows, text = self.compare_dumps('the C++ node that got every block from rs3, against the C++ producer', dump_a, dump_x)
            self.check(ok, text)
            sent = len(re.findall(r'Sending message: block:', rs3.log_text()))
            self.note('rs3 sent %d block messages' % sent)
            self.report.setdefault('through', {})['blocks_sent_by_rs3'] = sent

        # ---- the C++ nodes are content ----
        for n in (a, b) + ((x,) if x else ()):
            lines = complaints_before_stop[n.hostname]
            p2p = [line for line in lines if '[p2p]' in line or '[peer ' in line or '[consensus]' in line]
            # rs2k was killed with its connection to the producer open: a
            # write of the producer to it can end in a broken pipe, which
            # the producer logs as a warning about that peer. One peer, and
            # only that.
            if n is a:
                of_the_kill = [line for line in p2p if re.search(r'\]: (Broken pipe|Connection reset by peer)\s*$', line)]
                if 0 < len(of_the_kill) <= 2:
                    self.note('a: %d warning(s) about the peer that was killed (rs2k): %s' % (len(of_the_kill), of_the_kill[0].strip()[-60:]))
                    p2p = [line for line in p2p if line not in of_the_kill]
            self.check(not p2p, 'C++ node %s logged nothing above info about a peer or consensus (%d lines above info in all)' % (n.hostname, len(lines)))
            for line in lines[:8]:
                self.note('%s: %s' % (n.hostname, line[:260]))

        self.save(scenario, cluster, [rs1, rs2] + ([rs3] if rs3 else []))

    # ---- Rust producers (plan T23 to T25) -----------------------------------

    def step(self, name, fn, required=False, fails=False):
        """As the capture's, and the name of the step is kept for the
        record of the pushes it makes."""
        self.current_step = name
        try:
            return super().step(name, fn, required=required, fails=fails)
        finally:
            self.current_step = None

    def record_pushes(self, node):
        super().record_pushes(node)
        inner = node.push_transaction

        def push(trx, keys=[], wait_for='block'):
            before = len(self.traces)
            started = time.time()
            try:
                return inner(trx, keys, wait_for)
            finally:
                for entry in self.traces[before:]:
                    entry['step'] = getattr(self, 'current_step', None)
                    entry['started'] = started
                    entry['answered'] = time.time()
        node.push_transaction = push

    def rs_producer(self, cluster, name, peers=(), extra=(), start=True, listen=(), producer=True, env=None):
        """A psinoder process that produces as `name`, driven through the
        C++ test harness's Node (programs/psinode/tests/psinode.py): the
        same command line as a C++ node (`-p name`, `--p2p`), its HTTP on
        the unix socket (and on `listen`). Its peers (`--peer`) are dialled
        by x-peers, and peers may dial it. producer=False: the same node
        without `-p`."""
        argv = []
        for peer in peers:
            argv += ['--peer', peer]
        argv += ['--reconnect-seconds', '1', '--artifacts', self.rs_artifacts] + list(extra)
        argv += os.environ.get('PSINODE_RS_EXTRA', '').split()
        node = psinode.Node(executable=self.psinoder, dir=os.path.join(cluster.dir, name), hostname=name,
                            producer=name if producer else None, listen=list(listen),
                            log_filter=cc.LOG_FILTER, log_format=LOG_FORMAT,
                            env=cc.admin_env(listen, dict({'PSINODE_RS_PREFIX': self.build}, **(env or {}))),
                            extra_args=argv, start=start,
                            started_producers=cluster.started_producers)
        cluster.nodes[name] = node
        # (set_producers asks the nodes of the cluster to prove their keys)
        node.cluster = cluster
        node.psibase = self.psibase
        node.is_rust = True
        self.record_pushes(node)
        return node

    def node_log(self, node):
        with open(node.logpath, errors='replace') as f:
            return f.read()

    def produced(self, node):
        """{blockNum: id} of every "Produced block" line of a node's log."""
        ids = {}
        for m in re.finditer(r'\]: Produced block[^0-9A-F\n]*([0-9A-F]{64})\s*$', self.node_log(node), re.M):
            ids.setdefault(int(m.group(1)[:8], 16), []).append(m.group(1))
        return ids

    def silent_connections(self, node):
        """The peer connections of a Rust node (from its log, per start of
        the process) that were open for 20 s or more and on which it
        received fewer than one message in 10 s: a connection that is open
        and carries nothing. (On a live chain every connection carries at
        least the blocks and the route updates.) Returns (connections
        looked at, [(start, peer id, seconds open, messages received)])."""
        looked, silent = 0, []
        segments, current = [], []
        for line in self.node_log(node).splitlines():
            if ']: Storage size ' in line and current:
                segments.append(current)
                current = []
            current.append(line)
        segments.append(current)
        for index, lines in enumerate(segments):
            opened, closed, received, last = {}, {}, {}, None
            for line in lines:
                m = re.match(r'\[(\S+)\] \[(?:info|debug)\] \[p2p\] \[peer (\d+)\][^:]*: (Connected|Disconnected|Received message)', line)
                t = parse_time(line[1:].split(']')[0]) if line.startswith('[') else None
                if t is not None:
                    last = t
                if not m:
                    continue
                peer = int(m.group(2))
                if m.group(3) == 'Connected':
                    opened[peer] = t
                elif m.group(3) == 'Disconnected':
                    closed[peer] = t
                else:
                    received[peer] = received.get(peer, 0) + 1
            for peer, t0 in opened.items():
                seconds = (closed.get(peer) or last or t0) - t0
                if seconds >= 20:
                    looked += 1
                    if received.get(peer, 0) < seconds / 10:
                        silent.append((index, peer, round(seconds), received.get(peer, 0)))
        return looked, silent

    def rs_complaints(self, node):
        return [line for line in self.node_log(node).splitlines()
                if re.search(r'\] \[(warning|error|critical)\]', line) and NOT_IMPLEMENTED not in line]

    def sigterm(self, node, name=None, timeout=30):
        """SIGTERM and wait; the seconds it took, and the exit status."""
        t = time.time()
        node.child.send_signal(signal.SIGTERM)
        try:
            node.child.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            node.child.kill()
            node.child.wait()
            return None, timeout
        took = time.time() - t
        self.stop_seconds.append((name or node.hostname, round(took, 2)))
        return node.child.returncode, took

    def scripted_activity(self, a, tag):
        """The capture's `single` scenario from the boot on, on node `a`.
        Returns the producer's key. Everything pushed through the harness
        is in self.traces with its step."""
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)
        self.workload(a)
        # (ONE KEY FOR THE ONE PRODUCER. A producer takes a key of its own
        # at most once a day (`takeKey`), and nothing else gives a seated
        # producer another key: the change from one key to a second that
        # this run made here is no longer in it.)
        if not self.args.no_conformance:
            self.failures(a, key1)
            self.conformance(a)
            # A transaction that never ends (plan T18, T23: setMaxCpuTime
            # in a producer): the node must answer and go on producing.
            self.loop_service(a)
            self.raw_action(a, 'loopercap', 'loopercap', 'run', name='fails: an endless loop', fails=True)
            self.step('blocks after the endless loop', lambda: self.wait_blocks(a, 3, timeout=30))
        self.workload(a, suffix='b')
        return key1

    def compare_pushes(self, rs_traces, cpp_traces, rs_keys, cpp_keys, out, sides=('the Rust producer', 'the C++ producer'), seq_count_is_pace=False):
        """Acceptance 2: the same steps pushed to the Rust producer and to
        a C++ producer (two chains booted the same way). For every step the
        last answer of each is compared: HTTP status, and the trace without
        the times of its actions and with each producer's own keys named
        alike. Earlier answers of a step are its retries (a push runs on
        the head state, which can be a block behind the push before it)."""
        import http_diff

        masked = {}
        sizes = []
        # Of every `endtransaction` masked, how many expired record rows its
        # transaction removed (0, 1 or 2), in the order the traces are read.
        removed_rows = []
        # Of the answer being read: what its Tokens actions returned as a
        # `Seq`, as it stood before the mask (8 of `mask`).
        seqs = []
        TOKENS_SEQ_ACTIONS = ('mint', 'burn', 'transfer', 'basetransfer', 'issuerevent')

        def seq_masked(seq):
            return ('<count in the second>' if seq_count_is_pace else seq[:8]) + '<block time>'

        def mask(node):
            """What in a trace is of the chain it ran on and not of the
            node that ran it (two chains booted at different times):
            1. the data of the root action (transact's processTransaction)
               and of r-transact's `exectrx`: the pushed transaction
               itself, with its tapos (expiration, reference block);
            2. what `transact::currentblock` returns: the block header;
            3. `verifysys`: its data has the transaction's id;
            4. `cpu-limit::getcputime` and the billing service's
               `endtransaction` that follows: the CPU time the node
               measured (subjective data). In `endTransaction(usage)`
               it is the record's first member, `cpuNs`; everything
               else of the record is compared but for 6. (The account
               and the stated proof gas are in `startTransaction`'s
               record, which is compared whole);
            5. `transact::kvNotify` for the status row (native database,
               a key of 3 bytes): the size of the row. From the block N
               that changes the producers until N is irreversible (N, N+1,
               N+2 for a sole producer) the row holds the pending
               consensus, and during block N+1 also N's header with its
               `newConsensus` (as `head`). Which pushes run in which of
               those blocks is timing (report: `status_row_sizes`); the
               rows themselves are objective state, which the C++
               followers of the Rust producer hold byte for byte.
            6. `vserver::endtransaction(usage)`: the SECOND figure of
               the record's `systemStored`, `objectiveRemoved`, and only when
               it is 0, 1 or 2 times the cost of a record row. A
               transaction that is not sequenced is recorded in a row
               of its own in Transact (key + value 35 bytes,
               `storage_cost` 51, doc/consensus/storage-billing.md),
               and before its row is written up to two rows whose
               expiration has passed are removed
               (gofractally/psibase#2512). So `system` is
               objectiveAdded = 51, the same for every such
               transaction, and objectiveRemoved = 0, 51 or 102 for
               the 0, 1 or 2 expired rows it removed. Which expired
               rows stand when a transaction is applied is the state
               and the block time of the chain it is applied on: two
               nodes that apply the same block agree on it. The two
               sides compared here are two chains, each producing its
               own blocks, and how many expired rows a transaction
               finds is the pace of the pushes before it (48 at once,
               all in a block or two, against one at a time, a block
               each): seen in run-pool as 0 for 47 of the 48 transfers
               on the one side and 51 for 44 of them on the other,
               with nothing else of the trace different and the same
               number of inner actions. Any other value of that figure is not masked,
               and the rest of the argument is compared: the first
               figure of `system` (it was masked while the record was
               a shared row per second and the figure its growth), and
               every figure of `storage`, which is what the
               transaction's own actions stored.
            7. what `events::savemerkle` returns (called by transact in
               every transaction): the root of the tree of merkle
               events of the BLOCK so far. It is 32 zero bytes in a
               block with no merkle event, and not zero after one: a
               checkpoint block (every 128th) begins with the leaf of
               its range's root, and any merkle event of an earlier
               transaction of the block counts too. So it depends on
               which block a pushed transaction landed in and what
               landed there before it, and the two chains here are not
               block for block in step (seen on noah: the same step in
               block 127 on one side and 128 on the other, with nothing
               else of the trace different). The root itself is in the
               status row, which the state comparison holds.
            8. the time in a `Seq` that a Tokens action returns (`mint`,
               `burn`, `transfer`, `baseTransfer`, `issuerEvent`): the
               number of the entry it wrote in the ledger's history. A
               `Seq` is 64 bits, and its high 32 are the time of the
               block in whole seconds (psibase/TokenNumbers.hpp), which
               is the chain's. The low 32 bits, the count within that
               second, are compared. The root action's return value is
               the list of what the transaction's actions returned, so
               the same eight bytes stand there and are masked there
               (`normal` below, after the walk).
               With `seq_count_is_pace` the count is masked too: it is
               how many entries the ledger's history got in that second
               before this one, so pushes that land in one second count
               0, 1, 2, ... and pushes a second apart each count 0
               (run-pool: 48 at once against one at a time).
            """
            action = node.get('action')
            if not isinstance(action, dict):
                return
            service, method = action.get('service'), action.get('method', '')
            if method == 'exectrx' or (service == 'transact' and action.get('sender') == '' and method in ('', 'processTransaction')):
                action['rawData'] = '<the transaction>'
                masked['the transaction'] = masked.get('the transaction', 0) + 1
            if (service, method) == ('transact', 'currentblock') and 'rawRetval' in node:
                node['rawRetval'] = '<the block header>'
                masked['currentblock'] = masked.get('currentblock', 0) + 1
            if method == 'verifysys' and isinstance(action.get('rawData'), str):
                action['rawData'] = action['rawData'][:8] + '<the transaction id>' + action['rawData'][72:]
                masked['verifysys'] = masked.get('verifysys', 0) + 1
            if (service, method) == ('cpu-limit', 'getcputime') and 'rawRetval' in node:
                node['rawRetval'] = '<cpu time>'
                masked['cpu time'] = masked.get('cpu time', 0) + 1
            if (service, method) == ('events', 'savemerkle') and 'rawRetval' in node:
                node['rawRetval'] = '<the events root of the block>'
                masked['savemerkle'] = masked.get('savemerkle', 0) + 1
            if service == 'tokens' and method in TOKENS_SEQ_ACTIONS and isinstance(node.get('rawRetval'), str) and len(node['rawRetval']) == 16:
                seqs.append(node['rawRetval'])
                node['rawRetval'] = seq_masked(node['rawRetval'])
                masked['tokens seq time'] = masked.get('tokens seq time', 0) + 1
            # endTransaction(usage), packed
            # (doc/consensus/vectors/billing-interface.json): the size of
            # the arguments' fixed part (4 bytes) and where the record
            # begins (4); then the record: the size of its fixed part
            # (4), the CPU time (8), what the system stored (four counts
            # of 8: objectiveAdded, objectiveRemoved, and the two of the
            # write-only database), where its two lists begin (4 each),
            # and the lists. 60 bytes with both lists empty. Only the
            # time is the node's. Shorter data is not masked, so a
            # change of the action shows here as a difference.
            if (service, method) == ('vserver', 'endtransaction') and isinstance(action.get('rawData'), str) and len(action['rawData']) >= 120:
                raw = action['rawData']
                try:
                    removed = int.from_bytes(bytes.fromhex(raw[56:72]), 'little')
                except ValueError:
                    removed = None
                rows = raw[56:72]
                if removed in EXPIRED_RECORD_ROWS_REMOVED:
                    removed_rows.append(removed // RECORD_ROW_COST)
                    rows = '<expired record rows removed>'
                    masked['endtransaction expired rows removed'] = masked.get('endtransaction expired rows removed', 0) + 1
                action['rawData'] = raw[:24] + '<cpu time>' + raw[40:56] + rows + raw[72:]
                masked['endtransaction time'] = masked.get('endtransaction time', 0) + 1
            if method == 'kvnotify' and isinstance(action.get('rawData'), str) and action['rawData'][18:34] == '0200000003000000':
                sizes.append(int.from_bytes(bytes.fromhex(action['rawData'][-8:]), 'little'))
                action['rawData'] = action['rawData'][:-16] + '<size of the status row>'
                masked['status row size'] = masked.get('status row size', 0) + 1

        def walk(value):
            if isinstance(value, dict):
                mask(value)
                for v in value.values():
                    walk(v)
            elif isinstance(value, list):
                for v in value:
                    walk(v)

        def normal(entry, keys):
            body = entry.get('trace')
            if body is not None:
                body = http_diff.without_times(body)
                del seqs[:]
                walk(body)
                # 8 of `mask`: the root action returns the list of what
                # the actions returned.
                for root in body.get('actionTraces') or []:
                    if isinstance(root, dict) and isinstance(root.get('rawRetval'), str):
                        for seq in seqs:
                            root['rawRetval'] = root['rawRetval'].replace(seq, seq_masked(seq))
            text = json.dumps(body, sort_keys=True) if body is not None else 'TEXT ' + entry.get('text', '')
            # A refusal names its transaction. A transaction that holds a
            # producer's own key (a claim) is not the same transaction on
            # the two chains, so its id is not compared.
            text = re.sub(r'("trxId"\s*:\s*")[0-9a-fA-F]+(")', r'\1<id>\2', text)
            for i, key in enumerate(keys):
                text = re.sub(re.escape(key['rawData']), '<key %d>' % (i + 1), text, flags=re.I)
            return entry['status'], text

        def by_step(traces):
            steps = {}
            order = []
            for entry in traces:
                name = entry.get('step')
                if name not in steps:
                    order.append(name)
                steps.setdefault(name, []).append(entry)
            return steps, order
        with open(os.path.join(out, 'pushes.json'), 'w') as f:
            json.dump({'rust': rs_traces, 'cpp': cpp_traces, 'rust_keys': rs_keys, 'cpp_keys': cpp_keys}, f)
        rs_steps, rs_order = by_step(rs_traces)
        cpp_steps, cpp_order = by_step(cpp_traces)
        if rs_order != cpp_order:
            self.note('steps only on the Rust side: %s; only on the C++ side: %s'
                      % ([n for n in rs_order if n not in cpp_steps][:6], [n for n in cpp_order if n not in rs_steps][:6]))
        self.check(rs_order == cpp_order, 'the same %d steps pushed transactions to %s and to %s, in the same order' % (len(rs_order), sides[0], sides[1]))
        equal, different, retries = 0, [], []
        lines = []
        row_sizes = {'rust': [], 'cpp': []}
        rows_removed = {'rust': [], 'cpp': []}

        def run_lengths(values):
            out = []
            for v in values:
                if out and out[-1][0] == v:
                    out[-1][1] += 1
                else:
                    out.append([v, 1])
            return out
        for name in rs_order:
            if name not in cpp_steps:
                continue
            r, c = rs_steps[name], cpp_steps[name]
            del sizes[:]
            del removed_rows[:]
            nr = normal(r[-1], rs_keys)
            row_sizes['rust'] += sizes
            rows_removed['rust'] += removed_rows
            del sizes[:]
            del removed_rows[:]
            nc = normal(c[-1], cpp_keys)
            row_sizes['cpp'] += sizes
            rows_removed['cpp'] += removed_rows
            if nr == nc:
                equal += 1
            else:
                different.append(name)
                lines.append('DIFFERENT: %s\n  Rust: %s %s\n  C++:  %s %s' % (name, nr[0], nr[1][:3000], nc[0], nc[1][:3000]))
            if len(r) != len(c):
                retries.append((name, len(r), len(c)))
        failing = sum(1 for name in rs_order if rs_steps[name][-1].get('trace') is None or rs_steps[name][-1]['trace'].get('error'))
        with open(os.path.join(out, 'push-diff.txt'), 'w') as f:
            f.write('%d steps, %d equal, %d different; %d of them end in a refused or failed transaction\n' % (len(rs_order), equal, len(different), failing))
            f.write('steps with a different number of attempts (retries): %s\n' % retries)
            f.write('\n'.join(lines) + '\n')
        self.check(not different and equal > 0,
                   'the last answer of each of %d steps is the same from %s and from %s (status and trace; %d of them refused or failed transactions)%s'
                   % (equal + len(different), sides[0], sides[1], failing, '' if not different else '; different: %s' % different[:6]))
        if retries:
            self.note('steps that were retried a different number of times (timing): %s' % retries[:8])
        # The status row's size as the pushes saw it, in push order, as
        # (size, how many pushes in a row).
        rl = {k: run_lengths(v) for k, v in row_sizes.items()}
        self.note('the size of the status row as the pushes saw it, as (size, pushes in a row): Rust %s, C++ %s' % (rl['rust'], rl['cpp']))
        self.report['status_row_sizes'] = rl
        # The expired record rows the compared transactions removed, as
        # (rows, how many transactions in a row), in push order.
        rr = {k: run_lengths(v) for k, v in rows_removed.items()}
        self.note('expired record rows removed by the compared transactions, as (rows, transactions in a row): %s %s, %s %s'
                  % (sides[0], rr['rust'], sides[1], rr['cpp']))
        self.report['expired_record_rows_removed'] = rr
        self.note('masked in the traces as the chain\'s and not the node\'s (both sides together): %s' % masked)
        self.report['pushes'] = {'steps': len(rs_order), 'equal': equal, 'different': different, 'failing': failing, 'retries': retries,
                                 'masked': masked}

    def packing(self, what, node, snapshot_path, traces):
        """Where the pushed transactions are in a producer's chain.

        `snapshot_path`: `psibase create-snapshot --blocks` of the
        producer's directory (the block log is database 3). For every
        transaction pushed through the harness: the block that holds its
        bytes, if any. Checked: a transaction whose answer has no error is
        in exactly one block, one that was refused or failed is in none;
        the transactions are in the chain in the order they were pushed;
        and each is in the block that was open while the node answered it
        (block N is open from the log line "Produced block" of N-1 to that
        of N): which block a transaction is in follows from when it was
        pushed and from nothing else."""
        import psibase
        import psio
        blocks = sorted((int.from_bytes(key, 'big'), value) for db, key, value in read_dump(snapshot_path) if db == 3)
        finished = {}
        for m in re.finditer(r'^\[(\S+)\][^\n]*\]: Produced block[^0-9A-F\n]*([0-9A-F]{64})\s*$', self.node_log(node), re.M):
            finished[int(m.group(2)[:8], 16)] = parse_time(m.group(1))
        placed, missing, extra, out_of_order, off_time = [], [], [], [], []
        last = (0, 0)
        per_block = {}
        for entry in traces:
            signed = psio.from_pssz(psibase.SignedTransaction, bytes.fromhex(entry['packed']))
            body = bytes(signed.transaction)
            found = [(num, value.find(body)) for num, value in blocks if body in value]
            applied = entry.get('trace') is not None and entry['trace'].get('error') is None
            if applied and len(found) != 1:
                missing.append((entry.get('step'), len(found)))
                continue
            if not applied:
                if found:
                    extra.append((entry.get('step'), found[0][0]))
                continue
            num, offset = found[0]
            placed.append(num)
            per_block[num] = per_block.get(num, 0) + 1
            if (num, offset) < last:
                out_of_order.append(entry.get('step'))
            last = (num, offset)
            opened, closed = finished.get(num - 1), finished.get(num)
            if opened is not None and closed is not None and not (opened - 0.3 <= entry['answered'] and entry['started'] <= closed + 0.3):
                off_time.append((entry.get('step'), num, round(entry['started'] - opened, 2), round(entry['answered'] - closed, 2)))
        self.check(not missing and not extra,
                   '%s: each of %d pushed transactions that were applied is in exactly one block, none of the %d refused or failed ones is in a block%s'
                   % (what, len(placed), len(traces) - len(placed) - len(missing), '' if not (missing or extra) else ' (missing %s, extra %s)' % (missing[:4], extra[:4])))
        self.check(not out_of_order, '%s: the transactions are in the chain in the order they were pushed%s'
                   % (what, '' if not out_of_order else ' (not: %s)' % out_of_order[:4]))
        self.check(not off_time, '%s: every transaction is in the block that was open while the node answered the push (%d transactions in %d blocks, at most %d in one)%s'
                   % (what, len(placed), len(per_block), max(per_block.values()) if per_block else 0, '' if not off_time else ' (not: %s)' % off_time[:4]))
        return {'applied': len(placed), 'blocks': len(per_block), 'most_in_one_block': max(per_block.values()) if per_block else 0,
                'histogram': sorted(((k, list(per_block.values()).count(k)) for k in set(per_block.values())))}

    # ---- phase: produce (plan T23) -------------------------------------------

    def produce_phase(self):
        """A chain booted and produced by a Rust node.

        C++ node b (empty) is dialled by the Rust producer a before the
        boot and follows from genesis; C++ node x (empty) is started late
        and syncs the whole chain from a. The capture's `single` activity
        runs on a (through its HTTP: `psibase boot`, push_transaction, the
        key endpoint, the psibase command line). a is killed with SIGKILL
        twice mid-production and restarted. The same activity then runs on
        a C++ producer of a second chain, and the answers are compared. At
        the end every node stops at one block and the states are compared."""
        scenario = 'produce'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        sys.path.insert(0, os.path.join(NODE, 'psinode-http', 'live'))
        cluster = self.cluster(scenario)
        b = self.cpp_node(cluster)                  # '1': follows from genesis
        x = self.cpp_node(cluster, start=False)     # '2': syncs the whole chain later
        a = self.rs_producer(cluster, 'a', peers=[b.socketpath, x.socketpath])
        self.say('produce: the Rust producer boots the chain')
        key1 = self.scripted_activity(a, 'rs')
        rs_traces, self.traces = self.traces, []
        rs_steps_done, self.steps = self.steps, []
        failed_steps = [st for st in rs_steps_done if not st['ok']]
        self.check(not failed_steps, 'the activity on the Rust producer ran (%d steps, %d failed)' % (len(rs_steps_done), len(failed_steps)))
        for st in failed_steps[:8]:
            self.note('failed step: %s: %s' % (st['step'], st.get('error', '')[:300]))
        self.report['steps_rs'] = rs_steps_done
        self.check(self.head(b) is not None and self.head(b)['blockNum'] >= self.head(a)['blockNum'] - 2,
                   'C++ node b follows the Rust producer (b at %s, a at %s)' % (self.head(b) and self.head(b)['blockNum'], self.head(a)['blockNum']))

        # ---- the psibase command line against the Rust producer ----
        source = os.path.join(self.build, 'share', 'psibase', 'packages')

        def cli(what, argv, **kw):
            def run():
                r = a.run_psibase(argv, check=False, capture_output=True, text=True, **kw)
                if r.returncode != 0:
                    raise Exception('exit %d: %s' % (r.returncode, (r.stdout + r.stderr)[-400:]))
                return r
            ok = self.step(what, run) is not None
            self.check(ok, 'psibase command line against the Rust producer: %s' % what)
        cli('create an account', ['create'] + a.node_args() + ['-i', 'frankcli'])
        cli('install a package (Nop or the next that is not installed)',
            ['install', '-y'] + a.node_args() + ['--package-source=' + source, 'Kvtests'])
        actions = os.path.join(self.work, scenario, 'transfer.json')
        with open(actions, 'w') as f:
            json.dump([{'sender': 'alice', 'service': cc.SERVICE, 'method': 'transfer',
                        'data': cc.transfer_args('alice', 'bob', 1, 4242, 'psibase push')}], f)
        cli('push a token transfer (an action file)', ['push'] + a.node_args() + [actions])
        cli('list the installed packages', ['list'] + a.node_args())
        self.step('a token transfer after the command line', lambda: a.push_action(
            'alice', cc.SERVICE, 'transfer', cc.transfer_args('alice', 'bob', 1, 4243, 'after the cli')))
        self.traces = []

        # ---- kill -9 mid-production, twice ----
        import random
        rng = random.Random(self.args.seed or int(time.time()))
        kills = []
        for i in range(2):
            self.transfers(a, 2, 'before kill %d' % i)
            head_before = self.head(a)['blockNum']
            produced_before = self.produced(a)
            time.sleep(rng.uniform(0.0, 1.0))
            killed_at = time.time()
            a.child.kill()
            a.child.wait()
            a.session.close()
            log_len = len(self.node_log(a))
            t = time.time()
            a.start()
            restarted = time.time() - t
            text = self.node_log(a)[log_len:]
            m = re.search(r'\]: Read head block ([0-9A-F]{64})\s*$', text, re.M)
            read_head = int(m.group(1)[:8], 16) if m else None
            last_produced = max(produced_before)
            self.step('blocks after kill %d' % i, lambda: self.wait_blocks(a, 3, timeout=60))
            kills.append({'at': killed_at, 'head_reported': head_before, 'last_produced': last_produced, 'read_head': read_head,
                          'recovering': 'recovering' in text, 'restart_seconds': round(restarted, 1)})
            self.check(read_head is not None and read_head >= head_before,
                       'SIGKILL %d mid-production: the restart read head %s (last head reported over HTTP %d, last block it logged as produced %d), %s, and it produces again'
                       % (i, read_head, head_before, last_produced, 'recovered its store' if 'recovering' in text else 'no recovery was needed'))
            self.check(read_head is not None and read_head >= last_produced,
                       'SIGKILL %d: no block it had produced (and so could have sent) is missing from its store after the restart (stored head %s, last produced %d)' % (i, read_head, last_produced))
        self.report['kills'] = kills
        self.traces = []
        self.steps = []

        # ---- a C++ node syncs the whole chain from the Rust producer ----
        self.say('produce: C++ node x starts empty; its only peer is the Rust producer')
        x.start()
        # The producer has x as `--peer`, and x-peers has been trying since
        # the producer started: its next try is up to 30 s away (60 s,
        # ... after more failures). Told to connect now. (Until the Rust
        # node's peers were x-peers' its own connector tried every second;
        # the check below of x's first verified checkpoint assumes x is
        # connected within a few blocks of its start.)
        self.step('the producer is told to connect to x', lambda: a.connect(x))
        t0 = time.time()
        want = self.head(a)['blockNum']
        try:
            self.wait_head(x, want, timeout=600)
            self.check(True, 'C++ node x synced %d blocks from genesis from the Rust producer in %.0f s' % (want - 1, time.time() - t0))
        except Exception as e:
            self.check(False, 'C++ node x synced from genesis from the Rust producer: %s' % str(e)[:200])
        self.say('produce: %d s of transfers' % self.args.follow_seconds)
        self.follow(a, self.args.follow_seconds)
        follow_failed = [st for st in self.steps if not st['ok']]
        self.check(not follow_failed, '%d transfers while both C++ nodes follow, %d failed' % (len(self.steps), len(follow_failed)))
        self.steps = []
        self.traces = []

        # ---- the end: one block for everybody ----
        self.step('setSnapTime off',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}), required=True)
        self.step('blocks', lambda: self.wait_blocks(a, 5), required=True)
        for n in (b, x):
            try:
                self.wait_head(n, self.head(a)['blockNum'], timeout=120)
            except Exception as e:
                self.note('%s catching up: %s' % (n.hostname, str(e)[:200]))
        complaints = {n.hostname: self.cpp_complaints(n) for n in (b, x)}
        code, took = self.sigterm(a)
        a.session.close()
        self.check(code == 0 and took < 5, 'SIGTERM mid-production: the Rust producer exited with status %s in %.2f s' % (code, took))
        produced = self.produced(a)
        final = max(produced)
        twice = [n for n, ids in produced.items() if len(set(ids)) > 1]
        self.check(not twice, 'the Rust producer never produced two different blocks at one height over %d blocks and 3 starts%s'
                   % (len(produced), '' if not twice else ' (heights %s)' % twice[:5]))
        for n in (b, x):
            self.stable_head(lambda n=n: self.head(n), seconds=3, timeout=40)
        heads = {n.hostname: self.head(n) for n in (b, x)}
        for n in (b, x):
            n.shutdown()
        for child in self.children:
            self.stop(child)
        ids_a = {n: ids[-1] for n, ids in produced.items()}
        rs_log = self.node_log(a)
        for n in (b, x):
            ids = self.cpp_ids(n)
            common = sorted(set(ids) & set(ids_a))
            differ = [h for h in common if ids[h] != ids_a[h]]
            self.check(heads[n.hostname] is not None and heads[n.hostname]['blockNum'] == final and len(common) > 0 and not differ,
                       'C++ node %s accepted %d blocks with the ids the Rust producer logged (blocks %d..%d) and ended on its last block %d%s'
                       % (n.hostname, len(common), common[0] if common else 0, common[-1] if common else 0, final,
                          '' if not differ else '; first difference at block %d' % differ[0]))
            log = self.cpp_log(n)
            rejected = [line for line in log.splitlines() if re.search(r'\] \[(warning|error|critical|fatal)\]', line)
                        and ('[block]' in line or 'does not match' in line or 'Consensus failure' in line)]
            self.check(not rejected, 'C++ node %s rejected no block (%d such lines)' % (n.hostname, len(rejected)))
            for line in rejected[:5]:
                self.note('%s: %s' % (n.hostname, line[:300]))
            # A signed checksum is broadcast once, when its block becomes
            # irreversible: a node that syncs later (x) computes the
            # checksums of the old blocks and has no signature to compare
            # them with (C++ producers do the same). So: every checksum of
            # a block that was produced while the node was connected.
            calculated = set(int(i[:8], 16) for i in re.findall(r'Calculating state checksum ([0-9A-F]{64})', log))
            verified_ids = set(int(i[:8], 16) for i in re.findall(r'Verified state checksum ([0-9A-F]{64})', log))
            # For x: from the first checkpoint it verified on (it was
            # connected by then), which must be within a few blocks of its
            # start.
            if n is b:
                since = 0
            else:
                since = min(verified_ids) if verified_ids else 0
                self.check(verified_ids and since <= want + 8,
                           'C++ node %s verified its first signed checkpoint at block %s (it was started when the producer was at %d)' % (n.hostname, since, want))
            unverified = sorted(h for h in calculated - verified_ids if h >= since)
            # A producer that is killed after it stored its signature of a
            # checkpoint and before the message left never sends it: after
            # the restart the signature is in its row already, and only a
            # new signature is broadcast (ForkDb.hpp:1818-1839, the same in
            # the C++). Told apart from a defect by the producer's own log:
            # it verified the checkpoint before the kill and has no
            # "Sending message: state checksum" for it.
            # The same goes for the first block it produces after the
            # restart: it produces at once and signs that block's
            # checkpoint when it is irreversible, which can be before the
            # C++ node has connected to it again (seen: signed 1 ms before
            # the connection), and a signature is broadcast once, to
            # whoever is connected then. So: the block of the kill and the
            # one after it, and only where the producer's log has no
            # sending of that signature at all.
            lost = [h for h in unverified
                    if any(k['last_produced'] <= h + 1 <= k['read_head'] + 2 for k in kills)
                    and not re.search(r'Sending message: state checksum: id=%08X' % h, rs_log)]
            if lost:
                self.note('checkpoint of block %s: signed and stored by the producer, which was killed before it sent the signature (never sent, as in the C++)' % lost)
            unverified = [h for h in unverified if h not in lost]
            verified, computed = len(verified_ids), len(calculated)
            failures = len(re.findall(r'Consensus failure', log))
            self.check(verified > 0 and not unverified and failures == 0,
                       'C++ node %s computed %d state checksums and verified %d against the one the Rust producer signed: every one of a block from %d on%s; 0 consensus failures'
                       % (n.hostname, computed, verified, max(since, min(calculated) if calculated else 0),
                          '' if not unverified else ' EXCEPT %s' % unverified[:6]))
            self.report.setdefault('checksums', {})[n.hostname] = {'computed': computed, 'verified': verified}
            p2p = [line for line in complaints[n.hostname] if '[p2p]' in line or '[peer ' in line or '[consensus]' in line or '[block]' in line or '[chain]' in line]
            # The producer was killed with SIGKILL: a C++ node that was
            # writing to it at that moment says so.
            def at_a_kill(line):
                m = re.match(r'\[(\S+)\]', line)
                t = parse_time(m.group(1)) if m else None
                return (t is not None and re.search(r'Broken pipe|Connection reset|End of file', line)
                        and any(abs(t - k['at']) < 3 for k in kills))
            lost_link = [line for line in p2p if at_a_kill(line)]
            p2p = [line for line in p2p if line not in lost_link]
            self.check(not p2p, 'C++ node %s logged nothing above info about a peer, a block or consensus (%d lines above info in all%s)'
                       % (n.hostname, len(complaints[n.hostname]),
                          '' if not lost_link else '; %d of them the connection that broke when the producer was killed: %s' % (len(lost_link), lost_link[0][-40:])))
            for line in complaints[n.hostname][:6]:
                self.note('%s: %s' % (n.hostname, line[:260]))
        self.report['rs_producer'] = {
            'produced': len(produced), 'final': final,
            'checksums_signed': len(re.findall(r'Calculating state checksum', rs_log)),
            'complaints': self.rs_complaints(a)[:20]}
        self.note('the Rust producer: %d blocks produced, %d state checksums computed and signed; lines above info: %d'
                  % (len(produced), self.report['rs_producer']['checksums_signed'], len(self.rs_complaints(a))))
        for line in self.rs_complaints(a)[:8]:
            self.note('a: ' + line[:260])

        # ---- state, row for row ----
        dump_a = os.path.join(out, 'a.statedump')
        self.note(self.rs_dump_dir(a.dir, dump_a))
        dump_a_tester = os.path.join(out, 'a.by-tester.statedump')
        self.tester_statedump(a.dir, dump_a_tester)
        ok, rows, text = self.compare_dumps("the Rust producer's database read by the build's tester, against its own dump", dump_a_tester, dump_a)
        self.check(ok, text)
        for n in (b, x):
            path = os.path.join(out, n.hostname + '.statedump')
            self.tester_statedump(n.dir, path)
            ok, rows, text = self.compare_dumps('the Rust producer against C++ node %s' % n.hostname, path, dump_a)
            self.check(ok, text)
            self.report.setdefault('rows', {})[n.hostname] = rows
        import hashlib
        digests = {}
        for name, directory in (('a', a.dir), ('1', b.dir), ('2', x.dir)):
            path = os.path.join(out, name + '.snapshot')
            try:
                self.create_snapshot(b, directory, path)
                with open(path, 'rb') as f:
                    data = f.read()
                digests[name] = (len(data), hashlib.sha256(data).hexdigest())
                os.remove(path)
            except Exception as e:
                digests[name] = 'failed: %s' % str(e)[-300:]
        self.report['create_snapshot'] = {k: (v if isinstance(v, str) else list(v)) for k, v in digests.items()}
        for name in ('1', '2'):
            self.check(isinstance(digests['a'], tuple) and digests[name] == digests['a'],
                       "`psibase create-snapshot` of C++ node %s's directory is byte-identical to that of the Rust producer's (%s)"
                       % (name, digests['a'] if isinstance(digests['a'], str) else '%d bytes, sha256 %s...' % (digests['a'][0], digests['a'][1][:16])))

        # ---- the chain replays: psinode-replay from genesis ----
        replay = os.path.join(self.tools, 'psinode-replay')
        if os.path.exists(replay):
            snap = os.path.join(out, 'a.blocks.snapshot')
            try:
                self.create_snapshot(b, a.dir, snap, blocks=True)
                r = subprocess.run([replay, '--quiet', '--artifacts', self.rs_artifacts, snap, dump_a_tester],
                                   capture_output=True, text=True, timeout=900)
                tail = (r.stdout + r.stderr).strip().splitlines()[-3:]
                self.check(r.returncode == 0, 'psinode-replay executed the chain the Rust node produced from genesis (its snapshot with the block log, %d blocks) and found block ids, signed checksums and state equal: %s'
                           % (final - 1, ' | '.join(tail)[:300]))
                self.report['packing_rust'] = self.packing('the Rust producer', a, snap, rs_traces)
                os.remove(snap)
            except Exception as e:
                self.check(False, 'psinode-replay of the chain the Rust node produced: %s' % str(e)[:300])
        else:
            self.note('%s is not built: the chain was not replayed with it' % replay)
        self.save(scenario, cluster, [])
        shutil.copyfile(a.logpath, os.path.join(out, 'logs', 'node-a.log'))

        # ---- the same activity on a C++ producer of a second chain ----
        self.say('produce: the same activity on a C++ producer (a second chain)')
        self.traces = []
        self.steps = []
        ref = self.cluster(scenario + '-ref')
        ca = self.cpp_node(ref, 'a')
        ckey1 = self.scripted_activity(ca, 'cpp')
        cpp_traces, self.traces = self.traces, []
        cpp_failed = [st for st in self.steps if not st['ok']]
        self.note('the activity on the C++ producer: %d steps, %d failed' % (len(self.steps), len(cpp_failed)))
        rs_failed_names = sorted(st['step'] for st in failed_steps)
        self.check(sorted(st['step'] for st in cpp_failed) == rs_failed_names,
                   'the same steps failed on both producers (%s)' % (rs_failed_names or 'none'))
        self.steps = []
        # (A snapshot with the block log ends at the newest signed
        # checkpoint: let the last transfers get behind one.)
        self.wait_blocks(ca, 5)
        ca.shutdown()
        self.compare_pushes(rs_traces, cpp_traces, [key1], [ckey1], out)
        try:
            snap = os.path.join(out, 'ref.blocks.snapshot')
            self.create_snapshot(ca, ca.dir, snap, blocks=True)
            self.report['packing_cpp'] = self.packing('the C++ producer', ca, snap, cpp_traces)
            os.remove(snap)
            self.note('transactions per block (count of blocks by number of pushed transactions in them): Rust %s, C++ %s'
                      % (self.report.get('packing_rust', {}).get('histogram'), self.report['packing_cpp']['histogram']))
        except Exception as e:
            self.check(False, 'where the transactions are in the C++ producer\'s chain: %s' % str(e)[:300])
        self.save(scenario + '-ref', ref, [])
        with open(os.path.join(out, 'report.json'), 'w') as f:
            json.dump({'checks': self.checks, 'report': self.report}, f, indent=1, sort_keys=True, default=str)

    # ---- phase: run-pool (the run queue's workers) ----------------------------

    def run_pool_phase(self):
        """The run queue's workers (`psinode-http`, `run_pool.rs`): the
        action of a posted speculative or verify run executes on one of
        `service-threads` worker threads, and its continuation with it.
        Which thread serves what (gofractally/psibase#2277): the thread
        that executes blocks nothing of HTTP; push requests the threads
        that own their connections, more than one of them; a request a
        service keeps (a push that waits for its block) is answered on its thread by a message from the run
        that has the answer. A TLS listener beside the unix socket.

        Chain 1, a Rust producer with service-threads = 4, which is 2
        workers (the most the run queue has): transfers pushed all at
        once (their runs overlap on different workers); rounds of them
        while blocks are produced (results arrive after the head moved); an
        endless loop pushed as a transaction (cut off on a worker at its
        limit while the node goes on producing and answers other pushes,
        its result delivered after the head moved);
        SIGTERM with a run in flight, and a restart. Chain 2, a Rust
        producer with 1 worker, booted the same way: the same transfers one
        at a time. The answers of the two are compared, and on each chain
        every applied transfer is in exactly one block. On chain 2 also
        (PSINODE_RS_RUN_FAULT, a node built with `crash-points`): the
        worker cannot start a run while rows wait behind it (all run); a
        run panics on the worker (the node says so and stops)."""
        import threading
        import psibase
        scenario = 'run-pool'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        sys.path.insert(0, os.path.join(NODE, 'psinode-http', 'live'))
        count = 48

        def pool(node):
            return unix_get(node.socketpath, '/native/admin/rs/threads')['runPool']

        def total(p, field):
            return sum(w[field] for w in p['workers'])

        def transfer(node, i, tag):
            """(step, packed): a transfer between alice and bob with a memo of its own."""
            sender, receiver = ('alice', 'bob') if i % 2 == 0 else ('bob', 'alice')
            trx = psibase.Transaction(node.get_tapos(), [psibase.Action(
                sender, cc.SERVICE, 'transfer', cc.transfer_args(sender, receiver, 1, 100 + i, 'pool %s %d' % (tag, i)))], [])
            return 'transfer %d' % i, node.pack_signed_transaction(trx, [])

        def push(node, step, packed, into, timeout=60):
            """One push on a connection of its own; the entry is what
            `record_pushes` keeps."""
            entry = {'node': node.hostname, 'step': step, 'packed': packed.hex(), 'started': time.time()}
            try:
                status, _, body = http_request(node.socketpath, 'POST', '/push_transaction?wait_for=block',
                                               host='transact.psibase.localhost', body=packed,
                                               content_type='application/octet-stream', timeout=timeout)
                entry['status'] = status
                try:
                    cc.record_reply(entry, json.loads(body))
                except Exception:
                    entry['text'] = body[:4000].decode(errors='replace')
            except Exception as e:
                entry['status'] = None
                entry['text'] = 'no answer: %r' % (e,)
            entry['answered'] = time.time()
            into.append(entry)
            return entry

        def applied(entry):
            return entry.get('outcome') == 'ok' and entry.get('block') is not None

        def at_once(node, batch):
            entries = []
            threads = [threading.Thread(target=push, args=(node, step, packed, entries)) for step, packed in batch]
            for t in threads:
                t.start()
            for t in threads:
                t.join(120)
            return sorted(entries, key=lambda e: int(e['step'].split()[-1]))

        def certificate(directory):
            """A self-signed certificate for the node's names, and its key."""
            import datetime
            import ipaddress
            from cryptography import x509
            from cryptography.x509.oid import NameOID
            from cryptography.hazmat.primitives import hashes, serialization
            from cryptography.hazmat.primitives.asymmetric import ec
            key = ec.generate_private_key(ec.SECP256R1())
            subject = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, 'psibase.localhost')])
            now = datetime.datetime.now(datetime.timezone.utc)
            cert = (x509.CertificateBuilder().subject_name(subject).issuer_name(subject).public_key(key.public_key())
                    .serial_number(x509.random_serial_number())
                    .not_valid_before(now - datetime.timedelta(days=1)).not_valid_after(now + datetime.timedelta(days=3))
                    .add_extension(x509.SubjectAlternativeName([x509.DNSName('psibase.localhost'), x509.DNSName('*.psibase.localhost'),
                                                                x509.IPAddress(ipaddress.ip_address('127.0.0.1'))]), critical=False)
                    .sign(key, hashes.SHA256()))
            os.makedirs(directory, exist_ok=True)
            paths = os.path.join(directory, 'tls-cert.pem'), os.path.join(directory, 'tls-key.pem')
            with open(paths[0], 'wb') as out_:
                out_.write(cert.public_bytes(serialization.Encoding.PEM))
            with open(paths[1], 'wb') as out_:
                out_.write(key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
                                             serialization.NoEncryption()))
            return paths

        def tls_request(port, method, target, host, body=None, content_type=None, timeout=15):
            """`http_request` on a TLS connection of its own to 127.0.0.1:port."""
            import ssl
            context = ssl.create_default_context()
            context.check_hostname = False
            context.verify_mode = ssl.CERT_NONE
            s = context.wrap_socket(socket.create_connection(('127.0.0.1', port), timeout=timeout), server_hostname=host)
            try:
                head = '%s %s HTTP/1.1\r\nHost: %s\r\nConnection: close\r\n' % (method, target, host)
                if content_type is not None:
                    head += 'Content-Type: %s\r\n' % content_type
                if body is not None:
                    head += 'Content-Length: %d\r\n' % len(body)
                s.sendall(head.encode() + b'\r\n' + (body or b''))
                data = b''
                while True:
                    chunk = s.recv(65536)
                    if not chunk:
                        break
                    data += chunk
            finally:
                s.close()
            head, _, rest = data.partition(b'\r\n\r\n')
            lines = head.decode('latin-1').split('\r\n')
            status = int(lines[0].split(' ')[1]) if lines and len(lines[0].split(' ')) > 1 else 0
            headers = {}
            for line in lines[1:]:
                field, _, value = line.partition(':')
                headers[field.strip().lower()] = value.strip()
            return status, headers, rest

        def start(name, workers, tls_port=None):
            cluster = self.cluster(name)
            extra, listen = ['--service-threads', str(workers)], []
            if tls_port is not None:
                cert, key = certificate(cluster.dir)
                extra += ['--tls-cert', cert, '--tls-key', key]
                listen = ['https://127.0.0.1:%d' % tls_port]
            node = self.rs_producer(cluster, 'a', extra=extra, listen=listen)
            self.step('boot %s' % self.args.packages, lambda: node.boot(packages=self.args.packages), required=True)
            self.step('root uses auth-any',
                      lambda: node.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
            # A key and checkpoints, so that the block log can be read at
            # the end (`create-snapshot` ends at a signed checkpoint).
            key = self.new_key(node)
            self.step('producer a gets a key (cft)',
                      lambda: node.set_producers([{'name': 'a', 'auth': key}], algorithm='cft'), required=True)
            self.step('setSnapTime 1',
                      lambda: node.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)
            self.wait_blocks(node, 3)
            # One transfer each way first (TestUsers gave both accounts
            # token 1), so that every transfer compared below does the
            # same whichever of them is applied first: pushed at once,
            # they are applied in the order their runs finish.
            for sender, receiver in (('alice', 'bob'), ('bob', 'alice')):
                self.step('first transfer %s to %s' % (sender, receiver),
                          lambda sender=sender, receiver=receiver: node.push_action(
                              sender, cc.SERVICE, 'transfer',
                              cc.transfer_args(sender, receiver, 1, 10000, 'first')), required=True)
                self.wait_blocks(node, 2)
            return cluster, node

        def stop(node):
            """Lets the last transfers get behind a signed checkpoint,
            then SIGTERM."""
            self.wait_blocks(node, 5)
            code, took = self.sigterm(node)
            node.session.close()
            return code, took

        def in_blocks(what, node, entries):
            """Every applied transfer is in exactly one block of the
            stopped node's chain, and no other is in any."""
            import psio
            snap = os.path.join(out, node.hostname + '-%s.blocks.snapshot' % what.split()[0])
            try:
                self.create_snapshot(node, node.dir, snap, blocks=True)
                blocks = [value for db, key, value in read_dump(snap) if db == 3]
                os.remove(snap)
            except Exception as e:
                self.check(False, '%s: its block log: %s' % (what, str(e)[:300]))
                return
            wrong = []
            holding = set()
            for entry in entries:
                body = bytes(psio.from_pssz(psibase.SignedTransaction, bytes.fromhex(entry['packed'])).transaction)
                found = [n for n, value in enumerate(blocks) if body in value]
                holding.update(found)
                if len(found) != (1 if applied(entry) else 0):
                    wrong.append((entry['step'], len(found)))
            self.check(not wrong and len(blocks) > 0,
                       '%s: each of %d applied transfers is in exactly one block (they are in %d blocks of %d), and none that was not applied is in one%s'
                       % (what, sum(1 for e in entries if applied(e)), len(holding), len(blocks), '' if not wrong else ' (not: %s)' % wrong[:6]))

        # ---- chain 1: four workers ----
        self.say('run-pool: a Rust producer with service-threads = 4 (2 workers)')
        tls_port = free_port()
        cluster, a = start(scenario, 4, tls_port)
        self.loop_service(a)
        p0 = pool(a)
        self.check(p0 is not None and p0['threads'] == 2 and len(p0['workers']) == 2,
                   'service-threads = 4: the run queue has 2 workers, its most (%s)' % (p0 and p0['threads']))
        self.check(p0['dispatched'] > 0,
                   'the boot and the first transactions: %d runs executed on workers' % p0['dispatched'])

        # ---- a TLS listener and the unix socket, in one start ----
        self.say('run-pool: a TLS listener beside the unix socket')
        tapos_host = 'transact.psibase.localhost'
        try:
            over_tls = tls_request(tls_port, 'GET', '/common/tapos/head', tapos_host)
        except Exception as e:
            over_tls = (None, {}, repr(e).encode())
        over_unix = http_request(a.socketpath, 'GET', '/common/tapos/head', host=tapos_host)
        def tapos_ok(answer):
            try:
                # (the packed head a signer reads: 67 bytes, the first its size)
                return answer[0] == 200 and len(answer[2]) == 67 and answer[2][0] == 66
            except Exception:
                return False
        self.check(tapos_ok(over_tls) and tapos_ok(over_unix),
                   'started with a TLS listener (127.0.0.1:%d) and the unix socket, the node answers a query on both (TLS: %s %s; unix: %s)'
                   % (tls_port, over_tls[0], over_tls[2][:80], over_unix[0]))
        step, packed = transfer(a, 900000, 'tls')
        try:
            status, headers, body = tls_request(tls_port, 'POST', '/push_transaction?wait_for=block', tapos_host,
                                                body=packed, content_type='application/octet-stream', timeout=60)
            tls_push = status == 200 and psinode.reply_trace(json.loads(body)) is not None
        except Exception as e:
            status, headers, tls_push = repr(e), {}, False
        self.check(tls_push and int(headers.get('content-length', '-1')) > 0,
                   'a transfer pushed over TLS with wait_for=block is in a block, and its reply, sent when its block was the head, is whole (status %s, %s bytes)'
                   % (status, headers.get('content-length')))

        self.say('run-pool: %d transfers pushed at once' % count)
        batch = [transfer(a, i, 'at once') for i in range(count)]
        concurrent = at_once(a, batch)
        p1 = pool(a)
        ok = [e for e in concurrent if applied(e)]
        self.check(len(concurrent) == count and len(ok) == count,
                   '%d transfers pushed at once were all applied (%d answers, %d applied)%s'
                   % (count, len(concurrent), len(ok),
                      '' if len(ok) == count else ': ' + str([(e['step'], e.get('status'), (e.get('trace') or {}).get('error') or e.get('text', ''))
                                                              for e in concurrent if not applied(e)][:3])[:500]))
        busy = [w['executed'] - w0['executed'] for w, w0 in zip(p1['workers'], p0['workers'])]
        self.check(all(n > 0 for n in busy) and p1['maxInFlight'] >= 2,
                   'their runs overlapped on different workers: runs per worker %s, at most %d in flight at once' % (busy, p1['maxInFlight']))
        continued = [w['continuations'] - w0['continuations'] for w, w0 in zip(p1['workers'], p0['workers'])]
        self.check(sum(continued) >= count and all(n > 0 for n in continued),
                   'the continuations of their runs ran on the workers that ran the actions, more than one thread: continuations per worker %s; the workers published %d sections of the node-local databases themselves'
                   % (continued, total(p1, 'publishedSections') - total(p0, 'publishedSections')))

        self.say('run-pool: rounds of transfers while blocks are produced')
        rounds = []
        deadline = time.time() + 12
        i = count
        while time.time() < deadline:
            rounds += at_once(a, [transfer(a, i + k, 'round') for k in range(8)])
            i += 8
        p2 = pool(a)
        self.check(len(rounds) > 0 and all(applied(e) for e in rounds),
                   '%d transfers in rounds over 12 s, while 12 blocks were produced, were all applied (%d of their results reached the node thread after the head they were started under had been replaced)'
                   % (len(rounds), p2['headMoved'] - p1['headMoved']))

        # ---- which thread serves what (gofractally/psibase#2277) ----
        # While blocks are produced and transfers are pushed: queries, and
        # requests that write the node-local databases, on several
        # connections at once. The node thread's own count of what it
        # executed for HTTP (`nodeThread` of the status target) must show
        # none of them: a request of either kind that runs on the node
        # thread again fails this. What has not left the node thread yet is
        # counted by kind and compared with what was sent, so that nothing
        # else hides behind it.
        self.say('run-pool: which thread serves what, while blocks are produced')

        def threads(node):
            return unix_get(node.socketpath, '/native/admin/rs/threads')

        def others(status, field):
            return sum(t[field] for t in status['server']['threads'] if t['kind'] in ('service', 'worker'))

        def block_of(headers):
            return int(headers.get('psibase-block', '-1'))

        status, _, config = http_request(a.socketpath, 'GET', '/config', host='x-admin.psibase.localhost')
        self.check(status == 200, 'x-admin gives the configuration (%s)' % status)
        t0 = threads(a)
        answers = {'query': [], 'write': [], 'read-back': [], 'push': [], 'stamp': []}
        wrong = []
        stop_at = time.time() + 6

        def querier():
            last = -1
            while time.time() < stop_at:
                status, headers, _ = http_request(a.socketpath, 'GET', '/common/tapos/head', host='transact.psibase.localhost')
                block = block_of(headers)
                answers['query'].append(status == 200 and block >= last)
                if not answers['query'][-1]:
                    wrong.append((status, block, last))
                last = max(last, block)

        def writer_of_config():
            while time.time() < stop_at:
                status, _, body = http_request(a.socketpath, 'PUT', '/config', host='x-admin.psibase.localhost',
                                               body=config, content_type='application/json')
                answers['write'].append(status == 200)
                # Read your write, on a connection of its own (so on
                # whichever thread takes it).
                status, _, back = http_request(a.socketpath, 'GET', '/config', host='x-admin.psibase.localhost')
                answers['read-back'].append(status == 200 and back == config)

        def pusher(base):
            k = 0
            while time.time() < stop_at:
                step, packed = transfer(a, base + k, 'threads')
                k += 1
                status, headers, body = http_request(a.socketpath, 'POST', '/push_transaction?wait_for=block',
                                                     host='transact.psibase.localhost', body=packed,
                                                     content_type='application/octet-stream', timeout=60)
                # The block the transaction is in (the reply names it), and
                # at once a query on another connection: which block does
                # it read?
                try:
                    reply = json.loads(body)
                    ok = status == 200 and psinode.reply_trace(reply) is not None
                    pushed = reply['block']['number']
                except Exception:
                    ok = False
                    pushed = -1
                answers['push'].append(ok)
                _, headers, _ = http_request(a.socketpath, 'GET', '/common/tapos/head', host='transact.psibase.localhost')
                answers['stamp'].append((pushed, block_of(headers)))

        workers_ = ([threading.Thread(target=querier) for _ in range(4)]
                    + [threading.Thread(target=writer_of_config) for _ in range(2)]
                    + [threading.Thread(target=pusher, args=(100000 + 10000 * n,)) for n in range(2)])
        for t in workers_:
            t.start()
        for t in workers_:
            t.join(120)
        native = unix_get(a.socketpath, '/native/admin/status')
        t1 = threads(a)
        n0, n1 = t0['nodeThread'], t1['nodeThread']
        delta = {k: n1[k] - n0[k] for k in n1}
        h0, h1 = t0['httpThread'], t1['httpThread']
        http = {k: h1[k] - h0[k] for k in h1}
        sent = {k: len(v) for k, v in answers.items()}
        self.check(all(answers['query']) and sent['query'] > 0,
                   '%d queries by 4 clients were answered, each at a block no older than the query before of the same client%s'
                   % (sent['query'], '' if not wrong else ' (%d not; status, block, the block before: %s)' % (len(wrong), wrong[:6])))
        self.check(all(answers['write']) and sent['write'] > 0 and all(answers['read-back']),
                   '%d requests that write the node-local databases (PUT /config) were answered, and each was read back at once on another connection' % sent['write'])
        self.check(all(answers['push']) and sent['push'] > 0,
                   '%d transfers pushed meanwhile were applied' % sent['push'])
        # The thread that executes blocks (gofractally/psibase#2277: "all
        # http needs to be off the main thread"): it counts every piece of
        # work of the HTTP side that runs on it, by kind, since the node
        # started. All of it must be none: a request (a query, a writing
        # request, a push, a native endpoint, an upgrade), the continuation
        # of a run, a run or timer of the run queue, a message or the close
        # of a socket, a reply of an outgoing request, a reply made for a
        # request.
        work = ('pushes', 'native', 'upgrades', 'other', 'continuations', 'runs',
                'socketMessages', 'socketCloses', 'clientReplies', 'replies')
        self.check(all(n1[k] == 0 for k in work),
                   'the thread that executes blocks ran nothing for HTTP since the node started: %s (%d queries, %d writing requests and %d pushes were sent in this step alone)'
                   % (', '.join('%s %d' % (k, n1[k]) for k in work), sent['query'], sent['write'] + sent['read-back'], sent['push']))
        ids = t1['threadIds']
        self.check(ids['block'] != ids['http'] and ids['answering'] == ids['http'] and ids['block'] != 0,
                   'the thread that owns the sockets and answered this status request (system thread %d) is not the thread that executes blocks (%d)'
                   % (ids['answering'], ids['block']))
        # Where that work ran instead. Push requests: the threads that own
        # their connections (or a query worker), more than one of them. The
        # continuations of their runs: the run queue's workers. A push that
        # waits for its block keeps its socket on the thread that served it
        # and is answered there, by a message from the run that has the
        # answer (r-transact's callbacks in block execution, or a
        # continuation). The thread of the run queue and the WebSockets
        # (`httpThread`) ran none of it: only the two native requests of
        # this test (one here, and the one that reads the first count: the
        # second count is read before it is counted).
        def per_thread(status, kinds, field):
            return [t[field] for t in status['server']['threads'] if t['kind'] in kinds]

        def grown(kinds, field):
            return [b - a_ for a_, b in zip(per_thread(t0, kinds, field), per_thread(t1, kinds, field))]
        pushed_on = grown(('service', 'worker'), 'pushes')
        continued_on = grown(('run',), 'continuations')
        self.check(http['pushes'] == 0 and http['continuations'] == 0 and http['other'] == 0 and http['native'] == 2 and http['upgrades'] == 0,
                   'the thread of the run queue and the WebSockets ran no push request (%d), no continuation (%d), no query or writing request (%d): only the native endpoints this test asked for (%d, expected 2; %d upgrades)'
                   % (http['pushes'], http['continuations'], http['other'], http['native'], http['upgrades']))
        self.check(sum(pushed_on) == sent['push'] and sum(1 for n in pushed_on if n > 0) > 1,
                   'the %d push requests were served by the threads that own their connections, more than one of them: pushes per HTTP thread and query worker %s'
                   % (sent['push'], pushed_on))
        self.check(sum(continued_on) >= sent['push'] and sum(1 for n in per_thread(t1, ('run',), 'continuations') if n > 0) > 1,
                   'the continuations of their runs ran on the run queue\'s workers (%s in this step; since the node started %s: more than one thread)'
                   % (continued_on, per_thread(t1, ('run',), 'continuations')))
        kept_on, answered_on = grown(('service', 'worker'), 'kept'), grown(('service', 'worker'), 'foreign')
        stale = sum(grown(('service', 'worker'), 'foreignStale'))
        self.check(sum(kept_on) >= sent['push'] and sum(answered_on) >= sent['push'] and sum(1 for n in answered_on if n > 0) > 1,
                   'each push that waited for its block kept its socket on the thread that served it (%s) and was answered there by a message from the run that had the answer: operations of other threads done per thread %s (%d named a socket that had gone)'
                   % (kept_on, answered_on, stale))
        # (A section becomes the writer of the store's node-local root only
        # if it touches a persistent node-local database; PUT /config writes
        # session rows, so its sections publish without taking the root.)
        self.check(others(t1, 'publishedSections') - others(t0, 'publishedSections') >= sent['write'],
                   'the HTTP threads wrote the node-local databases themselves: of %d sections of theirs %d published and %d became the writer of the node-local root'
                   % (others(t1, 'sections') - others(t0, 'sections'),
                      others(t1, 'publishedSections') - others(t0, 'publishedSections'),
                      others(t1, 'lockedSections') - others(t0, 'lockedSections')))
        # What the thread that executes blocks still does because of HTTP,
        # none of it a request's or a reply's work: r-transact's callbacks
        # in block execution answer `wait_for=block` with socketSend,
        # which that thread gives to the HTTP thread as a message (the
        # reply is made and written there); and it tells the HTTP thread
        # that a run row was written (flag bits).
        self.check(delta['forwardedSends'] >= sent['push'],
                   'the answers to wait_for=block left block execution as messages to the threads that have the sockets: %d sends and %d changes of flags forwarded for %d pushes (%d notifications of flag bits, %d operations of the chain itself)'
                   % (delta['forwardedSends'], delta['forwardedFlags'], sent['push'], delta['flagPosts'], delta['chainCalls']))
        behind = [(p, q) for p, q in answers['stamp'] if p >= 0 and q < p]
        self.check(not behind and any(p >= 0 for p, _ in answers['stamp']),
                   'a query sent at once, on another connection, after a push was answered at the level block read the block the reply named or a later one (gofractally/psibase#2419: the reply is held until its block is the head); older in %d of %d cases%s'
                   % (len(behind), len(answers['stamp']), '' if not behind else ' (the reply\'s block, the query\'s: %s)' % behind[:6]))

        # ---- a one-use row presented by two connections at once ----
        # x-http's `/unregister_server` looks a row up and erases it in one
        # section, and answers 404 when it is not there: a row that can be
        # taken once. Two connections ask for the same row at the same
        # moment (both are connected before either sends), round after
        # round; each is served by whichever HTTP thread or query worker
        # has it, each section is the engine's transaction on the
        # node-local root from that thread's own session. Exactly one of
        # the two takes the row, every round.
        self.say('run-pool: a one-use row presented by two connections at once')
        gate_host = 'x-http.psibase.localhost'

        def raw(method, target, body):
            return ('%s %s HTTP/1.1\r\nHost: %s\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: %d\r\n\r\n'
                    % (method, target, gate_host, len(body))).encode() + body

        def status_of(s):
            data = b''
            try:
                while True:
                    chunk = s.recv(65536)
                    if not chunk:
                        break
                    data += chunk
            finally:
                s.close()
            parts = data.split(b' ', 2)
            return int(parts[1]) if len(parts) > 1 and parts[1].isdigit() else 0

        one_use_rounds = 80
        outcomes = []
        registered = 0
        for r in range(one_use_rounds):
            name = 'oneuse%d' % r
            status, _, _ = http_request(a.socketpath, 'POST', '/register_server', host=gate_host,
                                        body=json.dumps({'service': name, 'server': 'x-admin'}).encode(),
                                        content_type='application/json')
            registered += status == 200
            conns = [open_stream(a.socketpath, 15) for _ in range(2)]
            barrier = threading.Barrier(2)
            got = [None, None]

            def take(k, name=name, conns=conns, barrier=barrier, got=got):
                request = raw('POST', '/unregister_server', json.dumps(name).encode())
                barrier.wait(10)
                conns[k].sendall(request)
                got[k] = status_of(conns[k])
            takers = [threading.Thread(target=take, args=(k,)) for k in range(2)]
            for t in takers:
                t.start()
            for t in takers:
                t.join(30)
            outcomes.append(tuple(sorted(x or 0 for x in got)))
        once = sum(1 for o in outcomes if o == (200, 404))
        self.check(registered == one_use_rounds and once == one_use_rounds,
                   'a row that can be taken once (x-http /unregister_server), asked for by two connections at the same moment, %d rounds: exactly one of the two took it in %d (%d rows registered; the other outcomes: %s)'
                   % (one_use_rounds, once, registered, sorted(set(o for o in outcomes if o != (200, 404)))[:6]))

        # ---- a public app's page, for a visitor with no session ----
        # With the identity gate on, a visitor who is not signed in is sent
        # to sign in (a page load) or refused (anything else), unless the
        # app made itself public (`http::setPublic`): then its pages are
        # served to whoever comes. Two sites with the same page, one public.
        self.say('run-pool: a public app\'s page for a visitor with no session')

        def visit(app, navigate):
            s = open_stream(a.socketpath, 15)
            try:
                head = 'GET /index.html HTTP/1.1\r\nHost: %s.psibase.localhost\r\nConnection: close\r\n' % app
                if navigate:
                    head += 'Sec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: document\r\nAccept: text/html\r\n'
                s.sendall(head.encode() + b'\r\n')
                data = b''
                while True:
                    chunk = s.recv(65536)
                    if not chunk:
                        break
                    data += chunk
            finally:
                s.close()
            head, _, rest = data.partition(b'\r\n\r\n')
            lines = head.decode('latin-1').split('\r\n')
            fields = {line.partition(':')[0].strip().lower(): line.partition(':')[2].strip() for line in lines[1:]}
            return (int(lines[0].split(' ')[1]) if len(lines[0].split(' ')) > 1 else 0), fields, rest

        def gate(required):
            status, _, _ = http_request(a.socketpath, 'PUT', '/identity_gate', host=gate_host,
                                        body=json.dumps({'required': required}).encode(), content_type='application/json')
            return status
        for account in ('alice', 'bob'):
            self.step('%s stores a page' % account,
                      lambda account=account: a.push_action(account, 'sites', 'storeSys',
                                                            {'path': '/index.html', 'contentType': 'text/html', 'contentEncoding': None,
                                                             'content': ('%s home' % account).encode().hex()}), required=True)
        self.step('alice makes its app public',
                  lambda: a.push_action('alice', 'http', 'setPublic', {'isPublic': True}), required=True)
        self.wait_blocks(a, 2)
        open_gate = [visit(app, True) for app in ('alice', 'bob')]
        gated = gate(True)
        try:
            public_page, public_fetch = visit('alice', True), visit('alice', False)
            private_page, private_fetch = visit('bob', True), visit('bob', False)
        finally:
            ungated = gate(False)
        self.check([(r[0], r[2]) for r in open_gate] == [(200, b'alice home'), (200, b'bob home')] and gated == 200 and ungated == 200,
                   'two sites with a page each; the identity gate is turned on (status %s) and off again (%s)' % (gated, ungated))
        self.check((public_page[0], public_page[2]) == (200, b'alice home') and (public_fetch[0], public_fetch[2]) == (200, b'alice home'),
                   'with the gate on, the public app\'s page is served to a visitor with no session: a page load %s %r, a fetch %s %r'
                   % (public_page[0], public_page[2][:40], public_fetch[0], public_fetch[2][:40]))
        # (A chain with the vault, which Supervisor brings to every package
        # set, sends the visitor to /common/enter, which goes on to the
        # vault's sign-in.)
        self.check(private_page[0] == 302 and private_page[1].get('location', '').startswith('/common/enter?path=')
                   and private_fetch[0] == 401 and b'sign-in required' in private_fetch[2],
                   'the same page of an app that is not public: the visitor is sent to sign in (%s, to %s) and a fetch is refused (%s %r)'
                   % (private_page[0], private_page[1].get('location', '')[:90], private_fetch[0], private_fetch[2][:40]))

        # ---- the admin health stream ----
        # A WebSocket of the node's own: the upgrade is served by the HTTP
        # thread, the frames come from the sampler's thread. One record a
        # second, their times never going back; the recorder turned off is
        # said on the stream, which then goes on from memory.
        self.say('run-pool: the admin health stream')
        import struct
        hs, status, rest = ws_upgrade(a.socketpath, host='x-admin.psibase.localhost', target='/native/admin/health/stream', timeout=15)
        frames = ws_binary_frames(hs, rest, timeout=12)
        kinds, times, record_size = [], [], None
        began = time.time()
        if status == 101:
            for opcode, payload in frames:
                if opcode != 2 or not payload:
                    continue
                kinds.append(payload[0])
                if payload[0] == 1:
                    record_size = len(payload) - 1
                    times.append(struct.unpack_from('<Q', payload, 1)[0])
                if len(times) >= 5 or time.time() - began > 30:
                    break
        took = time.time() - began
        steps = [b - a_ for a_, b in zip(times, times[1:])]
        self.check(status == 101 and kinds[:2] == [2, 3] and len(times) >= 5 and all(d == 1 for d in steps)
                   and abs(times[-1] - time.time()) <= 3,
                   'the health stream (status %s) sent the backfill, the segments and then one record a second: %d records of %s bytes in %.1f s, their times %s apart, the last %d s from now (frame kinds %s)'
                   % (status, len(times), record_size, took, steps, int(abs((times[-1] if times else 0) - time.time())), kinds[:8]))
        off_status, _, off_body = http_request(a.socketpath, 'PUT', '/native/admin/health/recorder', host='x-admin.psibase.localhost',
                                               body=b'{"enabled":false}', content_type='application/json')
        notice, after = None, []
        began = time.time()
        if status == 101:
            for opcode, payload in frames:
                if opcode != 2 or not payload:
                    continue
                if payload[0] == 4 and notice is None:
                    notice = payload[1:]
                elif payload[0] == 1 and notice is not None:
                    after.append(struct.unpack_from('<Q', payload, 1)[0])
                if len(after) >= 3 or time.time() - began > 30:
                    break
        self.check(off_status == 200 and notice == b'recorder off' and len(after) >= 3
                   and all(b - a_ == 1 for a_, b in zip(after, after[1:])) and (not times or after[0] >= times[-1]),
                   'the recorder turned off (status %s, %s) is said on the stream (%r), which goes on: %d more records, a second apart, none before the last one seen'
                   % (off_status, off_body[:60], notice, len(after)))
        hs.close()
        on_status, _, _ = http_request(a.socketpath, 'PUT', '/native/admin/health/recorder', host='x-admin.psibase.localhost',
                                       body=b'{"enabled":true}', content_type='application/json')
        self.check(on_status == 200, 'the recorder is turned on again (status %s)' % on_status)

        # ---- the sections of the node-local databases (measurements) ----
        # Diagnostic: who opened sections and what they wrote, how deep
        # they nested, how long a thread was the writer of the node-local
        # root and how long it waited to become it, since the node started
        # (gofractally/psibase#2276, #2277).
        sections = unix_get(a.socketpath, '/native/admin/rs/sections')
        t2 = threads(a)
        self.report['sections'] = sections
        kinds_of = lambda name: ('block thread' if name == 'main' else 'HTTP thread' if name == 'psinoder-http'
                                 else 'run workers' if name.startswith('run-') else 'query workers' if name.startswith('query')
                                 else 'service threads' if name.startswith('http') or name.startswith('service') else name)
        groups = {}
        for t in sections['threads']:
            g = groups.setdefault(kinds_of(t['thread']), {'hold': [0] * len(t['hold']['buckets']), 'wait': [0] * len(t['wait']['buckets']),
                                                           'holdMax': 0, 'waitMax': 0, 'depth': [0] * len(t['depth']), 'maxDepth': 0,
                                                           'services': {}, 'names': set()})
            g['names'].add(t['thread'])
            for which, key in (('hold', 'holdMax'), ('wait', 'waitMax')):
                g[which] = [x + y for x, y in zip(g[which], t[which]['buckets'])]
                g[key] = max(g[key], t[which]['maxNs'])
            if t['longestHold']['ns'] >= g.setdefault('longest', {'ns': 0})['ns']:
                g['longest'] = t['longestHold']
            g['loading'] = [x + y for x, y in zip(g.get('loading', [0, 0]), [t['holdsLoadingModules'], t['moduleLoadNsInHolds']])]
            # the memory databases (session, nativeSession): how long the
            # thread was their writer, waited to become it, and held the
            # published maps for writing while it applied its changes
            for which in ('memoryHold', 'memoryWait', 'memoryApply'):
                m = g.setdefault(which, {'buckets': [0] * len(t[which]['buckets']), 'max': 0})
                m['buckets'] = [x + y for x, y in zip(m['buckets'], t[which]['buckets'])]
                m['max'] = max(m['max'], t[which]['maxNs'])
            g['depth'] = [x + y for x, y in zip(g['depth'], t['depth'])]
            g['maxDepth'] = max(g['maxDepth'], t['maxDepth'])
            for row in t['services']:
                into = g['services'].setdefault(row['service'], [0] * 6)
                for k, field in enumerate(('opened', 'noWrite', 'persistent', 'memory', 'aborted', 'tookRoot')):
                    into[k] += row[field]

        def quantile(buckets, q):
            total = sum(buckets)
            if not total:
                return 0
            rank, seen = max(1, int(total * q + 0.999999)), 0
            for i, n in enumerate(buckets):
                seen += n
                if seen >= rank:
                    return 1 << i
            return 1 << len(buckets)
        all_services, all_depth, max_depth = {}, None, 0
        for name, g in sorted(groups.items()):
            self.say('sections, %s (%s): writer of the node-local root %d times, held < %d us median, < %d us p99, %.3f ms max; waited for it < %d us median, < %d us p99, %.3f ms max'
                     % (name, ', '.join(sorted(g['names']))[:60], sum(g['hold']), quantile(g['hold'], 0.5), quantile(g['hold'], 0.99), g['holdMax'] / 1e6,
                        quantile(g['wait'], 0.5), quantile(g['wait'], 0.99), g['waitMax'] / 1e6))
            lh = g['longest']
            self.say('sections, %s: its longest hold of the node-local root, %.3f ms, began in a section of %s%s; of it %.3f ms loading %d modules, %.3f ms making %d instances, %.3f ms waiting for the memory databases, %.3f ms in the publication; in all %d holds loaded a module (%.3f ms)'
                     % (name, lh['ns'] / 1e6, lh.get('service'), '',
                        lh.get('moduleNs', 0) / 1e6, lh.get('moduleLoads', 0), lh.get('instantiateNs', 0) / 1e6, lh.get('instantiations', 0),
                        lh.get('memoryWaitNs', 0) / 1e6, lh.get('commitNs', 0) / 1e6, g['loading'][0], g['loading'][1] / 1e6))
            self.say('sections, %s: writer of the memory databases %d times, held < %d us median, < %d us p99, %.3f ms max; waited < %d us median, < %d us p99, %.3f ms max; published maps locked for writing %d times, < %d us p99, %.3f ms max'
                     % (name, sum(g['memoryHold']['buckets']), quantile(g['memoryHold']['buckets'], 0.5), quantile(g['memoryHold']['buckets'], 0.99), g['memoryHold']['max'] / 1e6,
                        quantile(g['memoryWait']['buckets'], 0.5), quantile(g['memoryWait']['buckets'], 0.99), g['memoryWait']['max'] / 1e6,
                        sum(g['memoryApply']['buckets']), quantile(g['memoryApply']['buckets'], 0.99), g['memoryApply']['max'] / 1e6))
            all_depth = g['depth'] if all_depth is None else [x + y for x, y in zip(all_depth, g['depth'])]
            max_depth = max(max_depth, g['maxDepth'])
            for service, n in g['services'].items():
                into = all_services.setdefault(service, [0] * 6)
                for k in range(6):
                    into[k] += n[k]
        self.say('sections, nesting: deepest %d; sections opened at depth 1, 2, ...: %s' % (max_depth, (all_depth or [])[1:max_depth + 1]))
        for service, n in sorted(all_services.items(), key=lambda kv: -kv[1][0])[:8]:
            self.say('sections of %s: %d opened; became the writer of the node-local root %d (%d of them wrote nothing to it); committed with no write %d, wrote the persistent root %d, wrote session rows %d (of which with the persistent root: counted in both), left without a commit %d'
                     % (service, n[0], n[5], n[5] - n[2], n[1], n[2], n[3], n[4]))
        self.check(max_depth >= 1 and sum(all_depth or []) > 0 and 'main' in [t['thread'] for t in sections['threads']],
                   'the node counts its sections by thread and service (deepest nesting %d; %d threads reported)' % (max_depth, len(sections['threads'])))
        # Nothing of the steps above ran on the thread that executes blocks.
        self.check(all(t2['nodeThread'][k] == 0 for k in work),
                   'after the one-use rounds and the health stream the thread that executes blocks has still run nothing for HTTP (%s)'
                   % ', '.join('%s %d' % (k, t2['nodeThread'][k]) for k in work))

        # ---- the time limit on a worker ----
        self.say('run-pool: an endless loop on a worker')
        looped = []
        head0 = self.head(a)['blockNum']
        trx = psibase.Transaction(a.get_tapos(), [psibase.Action('loopercap', 'loopercap', 'run', rawData=b'')], [])
        loop = threading.Thread(target=push, args=(a, 'endless loop', a.pack_signed_transaction(trx, []), looped))
        loop.start()
        time.sleep(0.15)
        during = []
        mid = pool(a)
        for k in range(3):
            step, packed = transfer(a, i, 'during the loop')
            i += 1
            push(a, step, packed, during)
        loop.join(60)
        head1 = self.head(a)['blockNum']
        p3 = pool(a)
        entry = looped[0] if looped else {}
        error = (entry.get('trace') or {}).get('error') or entry.get('text', '')
        took = entry.get('answered', 0) - entry.get('started', 0)
        self.check('timed out' in str(error) and total(p3, 'timeouts') == total(p2, 'timeouts') + 1 and total(p3, 'cutOff') == total(p2, 'cutOff') + 1,
                   'an endless loop pushed as a transaction was cut off on a worker at its limit: answered after %.2f s with %r (workers: %d timeouts, %d runs cut off by the budget clock)'
                   % (took, str(error)[:60], total(p3, 'timeouts') - total(p2, 'timeouts'), total(p3, 'cutOff') - total(p2, 'cutOff')))
        early = [e for e in during if applied(e) and e['answered'] < entry.get('answered', 0)]
        self.check(mid['inFlight'] >= 1 and len(early) >= 1 and head1 > head0,
                   'while it ran (%d run in flight) the node thread was free: %d of 3 transfers pushed meanwhile were applied and answered before the loop was, and the head moved from %d to %d'
                   % (mid['inFlight'], len(early), head0, head1))
        self.check(p3['headMoved'] > p2['headMoved'],
                   'the run was still executing when the head moved: it finished on the head it started under and its result was delivered on the new one (%d such results)'
                   % (p3['headMoved'] - p2['headMoved']))
        self.step('blocks after the endless loop', lambda: self.wait_blocks(a, 3, timeout=30), required=True)

        # ---- SIGTERM with a run in flight ----
        self.say('run-pool: SIGTERM with a run in flight')
        stopped = []
        trx = psibase.Transaction(a.get_tapos(), [psibase.Action('loopercap', 'loopercap', 'run', rawData=b'')], [])
        loop = threading.Thread(target=push, args=(a, 'endless loop at the stop', a.pack_signed_transaction(trx, []), stopped, 20))
        loop.start()
        time.sleep(0.3)
        flying = pool(a)['inFlight']
        code, took = self.sigterm(a)
        a.session.close()
        loop.join(30)
        self.check(flying >= 1 and code == 0 and took < 5,
                   'SIGTERM with %d run in flight on a worker: the node exited with status %s in %.2f s' % (flying, code, took))
        log_len = len(self.node_log(a))
        a.start()
        # ---- the entering page, the first request of a new process ----
        # A visitor's first request on an app's host is the page the gate
        # sends them to, `/common/enter?path=...` (common-api). Asked here
        # as the very first request the started node gets (no thread has
        # loaded a module yet), then once on each of eight more connections.
        self.say('run-pool: /common/enter as the first request after a start')

        def entering(path):
            deadline = time.time() + 60
            while True:
                try:
                    return http_request(a.socketpath, 'GET', '/common/enter?path=' + path, host='explorer.psibase.localhost', timeout=60)
                except (ConnectionError, FileNotFoundError, socket.timeout) as e:
                    # (not listening yet: no request was made)
                    if time.time() > deadline:
                        return 0, {}, repr(e).encode()
                    time.sleep(0.05)
        first = entering('%2Ftokens%3Fa%3D1')
        more = [entering('%2Ftokens%3Fa%3D1') for _ in range(8)]
        page = first[2].decode(errors='replace')
        self.check(first[0] == 200 and first[1].get('content-type', '').startswith('text/html') and first[1].get('cache-control') == 'no-store'
                   and int(first[1].get('content-length', '-1')) == len(first[2])
                   and 'data-root="psibase.localhost" data-app="explorer" data-path="/tokens?a=1"' in page
                   and page.startswith('<!doctype html>') and page.endswith('<script src="/common/enter.js"></script></body></html>'),
                   'the first request a started node gets, /common/enter on an app\'s host, is answered with the entering page for that app and path (status %s, %s, %d bytes: %s)'
                   % (first[0], first[1].get('content-type'), len(first[2]), page[max(page.find('<body'), 0):][:90]))
        self.check(all(r[0] == 200 and r[2] == first[2] for r in more),
                   'and with the same page on each of 8 more connections (%s)' % sorted(set(r[0] for r in more)))
        self.step('blocks after the restart', lambda: self.wait_blocks(a, 3, timeout=60), required=True)
        after = []
        step, packed = transfer(a, i, 'after the restart')
        push(a, step, packed, after)
        p4 = pool(a)
        self.check(applied(after[0]) and p4['threads'] == 2,
                   'after the restart the node produces and a transfer is applied through its workers (%d runs on workers)'
                   % p4['dispatched'])
        code, took = stop(a)
        self.check(code == 0, 'the node with 2 workers stops on SIGTERM (status %s, %.2f s)' % (code, took))
        complaints = [line for line in self.rs_complaints(a) if 'run queue' in line or 'worker' in line]
        self.check(not complaints, 'the node logged nothing above info about the run queue or a worker (%d lines)' % len(complaints))
        for line in complaints[:5]:
            self.note('a: ' + line[:260])
        in_blocks('2 workers', a, concurrent + rounds + during + after)
        shutil.copyfile(a.logpath, os.path.join(out, 'logs', 'node-2-workers.log'))
        self.report['run_pool'] = {'after_at_once': p1, 'after_rounds': p2, 'after_loop': p3, 'after_restart': p4}
        self.steps = []

        # ---- chain 2: one worker, one push at a time ----
        self.say('run-pool: a Rust producer with 1 worker, the same transfers one at a time')
        cluster1, b = start(scenario + '-serial', 1)
        q0 = pool(b)
        self.check(q0 is not None and q0['threads'] == 1, 'service-threads = 1: the run queue has 1 worker (%s)' % (q0 and q0['threads']))
        serial = []
        for k in range(count):
            step, packed = transfer(b, k, 'at once')
            push(b, step, packed, serial)
        q1 = pool(b)
        self.check(all(applied(e) for e in serial) and q1['maxInFlight'] == 1
                   and q1['workers'][0]['executed'] > q0['workers'][0]['executed'],
                   'with one worker %d transfers pushed one at a time were all applied; the worker executed %d runs, never more than one in flight'
                   % (len(serial), q1['workers'][0]['executed'] - q0['workers'][0]['executed']))
        # ---- a worker that cannot start a run; a run that panics ----
        # (PSINODE_RS_RUN_FAULT: test only, in a node built with the
        # feature `crash-points`, as the CI's is.)
        def restart(fault):
            if self.running(b):
                self.sigterm(b)
                b.session.close()
            b.env['PSINODE_RS_RUN_FAULT'] = fault
            offset = len(self.node_log(b))
            b.start()
            self.wait_blocks(b, 3, timeout=60)
            return offset
        self.say('run-pool: the only worker cannot start its first run, with rows waiting behind it')
        offset = restart('context:1')
        held = at_once(b, [transfer(b, count + k, 'held') for k in range(6)])
        text = self.node_log(b)[offset:]
        refusals = re.findall(r'run queue: run \d+ on a worker: test fault: no context for this run', text)
        q2 = pool(b)
        self.check(len(refusals) == 1 and len(held) == 6 and all(applied(e) for e in held) and q2['inFlight'] == 0,
                   'a worker that could not start a run (reported once: %d) left no row behind: the 6 transfers pushed at once, 5 of them waiting for the one worker, were all applied (%d), the slowest answered after %.1f s'
                   % (len(refusals), sum(1 for e in held if applied(e)), max(e['answered'] - e['started'] for e in held)))
        self.say('run-pool: a run panics on a worker')
        offset = restart('panic:1')
        lost = []
        step, packed = transfer(b, count + 6, 'panic')
        doomed = threading.Thread(target=push, args=(b, step, packed, lost, 30))
        doomed.start()
        try:
            b.child.wait(timeout=30)
            code = b.child.returncode
        except subprocess.TimeoutExpired:
            code = None
        doomed.join(40)
        b.session.close()
        text = self.node_log(b)[offset:]
        named = re.search(r'\[critical\][^\n]*run queue: worker run-0 panicked in run \d+ \([^)]*\): test fault: a panic in a run; the node stops', text)
        self.check(code is not None and code > 0 and named is not None,
                   'a panic in a run on a worker stops the node: exit status %s, and a critical line names the thread, the run and the panic (%s)'
                   % (code, named.group(0)[-110:] if named else 'no such line'))
        restart(None)
        again = []
        step, packed = transfer(b, count + 7, 'after the panic')
        push(b, step, packed, again)
        q3 = pool(b)
        self.check(applied(again[0]) and q3['threads'] == 1,
                   'started again, the node produces and a transfer is applied through its worker')
        serial_all = serial + held + again
        code, took = stop(b)
        self.check(code == 0, 'the node with 1 worker stops on SIGTERM (status %s, %.2f s)' % (code, took))
        in_blocks('1 worker', b, serial_all)
        shutil.copyfile(b.logpath, os.path.join(out, 'logs', 'node-1-worker.log'))
        self.compare_pushes(concurrent, serial, [], [], out,
                            sides=('the node with 2 workers (%d pushes at once)' % count, 'the node with 1 worker (one push at a time)'),
                            seq_count_is_pace=True)
        with open(os.path.join(out, 'report.json'), 'w') as f:
            json.dump({'checks': self.checks, 'report': self.report}, f, indent=1, sort_keys=True, default=str)

    # ---- phase: call-limits (gofractally/psibase#2409) -----------------------

    def call_limits_phase(self):
        """The two limits on calls between services, on a chain a Rust node
        produces and a C++ node follows.

        A service that calls itself until it is stopped (TestService::Nest,
        the test package `Nest`: one service under thirteen names) is pushed
        over HTTP to the Rust producer and to the C++ follower: the answer
        is a failed transaction that names the limit, the transaction is in
        no block, and the transactions pushed after it are applied and
        answered. The deepest transaction the chain allows is applied with
        its whole trace. The producers lower each limit and what was within
        it fails. The producer is stopped and started in between. At the
        end both nodes have the same chain and the same count of applied
        calls."""
        scenario = 'call-limits'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        ceiling = 14
        depth_text = 'call depth exceeded: at most %d nested calls'
        width_text = 'service limit exceeded: at most %d services in one transaction'
        # How many copies a wide transaction is spread over. 11: at the
        # least limit, 16, a transaction over them is refused and one over
        # 10 would be applied. The chain counts 5 names up to the end of
        # such a transaction's action (transact, db, accounts, auth-any and
        # the service called) and 1 more after it (events;
        # doc/consensus/service-count.md, "The usable number").
        peers = 11
        cluster = self.cluster(scenario)
        b = self.cpp_node(cluster)
        a = self.rs_producer(cluster, 'a', peers=[b.socketpath])
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        self.step('install Nest',
                  lambda: a.install(sources=[os.path.join(self.build, 'test-packages')], packages=['Nest']), required=True)
        self.wait_blocks(a, 2)

        def action_depth(trace):
            def of(action):
                return 1 + max((of(i['inner']['ActionTrace']) for i in action['innerTraces']
                                if 'ActionTrace' in i['inner']), default=0)
            return max((of(t) for t in trace['actionTraces']), default=0)

        def nest(node, n, width=0, console=False):
            """(trace, error): the answer to nest(n) pushed to `node`; a
            push that is not answered with a trace raises."""
            self.wait_blocks(node, 1)
            try:
                return node.push_action('alice', 'nest', 'nest',
                                        {'n': n, 'print': console, 'abortAtBottom': False, 'width': width}), None
            except psinode.TransactionError as e:
                return e.trace, e.trace['error']

        def refused(node, text, n, width=0):
            try:
                trace, error = nest(node, n, width)
            except Exception as e:
                return 'no trace: %r' % (e,)
            if error is None:
                return 'applied'
            if text not in error:
                return 'failed with %r' % error[:200]
            if action_depth(trace) > ceiling + 1:
                return 'a trace %d deep' % action_depth(trace)
            return None

        def runs(node, expected):
            self.wait_blocks(node, 1)
            try:
                node.push_action('alice', 'nest', 'requireRuns', {'expected': expected})
                return True
            except Exception as e:
                self.note('requireRuns(%d) on %s: %s' % (expected, node.hostname, str(e)[:200]))
                return False

        self.say('call-limits: the deepest transaction, and one deeper')
        most = 0
        while most < 20:
            trace, error = nest(a, most + 1)
            if error is not None:
                break
            most += 1
        applied = most
        # (13: the bottom runs at call depth 14, the limit itself. Opening
        # its table is no call since the C++ service library opens a
        # service's own rows from the handle it starts with,
        # gofractally/psibase#3406; it was 12 while that open was a call
        # to db one level below the bottom.)
        self.check(most == 13 and depth_text % ceiling in (error or ''),
                   'nest(%d) is the deepest applied on the Rust producer; nest(%d) fails with %r' % (most, most + 1, (error or '')[:80]))
        trace, error = nest(a, most, console=True)
        applied += error is None
        self.check(error is None and action_depth(trace) == ceiling + 1,
                   'the deepest transaction is applied and answered with its whole trace (%d action traces deep, error %r)'
                   % (action_depth(trace), error))

        self.say('call-limits: a service that recurses until stopped, on both nodes')
        for node, name in ((a, 'the Rust producer'), (b, 'the C++ follower')):
            bad = [(n, r) for n in (most + 1, 100, 100000) for r in [refused(node, depth_text % ceiling, n)] if r]
            self.check(not bad, 'pushed to %s, nest(%d), nest(100) and nest(100000) are each answered with a failed transaction that names the limit%s'
                       % (name, most + 1, '' if not bad else ': %r' % bad))
            trace, error = nest(a, 1)
            applied += error is None
            self.check(error is None, 'the transaction pushed to the producer after them is applied and answered (error %r)' % (error,))
        self.check(runs(a, applied), 'none of the refused transactions is in a block: %d calls were applied' % applied)

        self.say('call-limits: the producer is stopped and started')
        code, took = self.sigterm(a)
        a.session.close()
        a.start()
        self.wait_blocks(a, 3, timeout=90)
        r = refused(a, depth_text % ceiling, 100)
        trace, error = nest(a, most)
        applied += error is None
        self.check(code == 0 and r is None and error is None,
                   'after a restart (status %s) the node refuses nest(100) (%s) and applies nest(%d) (error %r)' % (code, r or 'refused', most, error))

        self.say('call-limits: the producers lower the limits')
        def setter(method, args, fails=False):
            try:
                a.push_action('transact', 'transact', method, args)
                ok = True
            except Exception:
                ok = False
            self.wait_blocks(a, 1)
            return ok != fails
        out_of_range = all(setter('setMaxCallDepth', {'depth': d}, fails=True) for d in (0, 7, ceiling + 1, 1000))
        self.check(out_of_range, 'setMaxCallDepth refuses 0, 7, %d and 1000' % (ceiling + 1))
        self.check(setter('setMaxCallDepth', {'depth': 9}), 'setMaxCallDepth(9) is applied')
        r = [refused(node, depth_text % 9, most) for node in (a, b)]
        trace, error = nest(a, most - 5)
        applied += error is None
        self.check(r == [None, None] and error is None,
                   'with the limit at 9, nest(%d) fails on both nodes (%r) and nest(%d) is applied (error %r)' % (most, r, most - 5, error))
        self.check(setter('setMaxCallDepth', {'depth': ceiling}), 'setMaxCallDepth(%d) is applied' % ceiling)
        trace, error = nest(a, most)
        applied += error is None
        self.check(error is None, 'and nest(%d) is applied again (error %r)' % (most, error))

        # (Spread over the copies, nest(0) runs in a copy and counts there:
        # these two do not add to what `nest` itself has applied.)
        trace, error = nest(a, peers, peers)
        self.check(error is None, 'a transaction over %d copies of the service is applied by default (error %r)' % (peers, error))
        out_of_range = all(setter('setMaxServicesPerTransaction', {'count': c}, fails=True) for c in (0, 15, 65, 1025))
        self.check(out_of_range, 'setMaxServicesPerTransaction refuses 0, 15, 65 and 1025')
        self.check(setter('setMaxServicesPerTransaction', {'count': 16}), 'setMaxServicesPerTransaction(16) is applied')
        r = [refused(node, width_text % 16, peers, peers) for node in (a, b)]
        trace, error = nest(a, 2, peers)
        self.check(r == [None, None] and error is None,
                   'with the limit at 16 it fails on both nodes (%r), and one over 2 copies is applied (error %r)' % (r, error))

        self.say('call-limits: the nodes are in step')
        self.wait_blocks(a, 4)
        def follower_counts():
            # (A refusal is answered by the follower itself: it says what it counts.)
            self.wait_blocks(b, 1)
            try:
                b.push_action('alice', 'nest', 'requireRuns', {'expected': applied + 1})
                return 'accepted %d' % (applied + 1)
            except psinode.TransactionError as e:
                return e.trace['error']
        counted = follower_counts()
        self.check(runs(a, applied) and 'runs=%d' % applied in counted,
                   'both nodes count %d applied calls (the follower: %s)' % (applied, counted[-40:]))
        num = min(self.head(a)['blockNum'], self.head(b)['blockNum'])
        ids = [node.get_block_header(num)['previous'] for node in (a, b)]
        self.check(ids[0] == ids[1], 'both nodes have the same chain at block %d' % num)
        faults = ['out of bounds', 'max depth exceeded', 'panicked']
        found = [(name, f) for name, text in (('a', self.node_log(a)), ('b', self.cpp_log(b))) for f in faults if f in text]
        self.check(not found, 'neither log has a fault%s' % ('' if not found else ': %r' % found))
        for node, name in ((a, 'node-a.log'), (b, 'node-b.log')):
            shutil.copyfile(node.logpath, os.path.join(out, 'logs', name))
        with open(os.path.join(out, 'report.json'), 'w') as f:
            json.dump({'checks': self.checks, 'report': self.report}, f, indent=1, sort_keys=True, default=str)

    # ---- phase: service-count (doc/consensus/service-count.md) ---------------

    def service_count_phase(self):
        """The service count of a transaction across the two nodes: a chain
        a C++ node produces is executed from its first block by a Rust node,
        and a chain a Rust node produces by a C++ node.

        The same transactions are pushed to each producer (TestService::
        Calls, the test package `Calls`: one service under 37 names that
        makes the calls a tree describes): the widest transaction the limit
        allows and one wider, which is refused; the widest with calls in RPC
        mode and in callback mode inside it; and in each of those modes as
        many services as the other modes' bound allows and one more, which
        is refused. What each producer allowed and refused, and with which
        words, must be equal. Then a node of the other kind, started on an
        empty database, executes every block of the chain: it must end on
        the producer's block, reject none, refuse the same transactions
        itself with the same words, and have the same rows."""
        scenario = 'service-count'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        width_text = 'service limit exceeded: at most %d services in one transaction'
        modes_text = 'exceeded maximum number of running services'
        limit = 20
        names = ['calls' + c for c in 'abcdefghijklmnopqrstuvwxyz'] + ['callsa' + c for c in 'abcdefghij']
        roots = ['callsa', 'callsb', 'callsc']

        def tree(root, own, mode=None, inside=0, write=True):
            """`root` calls own - 1 others; and, in `mode`, one that calls
            inside - 1 more: `inside` names in that mode."""
            def node(service, calls=(), mode='', write=False):
                return {'service': service, 'mode': mode, 'write': write, 'abort': False, 'calls': list(calls)}
            others = [n for n in names if n != root]
            calls = [node(n) for n in others[:own - 1]]
            if mode:
                rest = list(reversed(others))
                calls.append(node(rest[0], [node(n) for n in rest[1:inside]], mode=mode))
            return node(root, calls, write=write)

        refusal = {'rpc': 'service may not be called in subjective mode',
                   'callback': 'service may not be called in callback mode'}

        def unflagged(mode):
            return {'service': roots[0], 'mode': '', 'write': False, 'abort': False,
                    'calls': [{'service': 'accounts', 'mode': mode, 'write': False, 'abort': False, 'calls': []}]}

        def push(node, t):
            """None if applied, else the error."""
            self.wait_blocks(node, 1)
            try:
                node.push_action('alice', t['service'], 'run', {'node': t, 'rpc': False})
                return None
            except psinode.TransactionError as e:
                return e.trace['error']

        def writes(node, service):
            self.wait_blocks(node, 1)
            try:
                node.push_action('alice', service, 'requireWrites', {'expected': 0xffffffff})
                return 'accepted'
            except psinode.TransactionError as e:
                m = re.search(r'writes=\d+', e.trace['error'])
                return m.group(0) if m else e.trace['error'][-80:]

        def workload(a, who):
            """What the producer allowed and refused."""
            seen = {}
            self.step('%s: setMaxServicesPerTransaction(%d)' % (who, limit),
                      lambda: a.push_action('transact', 'transact', 'setMaxServicesPerTransaction', {'count': limit}), required=True)
            self.wait_blocks(a, 1)
            # The widest transaction the limit allows, and one wider
            most = 0
            error = None
            while most < len(names):
                error = push(a, tree(roots[0], most + 1))
                if error is not None:
                    break
                most += 1
            seen['most'] = most
            seen['one over'] = error and (width_text % limit in error)
            self.check(0 < most < limit and seen['one over'],
                       '%s: with the limit at %d a transaction may call %d of the test services; one more is refused: %r'
                       % (who, limit, most, (error or '')[-70:]))
            for mode in ('rpc', 'callback'):
                # At its limit, with five services in the other mode inside
                error = push(a, tree(roots[1], most, mode, 5))
                seen['at the limit with %s' % mode] = error
                self.check(error is None, '%s: at the limit, with a call in %s mode to 5 more services, it is applied (error %r)' % (who, mode, error))
                error = push(a, tree(roots[1], most + 1, mode, 5))
                seen['over the limit with %s' % mode] = error and (width_text % limit in error)
                self.check(seen['over the limit with %s' % mode], '%s: one over the limit, with the same call in %s mode, is refused by the limit' % (who, mode))
                # The other modes' bound: the most services in that mode
                inside = 0
                error = None
                while inside < len(names) - 2:
                    error = push(a, tree(roots[2], 1, mode, inside + 1, write=(mode == 'rpc')))
                    if error is not None:
                        break
                    inside += 1
                seen['most in %s' % mode] = inside
                seen['one over in %s' % mode] = error and (modes_text in error) and ('service limit exceeded' not in error)
                self.check(0 < inside < len(names) - 2 and seen['one over in %s' % mode],
                           '%s: a call in %s mode may reach %d services; one more is refused by the other modes\' bound: %r'
                           % (who, mode, inside, (error or '')[-60:]))
                # At that bound with the transaction at its limit
                error = push(a, tree(roots[1], most, mode, inside))
                seen['both at once in %s' % mode] = error
                self.check(error is None, '%s: at the limit and at the bound of %s mode at once, it is applied (error %r)' % (who, mode, error))
            # A call that changes the run mode names a service whose code
            # row does not allow that mode (gofractally/psibase#2416):
            # `accounts` has neither flag
            for mode in ('rpc', 'callback'):
                error = push(a, unflagged(mode))
                seen['unflagged in %s' % mode] = error and refusal[mode] in error
                self.check(seen['unflagged in %s' % mode],
                           '%s: a call in %s mode to a service whose code row does not allow it is refused: %r'
                           % (who, mode, (error or 'applied')[-60:]))
            self.wait_blocks(a, 3)
            seen['writes'] = [writes(a, r) for r in roots]
            return seen

        def replayed(producer, follower, who, seen, follower_log):
            """`follower`, of the other kind, has executed the producer's chain."""
            self.wait_blocks(producer, 2)
            target = self.head(producer)['blockNum']
            deadline = time.time() + 300
            while time.time() < deadline and (self.head(follower) or {'blockNum': 0})['blockNum'] < target:
                time.sleep(0.5)
            at = (self.head(follower) or {'blockNum': 0})['blockNum']
            self.check(at >= target, '%s executed the chain from its first block to block %d (the producer was at %d)' % (who, at, target))
            ids = [n.get_block_header(target)['previous'] for n in (producer, follower)]
            self.check(ids[0] == ids[1], '%s has the producer\'s chain at block %d' % (who, target))
            most = seen['most']
            # The follower answers a refusal itself
            error = push(follower, tree(roots[0], most + 1))
            self.check(error is not None and width_text % limit in error,
                       '%s itself refuses the transaction one over the limit with the same words: %r' % (who, (error or '')[-70:]))
            for mode in ('rpc', 'callback'):
                error = push(follower, tree(roots[2], 1, mode, seen['most in %s' % mode] + 1, write=False))
                self.check(error is not None and modes_text in error,
                           '%s itself refuses one over the bound of %s mode with the same words' % (who, mode))
            for mode in ('rpc', 'callback'):
                error = push(follower, unflagged(mode))
                self.check(error is not None and refusal[mode] in error,
                           '%s itself refuses a call in %s mode to a service whose code row does not allow it, with the same words' % (who, mode))
            theirs = [writes(follower, r) for r in roots]
            self.check(theirs == seen['writes'] and all(w.startswith('writes=') for w in theirs),
                       '%s has the rows the producer has (%s; the producer: %s)' % (who, theirs, seen['writes']))
            text = follower_log()
            bad = [line for line in text.splitlines()
                   if 'Consensus failure' in line or 'does not match' in line or 'panicked' in line
                   or re.search(r'\] \[(error|critical|fatal)\].*\[block\]', line)]
            self.check(not bad, '%s rejected no block%s' % (who, '' if not bad else ': %r' % bad[:3]))

        def start_of_block(producer, follower, who):
            """An objective callback that calls 26 services, with the limit
            at 17: the node's own transaction at the start of a block runs
            it and is not held to the limit, so blocks go on, on the
            producer and on the node that executes them; an ordinary
            transaction is held to it. (Last: nothing can be pushed
            afterwards.)"""
            others = [n for n in names if n != roots[0]][:25]
            node = {'service': roots[0], 'mode': '', 'write': False, 'abort': False,
                    'calls': [{'service': n, 'mode': '', 'write': False, 'abort': False, 'calls': []} for n in others]}
            import psibase
            raw = psinode.ChainPackContext(producer).pack_action_data(roots[0], psibase.MethodNumber.parse('run'), {'node': node, 'rpc': False})
            raw = raw.hex() if isinstance(raw, (bytes, bytearray)) else raw
            callback = {'type': 0, 'objective': True,
                        'action': {'sender': 'transact', 'service': roots[0], 'method': 'run', 'rawData': raw}}
            for method, args in (('setMaxServicesPerTransaction', {'count': 64}), ('addCallback', callback),
                                 ('setMaxServicesPerTransaction', {'count': 17})):
                self.wait_blocks(producer, 1)
                self.step('%s: %s' % (who, method), lambda: producer.push_action('transact', 'transact', method, args), required=True)
            self.wait_blocks(producer, 2)
            before = [self.head(n)['blockNum'] for n in (producer, follower)]
            errors = []
            for n in (producer, follower):
                try:
                    n.push_action('alice', roots[1], 'run', {'node': tree(roots[1], 1, write=False), 'rpc': False})
                    errors.append(None)
                except psinode.TransactionError as e:
                    errors.append(e.trace['error'])
            self.check(all(e is not None and width_text % 17 in e for e in errors),
                       '%s: with an objective callback that calls 26 services and the limit at 17, an ordinary transaction is refused by the limit on both nodes (%r)'
                       % (who, [(e or 'applied')[-60:] for e in errors]))
            self.wait_blocks(producer, 5)
            time.sleep(2)
            after = [self.head(n)['blockNum'] for n in (producer, follower)]
            self.check(all(y >= x + 4 for x, y in zip(before, after)),
                       '%s: blocks go on, each started by the node\'s own transaction, which runs the callback above the limit: the producer %d -> %d, the node that executes them %d -> %d'
                       % (who, before[0], after[0], before[1], after[1]))
            num = min(after)
            ids = [n.get_block_header(num)['previous'] for n in (producer, follower)]
            self.check(ids[0] == ids[1], '%s: both nodes have the same chain at block %d' % (who, num))

        def boot(a):
            self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)
            self.step('root uses auth-any',
                      lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
            self.step('install Calls',
                      lambda: a.install(sources=[os.path.join(self.build, 'test-packages')], packages=['Calls']), required=True)
            self.wait_blocks(a, 2)

        self.say('service-count: a C++ producer; a Rust node executes its chain')
        cluster = self.cluster(scenario + '-cpp')
        a = self.cpp_node(cluster, 'a')
        boot(a)
        seen_cpp = workload(a, 'the C++ producer')
        b = self.rs_producer(cluster, 'b', peers=[a.socketpath], producer=False)
        replayed(a, b, 'the Rust node', seen_cpp, lambda: self.node_log(b))
        start_of_block(a, b, 'the C++ producer')
        for node, name in ((a, 'cpp-producer.log'), (b, 'rs-follower.log')):
            shutil.copyfile(node.logpath, os.path.join(out, 'logs', name))
        code, took = self.sigterm(b)
        code, took = self.sigterm(a)

        self.say('service-count: a Rust producer; a C++ node executes its chain')
        cluster = self.cluster(scenario + '-rs')
        d = self.cpp_node(cluster, start=False)
        c = self.rs_producer(cluster, 'c', peers=[d.socketpath])
        boot(c)
        seen_rs = workload(c, 'the Rust producer')
        d.start()
        replayed(c, d, 'the C++ node', seen_rs, lambda: self.cpp_log(d))
        start_of_block(c, d, 'the Rust producer')
        for node, name in ((c, 'rs-producer.log'), (d, 'cpp-follower.log')):
            shutil.copyfile(node.logpath, os.path.join(out, 'logs', name))

        self.say('service-count: the two producers')
        differ = sorted(k for k in set(seen_cpp) | set(seen_rs) if seen_cpp.get(k) != seen_rs.get(k))
        self.check(not differ, 'the C++ producer and the Rust producer allowed and refused the same (%s)%s'
                   % (', '.join('%s: %s' % (k, seen_cpp[k]) for k in ('most', 'most in rpc', 'most in callback')),
                      '' if not differ else '; they differ in %r: %r' % (differ, [(seen_cpp.get(k), seen_rs.get(k)) for k in differ])))
        self.report['service_count'] = {'cpp': seen_cpp, 'rs': seen_rs}
        with open(os.path.join(out, 'report.json'), 'w') as f:
            json.dump({'checks': self.checks, 'report': self.report}, f, indent=1, sort_keys=True, default=str)

    # ---- phase: ui-events (gofractally/psibase#2389, gap 11) -----------------

    def ui_events_phase(self):
        """UI events a transaction at a time (UI-EVENTS.md).

        A Rust node produces (one producer, 1 s blocks) and a second Rust
        node follows it. A socket on each subscribes to a test service's
        events and to the block event. Transactions that each emit one
        public event are pushed to the producer at moments spread over the
        block interval, and every frame is kept with the time it was read.

        Checked on the producer: every event arrives, once, in the order
        of the transactions, in a frame of its own that names the block the
        transaction is in, before that block's own event and (the median)
        well before it; no reset. On the follower: the same stream, a frame
        per transaction as the received block is applied.

        Then, for comparison and for the numbers in UI-EVENTS.md, the same
        measurement on a Rust producer that delivers a block at a time
        (PSINODE_UI_EVENTS_DELIVERY=block: the node before gap 11) and on a
        C++ producer. (An abandoned block is not forced here: the cases are
        the unit tests of psinode-native/src/ui_event_stream.rs.)"""
        import ui_events_client as ev
        scenario = 'ui-events'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        count = self.args.events_count
        packages = ['Minimal', 'Explorer', 'TestUsers']
        subscription = [{'service': ev.EMITTER}, {'service': 'transact'}]
        results = {}

        def boot(node):
            self.step('boot %s' % packages, lambda: node.boot(packages=packages), required=True)
            self.step('install UiEmitter',
                      lambda: node.install(sources=[os.path.join(self.build, 'test-packages')], packages=['UiEmitter']),
                      required=True)
            self.step('install XEvents (local)', lambda: node.install_local(['XEvents']), required=True)
            self.wait_blocks(node, 2)

        def measure(name, node, others=()):
            """Pushes to `node` with a socket on it and on each of `others`;
            returns the timings of each socket."""
            listeners = [ev.Listener(n.socketpath) for n in (node,) + tuple(others)]
            try:
                for listener in listeners:
                    listener.subscribe(subscription)
                # (the service's code is compiled by the first transaction)
                ev.push_and_time(node, listeners, 3, name + '-warm')
                pushed = ev.push_and_time(node, listeners, count, name)
                found = []
                for which, listener in zip((name,) + tuple('%s-follower' % name for _ in others), listeners):
                    t = ev.timings(pushed, listener.snapshot())
                    t['summary'] = ev.summary(t['rows'])
                    t['closed'] = listener.closed
                    results[which] = {'summary': t['summary'], 'wrong': t['wrong'], 'transactions': len(pushed),
                                      'frames_of_one_event': sum(1 for r in t['rows'] if r['events_in_frame'] == 1)}
                    with open(os.path.join(out, 'timings-%s.json' % which), 'w') as f:
                        json.dump(t, f, indent=1)
                    self.say('  %s: %s' % (which, json.dumps(t['summary'], sort_keys=True)))
                    found.append(t)
                return found
            finally:
                for listener in listeners:
                    listener.close()

        def median(t, name):
            return t['summary'][name].get('median')

        self.say('ui-events: a Rust producer and a Rust follower, a transaction at a time')
        cluster = self.cluster(scenario)
        # (The budget after which a node closes the sockets that have
        # something waiting, 50 ms by default, is not what is tested here,
        # and a busy machine goes over it.)
        patient = ['--socket-lag-budget', '2000']
        # (A transaction at a time, the node's default, said outright.)
        each = {'PSINODE_UI_EVENTS_DELIVERY': 'transaction'}
        a = self.rs_producer(cluster, 'a', extra=patient, env=each)
        boot(a)
        f = self.rs_producer(cluster, 'f', peers=[a.socketpath], producer=False, extra=patient, env=each)
        self.step('the follower has the chain', lambda: self.wait_head(f, self.head(a)['blockNum'], timeout=300), required=True)
        measured = self.step('push %d transactions' % count, lambda: measure('rs', a, (f,)), required=True)
        on_producer, on_follower = measured
        rows = on_producer['rows']
        self.check(len(rows) == count and not on_producer['wrong'],
                   'the producer\'s socket was sent every event once, in the order of the transactions, each before its '
                   'block\'s own event, with no reset (%d of %d; %s)' % (len(rows), count, on_producer['wrong'][:5] or 'nothing wrong'))
        self.check(rows and all(r['events_in_frame'] == 1 for r in rows),
                   'every event came in a frame of its own: a frame per transaction (%d of %d; %d blocks held the %d transactions)'
                   % (sum(1 for r in rows if r['events_in_frame'] == 1), len(rows), len({r['block'] for r in rows}), len(rows)))
        gap = median(on_producer, 'event_to_block')
        self.check(gap is not None and gap > 100,
                   'an event is there before its block is the head: the median from the event\'s frame to the block\'s own '
                   'event is %s ms (a block at a time: about 0)' % gap)
        late = median(on_producer, 'answer_to_event')
        self.check(late is not None and late < 250,
                   'the event of a transaction does not arrive after the answer to its push, which waits until its block is '
                   'the head (wait_for=block): the median from the answer to the event is %s ms' % late)
        rows = on_follower['rows']
        self.check(len(rows) == count and not on_follower['wrong'],
                   'the follower\'s socket was sent every event once, in order, each before its block\'s own event, with no '
                   'reset (%d of %d; %s)' % (len(rows), count, on_follower['wrong'][:5] or 'nothing wrong'))
        self.check(rows and all(r['events_in_frame'] == 1 for r in rows),
                   'on the follower every event came in a frame of its own, as the received block was applied (%d of %d)'
                   % (sum(1 for r in rows if r['events_in_frame'] == 1), len(rows)))
        blocks = {}
        for r in on_producer['rows']:
            blocks[r['text']] = r['block']
        differ = [r['text'] for r in on_follower['rows'] if blocks.get(r['text']) != r['block']]
        self.check(not differ, 'the two nodes name the same block for every event (%d differ)' % len(differ))
        for node, name in ((a, 'rs-producer.log'), (f, 'rs-follower.log')):
            shutil.copyfile(node.logpath, os.path.join(out, 'logs', name))
        self.sigterm(f)
        self.sigterm(a)

        if not self.args.events_no_compare:
            self.say('ui-events: for comparison, a Rust producer that delivers a block at a time (the node as it was)')
            cluster = self.cluster(scenario + '-block')
            b = self.rs_producer(cluster, 'b', extra=patient, env={'PSINODE_UI_EVENTS_DELIVERY': 'block'})
            boot(b)
            (per_block,) = self.step('push %d transactions' % count, lambda: measure('rs-per-block', b), required=True)
            gap = median(per_block, 'event_to_block')
            self.check(len(per_block['rows']) == count and not per_block['wrong'] and gap is not None and gap < 100,
                       'a block at a time: every event, in order, with its block (%s; the median from the event to the '
                       'block\'s own event is %s ms)' % (per_block['wrong'][:5] or 'nothing wrong', gap))
            shutil.copyfile(b.logpath, os.path.join(out, 'logs', 'rs-per-block.log'))
            self.sigterm(b)

            self.say('ui-events: for comparison, a C++ producer')
            cluster = self.cluster(scenario + '-cpp')
            c = self.cpp_node(cluster, 'c', extra_args=patient)
            boot(c)
            (cpp,) = self.step('push %d transactions' % count, lambda: measure('cpp', c), required=True)
            self.check(len(cpp['rows']) == count,
                       'the C++ node was measured the same way (%d of %d events; what its stream did that the checks above '
                       'would not allow: %s)' % (len(cpp['rows']), count, cpp['wrong'][:5] or 'nothing'))
            shutil.copyfile(c.logpath, os.path.join(out, 'logs', 'cpp-producer.log'))
            self.sigterm(c)

        self.report['ui_events'] = results
        with open(os.path.join(out, 'report.json'), 'w') as f_:
            json.dump({'checks': self.checks, 'report': self.report}, f_, indent=1, sort_keys=True, default=str)

    # ---- phase: produce-dev (plan T23) ---------------------------------------

    def produce_dev_phase(self):
        """`psibase boot` with the dev packages (no package named: the 70
        of DevDefault) and `--block-key`, against a Rust producer that was
        started with `--key`, and against a C++ producer started the same
        way; a C++ node follows each. Then the same psibase commands
        against both, and their exit statuses compared. (On the dev chain
        `root` does not use auth-any: commands that need its authorization
        are refused by the chain, on both.)"""
        scenario = 'produce-dev'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        source = '--package-source=' + os.path.join(self.build, 'share', 'psibase', 'packages')

        def run(kind):
            cluster = self.cluster('%s-%s' % (scenario, kind))
            keyfile = os.path.join(self.work, '%s-%s.key' % (scenario, kind))
            r = subprocess.run([self.psibase, 'key', 'generate'], capture_output=True, text=True, timeout=30, check=True)
            wif = r.stdout.strip().split()[-1]
            with open(keyfile, 'w') as f:
                f.write(wif + '\n')
            b = self.cpp_node(cluster)
            if kind == 'rust':
                a = self.rs_producer(cluster, 'a', peers=[b.socketpath], extra=['--key', wif])
            else:
                a = self.cpp_node(cluster, 'a', extra_args=['--key', wif])
                b.connect(a)
            results = []
            t = time.time()
            r = subprocess.run([self.psibase, 'boot'] + a.node_args() + ['-p', 'a', '--block-key', keyfile],
                               capture_output=True, text=True, timeout=900)
            self.check(r.returncode == 0, '%s producer: `psibase boot -p a --block-key <key>` with the dev packages: exit %d in %.0f s%s'
                       % (kind, r.returncode, time.time() - t, '' if r.returncode == 0 else ' ' + (r.stdout + r.stderr)[-300:]))
            # `psibase boot` returns when the node has taken the boot
            # transactions; a C++ node is still applying them then. Wait
            # until the list of installed packages has stopped growing.
            count, since = -1, time.time()
            deadline = time.time() + 300
            while time.time() < deadline:
                try:
                    n = len(a.graphql('packages', '{ installed(first: 200) { edges { node { name } } } }')['installed']['edges'])
                except Exception:
                    n = 0
                if n != count:
                    count, since = n, time.time()
                elif n > 0 and time.time() - since > 6:
                    break
                time.sleep(1)
            results.append(('packages installed', count, ''))
            self.note('%s producer: %d packages installed %.0f s after the boot command started' % (kind, count, time.time() - t))
            # The producers' queries answer an account that is signed in:
            # the producer's own, which a boot with a block key alone
            # leaves open (auth-any).
            # A seat's key names its code by the 32 bytes of the code's
            # hash; under which account the chain's record lists that
            # code is asked of the record (`codeAccount`; a query's text
            # gives bytes as hex digits).
            from services import Transact
            token = Transact(a).login('a')
            seat = a.graphql('producers', '{ network { producers { account keyVerifier } } }',
                             token=token)['network']['producers'][0]
            checker = a.graphql('producers', '{ codeAccount(hash: "%s") }' % bytes(seat['keyVerifier']).hex().upper(),
                                token=token)['codeAccount']
            self.check(checker == 'verify-k1',
                       '%s producer: the chain has the block signing key (%s)' % (kind, checker))

            def cli(what, argv):
                r = a.run_psibase(argv, check=False, capture_output=True, text=True)
                lines = [line.strip() for line in (r.stdout + r.stderr).splitlines() if line.strip()]
                last = lines[-1] if lines and r.returncode else ''
                results.append((what, r.returncode, last))
                self.note('%s producer: psibase %s: exit %d %s' % (kind, what, r.returncode, last[:160]))
            cli('create an account', ['create'] + a.node_args() + ['-i', 'frankcli'])
            cli('create an account with a key', ['create'] + a.node_args() + ['-k', keyfile, 'gracecli'])
            cli('install Kvtests', ['install', '-y'] + a.node_args() + [source, 'Kvtests'])
            cli('list', ['list'] + a.node_args())
            actions = os.path.join(self.work, '%s-%s-transfer.json' % (scenario, kind))
            with open(actions, 'w') as f:
                # (the dev chain's own token is 1; 9999 is nobody's)
                json.dump([{'sender': 'a', 'service': cc.SERVICE, 'method': 'transfer',
                            'data': cc.transfer_args('a', 'frankcli', 9999, 100, 'cli')}], f)
            cli('push (a transfer of a token that does not exist)', ['push'] + a.node_args() + [actions])
            time.sleep(3)
            target = self.head(a)['blockNum']
            try:
                self.wait_head(b, target, timeout=300)
            except Exception as e:
                self.note(str(e)[:200])
            hb = self.head(b)
            self.check(hb is not None and hb['blockNum'] >= target,
                       '%s producer: the C++ follower is at block %s (the producer was at %d)' % (kind, hb and hb['blockNum'], target))
            lines = self.cpp_complaints(b)
            self.check(not lines, '%s producer: the C++ follower logged nothing above info (%d lines)' % (kind, len(lines)))
            for line in lines[:5]:
                self.note(line[:260])
            signed = len(re.findall(r'Validated block', self.cpp_log(b)))
            self.note('%s producer: the C++ follower validated %d blocks with transactions' % (kind, signed))
            if kind == 'rust':
                code, took = self.sigterm(a)
                a.session.close()
                self.check(code == 0 and took < 5, 'the Rust producer stopped on SIGTERM with status %s in %.2f s' % (code, took))
            else:
                a.shutdown()
            self.stable_head(lambda: self.head(b), seconds=2, timeout=30)
            b.shutdown()
            if kind == 'rust':
                dump_a = os.path.join(out, 'a.statedump')
                self.rs_dump_dir(a.dir, dump_a)
                dump_b = os.path.join(out, 'b.statedump')
                self.tester_statedump(b.dir, dump_b)
                ok, rows, text = self.compare_dumps('the Rust producer of the dev chain against its C++ follower', dump_b, dump_a)
                self.check(ok, text)
                for path in (dump_a, dump_b):
                    os.remove(path)
            self.save('%s-%s' % (scenario, kind), cluster, [])
            return results
        rust = run('rust')
        cpp = run('cpp')
        self.check([(r[0], r[1]) for r in rust] == [(c[0], c[1]) for c in cpp],
                   'every psibase command had the same outcome against the Rust producer and against the C++ producer: %s'
                   % [(r[0], r[1]) for r in rust])
        self.check([r[2] for r in rust] == [c[2] for c in cpp], 'and the same last line of output where it failed: %s' % [r[2][-70:] for r in rust if r[2]])
        self.report['dev'] = {'rust': rust, 'cpp': cpp}

    # ---- phases: produce-cft, produce-bft (plan T24, T25) --------------------

    def stop_node(self, node):
        """Stops a producer: a Rust node with SIGTERM, a C++ node through
        x-admin."""
        if getattr(node, 'is_rust', False):
            code, took = self.sigterm(node)
            node.session.close()
            if code != 0:
                raise Exception('%s exited with status %s' % (node.hostname, code))
        else:
            node.shutdown()

    def start_node(self, node, hub, dialers=(), targets=()):
        """Starts a node again. A Rust node dials its `--peer`s itself. A
        C++ node is told to dial (`POST /connect`, as the C++ tests
        connect nodes): the hub if there is one, and its `targets` (in a
        mesh). The running nodes that dial this one (`dialers`: in a mesh
        by the plan of the mesh; with a hub the Rust producers, which have
        every C++ node as `--peer`) are told to do so now: x-peers dials a
        `--peer` that went away again at once, which fails while the node
        is down, and then only after 30 s (and 60 s, ...), and a
        connection made with `POST /connect` not at all. (Until the Rust
        node's peers were x-peers' its own connector tried every second,
        and these phases relied on that.)"""
        node.start()
        pairs = [(other, node) for other in dialers]
        if not getattr(node, 'is_rust', False):
            if hub is not None:
                node.connect(hub)
            pairs += [(node, other) for other in targets]
        for d, acc in pairs:
            if self.running(d) and self.running(acc):
                try:
                    d.connect(acc)
                except Exception as e:
                    self.note('%s could not connect to %s: %s' % (d.hostname, acc.hostname, str(e)[:160]))

    def running(self, node):
        child = getattr(node, 'child', None)
        return child is not None and child.poll() is None

    def mixed_cluster(self, scenario, sets, kill_restart=False, mesh=False, crash_points=()):
        """Rust and C++ producers in one producer set.

        mesh=True (the phases `produce-cft-mesh`, `produce-bft-mesh`):
        there is no hub. Every two producers are direct neighbours, each
        pair by one connection whose direction is fixed by the order of
        the names (see `dials` below), so that C++ nodes dial Rust nodes,
        Rust nodes dial C++ nodes, Rust dials Rust and C++ dials C++. A
        Rust dialler has the other as `--peer`; a C++ dialler is told with
        `POST /connect`, as the C++ tests connect nodes (a C++ node with
        `--peer`s that are up may not shut down: NOTES.md, "In the C++",
        and the leaders are stopped and restarted here). What the hub was looked at for
        (the head, the leader, the reference chain and state) is looked at
        on the running node with the highest head, and at the end on the
        first C++ producer.

        Without mesh:

        A C++ node that does not produce is the hub: every producer is
        connected to it (the Rust producers dial it and every C++ producer;
        they have no listener, so two Rust producers reach each other
        through the hub). The chain is booted by the first Rust producer.
        `sets`: the consensus configurations to go through, each
        (algorithm, [node names], how many leaders to stop); in each the
        leader is stopped (an election or a view change), the others must
        go on, and it is restarted. kill_restart: in every BFT set a Rust
        producer that does not lead is killed with SIGKILL and restarted.
        crash_points: the algorithms ('cft', 'bft') in whose sets a Rust
        producer is killed right after it has signed (a vote in CFT; a
        prepare, then a commit in BFT) and restarted; what its consensus
        record gives back is compared with what it had signed."""
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        names = []
        for _, which, _ in sets:
            for name in which:
                if name not in names:
                    names.append(name)
        nodes = {}
        kind_of = lambda name: 'Rust' if name.startswith('r') else 'C++'   # noqa: E731
        dials = {name: [] for name in names}        # name -> the names it dials
        dialled_by = {name: [] for name in names}   # name -> the names that dial it
        windows = []   # (from, to, node name): a node was stopped or killed, until it was back
        if mesh:
            hub = None
            for i, x in enumerate(names):
                for j in range(i + 1, len(names)):
                    y = names[j]
                    d, acc = (x, y) if (i + j) % 2 == 1 else (y, x)
                    dials[d].append(acc)
                    dialled_by[acc].append(d)
            socket_of = {name: os.path.join(cluster.dir, name, 'socket') for name in names}
            for name in names:
                if name.startswith('c'):
                    nodes[name] = self.cpp_node(cluster, name)
                else:
                    nodes[name] = self.rs_producer(cluster, name, peers=[socket_of[n] for n in dials[name]])
            # A Rust node started before one it dials failed that dial and
            # would try again in 30 s: told to connect now, like the C++
            # diallers.
            time.sleep(2)

            def connected(d, acc):
                try:
                    return any(e['outgoing'] and socket_of[acc] in e['urls'] for e in self.cpp_peers(nodes[d]))
                except Exception:
                    return False
            for d in names:
                for acc in dials[d]:
                    if not connected(d, acc):
                        self.step('%s connects to %s' % (d, acc), lambda d=d, acc=acc: nodes[d].connect(nodes[acc]))
            deadline = time.time() + 30
            missing = None
            while time.time() < deadline:
                missing = [(d, acc) for d in names for acc in dials[d] if not connected(d, acc)]
                if not missing:
                    break
                time.sleep(1)
            by_kind = {}
            for d in names:
                for acc in dials[d]:
                    key = '%s dials %s' % (kind_of(d), kind_of(acc))
                    by_kind[key] = by_kind.get(key, 0) + 1
            self.report['mesh'] = {'dials': dials, 'by_kind': by_kind}
            self.check(not missing and len(by_kind) == 4,
                       'mesh: %d producers, every pair one direct connection (%d), no hub: %s%s'
                       % (len(names), sum(by_kind.values()), ', '.join('%s x%d' % kv for kv in sorted(by_kind.items())),
                          '' if not missing else '; NOT connected: %s' % missing))
            ref = nodes[[n for n in names if n.startswith('c')][0]]
            everyone = [nodes[n] for n in names]
        else:
            hub = self.cpp_node(cluster)
            for name in names:
                if name.startswith('c'):
                    nodes[name] = self.cpp_node(cluster, name)
                    nodes[name].connect(hub)
                    # The C++ producers are neighbours of each other too.
                    for other in nodes.values():
                        if other is not nodes[name]:
                            nodes[name].connect(other)
            for name in names:
                if name.startswith('r'):
                    nodes[name] = self.rs_producer(cluster, name, peers=[hub.socketpath] + [nodes[n].socketpath for n in names if n.startswith('c')])
            for name in names:
                if name.startswith('c'):
                    dialled_by[name] = [n for n in names if n.startswith('r')]
            ref = hub
            everyone = [hub] + [nodes[n] for n in names]
        cpp_sockets = [nodes[n].socketpath for n in names if n.startswith('c')]
        boot = nodes[sets[0][1][0]]

        def view():
            """The node the chain is looked at on: the hub; in a mesh the
            running node with the highest head."""
            if hub is not None:
                return hub
            best, best_num = None, -1
            for n in everyone:
                if self.running(n):
                    h = self.head(n)
                    if h is not None and h['blockNum'] > best_num:
                        best, best_num = n, h['blockNum']
            return best

        def vhead():
            n = view()
            return self.head(n) if n is not None else None

        def wait_view_blocks(n, timeout):
            start = vhead()
            target = (start['blockNum'] if start else 0) + n
            deadline = time.time() + timeout
            while time.time() < deadline:
                h = vhead()
                if h is not None and h['blockNum'] >= target:
                    return h
                time.sleep(0.5)
            raise TimeoutError('no node reached block %d' % target)

        def restart(node):
            self.start_node(node, hub, [nodes[n] for n in dialled_by.get(node.hostname, [])],
                            [nodes[n] for n in dials.get(node.hostname, [])])
            for i, (t0, t1, name) in enumerate(windows):
                if name == node.hostname and t1 is None:
                    windows[i] = (t0, time.time(), name)
        self.say('%s: %s boots the chain' % (scenario, boot.hostname))
        self.step('boot', lambda: boot.boot(packages=['Minimal', 'Explorer', 'AuthSig']), required=True)
        self.step('root uses auth-any',
                  lambda: boot.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        for n in everyone:
            self.step('%s syncs' % n.hostname, lambda n=n: self.wait_head(n, self.head(boot)['blockNum'], timeout=120), required=True)
        pairings = {}   # 'Rust -> C++' etc.: transactions pushed to a producer that was not the leader, applied
        auth = {name: {'name': name, 'auth': self.new_key(nodes[name])} for name in names}
        counter = [0]
        terms = []
        import random
        rng = random.Random(self.args.seed or int(time.time()))

        def leader():
            """The node that produced the head block (the hub's; in a mesh
            the highest head's)."""
            h = vhead()
            return nodes.get(h['producer']) if h else None

        def some_producer(which):
            """A running producer of the set to push to: the leader if it runs."""
            lead = leader()
            if lead is not None and self.running(lead):
                return lead
            for name in which:
                if self.running(nodes[name]):
                    return nodes[name]

        def account(on, tag):
            counter[0] += 1
            return self.step('new account %s%d through %s' % (tag, counter[0], on.hostname),
                             lambda: self.push_account(on, counter[0], tag))

        def blocks(n, tag, timeout=150):
            ok = self.step('blocks: %s' % tag, lambda: wait_view_blocks(n, timeout)) is not None
            h = vhead()
            if h:
                terms.append((tag, h['blockNum'], h['term'], h['producer'], h['commitNum']))
            return ok

        def producers(algorithm, which, on):
            def change():
                last = None
                for _ in range(10):
                    try:
                        on.set_producers([auth[n] for n in which], algorithm=algorithm)
                        break
                    except psinode.TransactionError as e:
                        last = e
                        time.sleep(2)
                else:
                    raise last
                if hub is not None:
                    hub.wait(predicates.producers_are(which), timeout=120)
                else:
                    deadline = time.time() + 120
                    cond = predicates.producers_are(which)
                    while True:
                        try:
                            if cond(view()):
                                break
                        except Exception:
                            pass
                        if time.time() > deadline:
                            raise TimeoutError()
                        time.sleep(1)
                return True
            return self.step('%s with %s' % (algorithm, ', '.join(which)), change)

        def irreversible_advances(tag, which):
            """The commit index of every running node of the set passes the
            hub's current head."""
            target = vhead()['blockNum']
            watched = ([hub] if hub is not None else []) + [nodes[x] for x in which]

            def wait():
                deadline = time.time() + 120
                behind = None
                while time.time() < deadline:
                    behind = [n for n in watched if self.running(n)
                              and (self.head(n) or {'commitNum': 0})['commitNum'] < target]
                    if not behind:
                        return True
                    time.sleep(1)
                raise TimeoutError('commitNum below %d on %s' % (target, [n.hostname for n in behind]))
            self.check(self.step('irreversibility: %s' % tag, wait) is not None,
                       '%s: block %d became irreversible on %severy running producer' % (tag, target, 'the hub and on ' if hub is not None else ''))

        crashes = []

        def log_size(node):
            try:
                return os.path.getsize(node.logpath)
            except OSError:
                return 0

        def log_from(node, offset):
            with open(node.logpath, errors='replace') as f:
                f.seek(offset)
                return f.read()

        def arm(victim, what):
            """Restarts a Rust producer with the crash point: it kills
            itself (SIGKILL) 150 ms after it has signed and queued its
            n-th message of that kind."""
            if self.running(victim):
                self.stop_node(victim)
            victim.env['PSINODE_RS_CRASH_AFTER'] = what
            offset = log_size(victim)
            self.start_node(victim, hub)
            return offset

        def died(victim, timeout):
            """Waits for the armed producer to be killed by its crash point."""
            try:
                victim.child.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                return False
            victim.session.close()
            victim.env['PSINODE_RS_CRASH_AFTER'] = None
            # (SIGABRT: what the crash point does if it could not start
            # `kill`, on a machine that is out of processes. No destructor
            # and no flush either.)
            return victim.child.returncode in (-signal.SIGKILL, -signal.SIGABRT)

        def must_die(victim, timeout):
            if not died(victim, timeout):
                raise Exception('%s was not killed by its crash point' % victim.hostname)
            return True

        def restored(text):
            """The "Restored consensus record" line of a start."""
            m = re.search(r'\]: Restored consensus record of (\S+): term=(\d+) voted for=(\S*) confirmed=([0-9A-F]{64}) prepared=([0-9A-F]{64})', text)
            return m and {'term': int(m.group(2)), 'voted_for': m.group(3), 'confirmed': m.group(4), 'prepared': m.group(5)}

        def crash_after_signing(label, which, kind, n=3):
            """BFT: a Rust producer is killed right after its n-th prepare
            (or commit) of a life and restarted. From its log: the block it
            signed last is the block its record gives back."""
            lead = leader()
            rust = [nodes[x] for x in which if x.startswith('r')]
            victims = [v for v in rust if v is not lead] or rust
            if not victims:
                return
            victim = victims[0]
            tag = '%s: %s killed after its %s %d' % (label, victim.hostname, kind, n)
            offset = arm(victim, '%s:%d' % (kind, n))
            killed = self.step('%s: the crash point fires' % tag, lambda: must_die(victim, 180)) is not None
            first_life = log_from(victim, offset)
            signed = re.findall(r'\]: Signed (prepare|commit): term=(\d+) id=([0-9A-F]{64})', first_life)
            fired = 'Crash point: SIGKILL' in first_life
            if not killed and self.running(victim):
                victim.env['PSINODE_RS_CRASH_AFTER'] = None
                self.stop_node(victim)
            offset = log_size(victim)
            self.step('restart %s after its crash point' % victim.hostname, lambda: self.start_node(victim, hub), required=True)
            ok = blocks(4, '%s, restarted' % tag)
            caught = self.step('%s catches up after its crash point' % victim.hostname,
                               lambda: self.wait_head(victim, self.head(hub)['blockNum'], timeout=180)) is not None
            record = restored(log_from(victim, offset))
            # The best block it prepared or committed: the last it signed
            # for (they are signed in the order of the chain).
            last = signed[-1] if signed else None
            best = max(((int(t), int(i[:8], 16), i) for _, t, i in signed), default=None)
            crashes.append({'set': label, 'node': victim.hostname, 'after': '%s %d' % (kind, n), 'killed': killed and fired,
                            'last_signed': last, 'restored': record})
            self.check(killed and fired and best is not None and record is not None
                       and record['confirmed'] == best[2] and record['term'] >= best[0] and ok and caught,
                       '%s (SIGKILL 150 ms later; the last block it signed for: %s of term %s); restarted, its record gave back term %s and that block as confirmed; the chain went on and it caught up'
                       % (tag, best and best[2][:16], best and best[0], record and record['term']))
            irreversible_advances('%s, restarted' % tag, which)

        def kill_cpp_producer(label, which):
            """BFT, with a C++ node that keeps a consensus record
            (--cpp-kill): a C++ producer that does not lead is killed with
            SIGKILL at a random moment of a round and restarted. It has no
            crash point and does not log what it signs, so its record is
            compared with what the other nodes received from it: the block
            its record gives back as confirmed is the last block they saw
            it prepare or commit, or a later one."""
            lead = leader()
            victims = [nodes[x] for x in which if x.startswith('c') and nodes[x] is not lead and self.running(nodes[x])]
            if not victims:
                return
            victim = victims[0]
            tag = '%s: the C++ producer %s killed mid-round' % (label, victim.hostname)
            time.sleep(rng.uniform(0.0, 1.0))
            victim.child.kill()
            victim.child.wait()
            seen = []
            for other in everyone:
                if other is not victim:
                    seen += re.findall(r'Received message: (?:prepare|commit): id=([0-9A-F]{64}) producer=%s\b' % victim.hostname,
                                       self.node_log(other))
            last = max(seen, key=lambda i: int(i[:8], 16)) if seen else None
            offset = log_size(victim)
            self.step('restart %s after SIGKILL' % victim.hostname, lambda: self.start_node(victim, hub), required=True)
            ok = blocks(4, '%s, restarted' % tag)
            caught = self.step('%s catches up after SIGKILL' % victim.hostname,
                               lambda: self.wait_head(victim, self.head(hub)['blockNum'], timeout=180)) is not None
            record = restored(log_from(victim, offset))
            crashes.append({'set': label, 'node': victim.hostname, 'after': 'SIGKILL mid-round', 'killed': True,
                            'last_signed': last, 'restored': record})
            good = record is not None and last is not None and (
                record['confirmed'] == last or int(record['confirmed'][:8], 16) > int(last[:8], 16))
            self.check(good and ok and caught,
                       '%s (the last block the others saw it sign for: %s, block %s); restarted, its record gave back term %s and block %s (%s) as confirmed; the chain went on and it caught up'
                       % (tag, last and last[:16], last and int(last[:8], 16), record and record['term'],
                          record and int(record['confirmed'][:8], 16), record and record['confirmed'][:16]))
            irreversible_advances('%s, restarted' % tag, which)

        def crash_after_voting(label, which):
            """CFT: a Rust producer is killed right after its first vote of
            a life (for a candidate, or for itself when it asks for votes)
            and restarted. From its log: the vote is the vote its record
            gives back."""
            rust = [nodes[x] for x in which if x.startswith('r')]
            if not rust:
                return
            lead = leader()
            victims = [v for v in rust if v is not lead] or rust
            victim = victims[0]
            tag = '%s: %s killed after its first vote' % (label, victim.hostname)
            offset = arm(victim, 'vote:1')
            # Its own restart can already cause an election (it was the
            # leader). Otherwise the leader is stopped, so that there is one.
            stopped = None
            killed = died(victim, 15)
            if not killed and self.running(victim):
                stopped = leader()
                if stopped is victim or stopped is None or not self.running(stopped):
                    stopped = next((nodes[x] for x in which if nodes[x] is not victim and self.running(nodes[x])), None)
                if stopped is not None:
                    self.step('%s: stop the leader %s, for an election' % (tag, stopped.hostname), lambda: self.stop_node(stopped), required=True)
                killed = self.step('%s: the crash point fires' % tag, lambda: must_die(victim, 120)) is not None
            first_life = log_from(victim, offset)
            votes = re.findall(r'\]: Signed vote: term=(\d+) candidate=(\S+) granted=true', first_life)
            fired = 'Crash point: SIGKILL' in first_life
            if not killed and self.running(victim):
                victim.env['PSINODE_RS_CRASH_AFTER'] = None
                self.stop_node(victim)
            offset = log_size(victim)
            self.step('restart %s after its crash point' % victim.hostname, lambda: self.start_node(victim, hub), required=True)
            ok = blocks(4, '%s, restarted' % tag)
            if stopped is not None:
                self.step('restart %s' % stopped.hostname, lambda: self.start_node(stopped, hub), required=True)
                self.step('%s catches up' % stopped.hostname,
                          lambda: self.wait_head(stopped, self.head(hub)['blockNum'], timeout=180))
            caught = self.step('%s catches up after its crash point' % victim.hostname,
                               lambda: self.wait_head(victim, self.head(hub)['blockNum'], timeout=180)) is not None
            record = restored(log_from(victim, offset))
            last = votes[-1] if votes else None
            crashes.append({'set': label, 'node': victim.hostname, 'after': 'vote 1', 'killed': killed and fired,
                            'last_signed': last, 'restored': record})
            # The record holds the term of the vote or a later one (the
            # node can have seen a later term in its last 150 ms); if it is
            # the term of the vote, it holds that vote.
            same = record is not None and last is not None and (
                record['term'] > int(last[0]) or (record['term'] == int(last[0]) and record['voted_for'] == last[1]))
            self.check(killed and fired and same and ok and caught,
                       '%s (SIGKILL 150 ms later; it had voted for %s in term %s); restarted, its record gave back term %s, voted for %s; a leader was elected, the chain went on and it caught up'
                       % (tag, last and last[1], last and last[0], record and record['term'], record and record['voted_for']))
            irreversible_advances('%s, restarted' % tag, which)

        self.step('setSnapTime 2',
                  lambda: boot.push_action('transact', 'transact', 'setSnapTime', {'seconds': 2}), required=True)
        elections = []
        kills = []
        for index, (algorithm, which, stops) in enumerate(sets):
            label = '%s[%s]' % (algorithm, ','.join(which))
            self.say('%s: producers %s' % (scenario, label))
            on = some_producer(sets[index - 1][1] if index else which) or boot
            self.check(producers(algorithm, which, on) is not None, 'the producers became %s (the change was pushed to %s)' % (label, on.hostname))
            self.check(blocks(4, label), '%s: blocks are produced' % label)
            account(some_producer(which), 'acc')
            irreversible_advances(label, which)
            # A transaction pushed to a producer that is not the leader is
            # forwarded to the leader (the producer socket of the services).
            # Only between neighbours: the C++ router drops an envelope
            # with a WasmProducerMessage that is for another producer
            # ("Wrong message type", shortest_path_routing.hpp:597-642),
            # and two Rust producers are not neighbours here (no listener).
            # In a mesh every two producers are neighbours: every pairing.
            def forwarded(label):
                lead = leader()
                lead_rust = getattr(lead, 'is_rust', False)
                others = [nodes[n] for n in which if nodes[n] is not lead and self.running(nodes[n])
                          and (mesh or not (lead_rust and getattr(nodes[n], 'is_rust', False)))]
                for other in (others if mesh else others[:2]):
                    before = leader()
                    ok = account(other, 'fwd') is not None
                    after = leader()
                    kind = 'Rust' if getattr(other, 'is_rust', False) else 'C++'
                    self.check(ok, '%s: a transaction pushed to %s (%s, not the leader; the leader was %s) was applied'
                               % (label, other.hostname, kind, lead and lead.hostname))
                    # Counted for a pairing only when the leader was the
                    # same node before and after, and not the node pushed to.
                    if ok and before is not None and before is after and before is not other:
                        key = '%s -> %s' % (kind, 'Rust' if getattr(before, 'is_rust', False) else 'C++')
                        pairings[key] = pairings.get(key, 0) + 1
            forwarded(label)
            # Stop the leader, twice where the set has both kinds, so that
            # a Rust leader and a C++ leader are each stopped once.
            stopped_kinds = set()
            if kill_restart and algorithm == 'bft':
                # SIGKILL a Rust producer that does not lead, at a random
                # moment of a round; it is restarted at once.
                lead = leader()
                victims = [nodes[n] for n in which if n.startswith('r') and nodes[n] is not lead and self.running(nodes[n])]
                if victims:
                    victim = victims[0]
                    time.sleep(rng.uniform(0.0, 1.0))
                    before = vhead()
                    victim.child.kill()
                    victim.child.wait()
                    victim.session.close()
                    windows.append((time.time() - 2, None, victim.hostname))
                    self.step('restart %s after SIGKILL' % victim.hostname, lambda: restart(victim), required=True)
                    ok = blocks(4, '%s after SIGKILL of %s' % (label, victim.hostname))
                    caught = self.step('%s catches up after SIGKILL' % victim.hostname,
                                       lambda: self.wait_head(victim, vhead()['blockNum'], timeout=180)) is not None
                    kills.append({'set': label, 'killed': victim.hostname, 'at': before and before['blockNum']})
                    self.check(ok and caught, '%s: %s was killed with SIGKILL at block %s mid-round and restarted; the chain went on and it caught up'
                               % (label, victim.hostname, before and before['blockNum']))
                    irreversible_advances('%s after SIGKILL of %s' % (label, victim.hostname), which)
            if algorithm == 'bft' and 'bft' in crash_points:
                crash_after_signing(label, which, 'prepare')
                crash_after_signing(label, which, 'commit')
            if algorithm == 'bft' and self.args.cpp_kill:
                kill_cpp_producer(label, which)
            if algorithm == 'cft' and 'cft' in crash_points:
                crash_after_voting(label, which)
            kinds_in_set = set(kind_of(n) for n in which)
            # In a mesh: until a leader of each kind the set has was
            # stopped (a new leader may be of the kind that was just
            # stopped: it is stopped too, at most two rounds more).
            for round_ in range(stops + 2 if mesh and stops else stops):
                lead = leader()
                if lead is None:
                    self.check(False, '%s: the head has no known producer' % label)
                    break
                kind = 'Rust' if getattr(lead, 'is_rust', False) else 'C++'
                if mesh:
                    if (stops == 1 and round_ >= 1) or (stops > 1 and stopped_kinds >= kinds_in_set):
                        break
                elif kind in stopped_kinds:
                    break
                stopped_kinds.add(kind)
                before = vhead()
                t = time.time()
                windows.append((t - 2, None, lead.hostname))
                self.step('stop the leader %s (%s)' % (lead.hostname, kind), lambda: self.stop_node(lead), required=True)
                ok = blocks(4, '%s without %s' % (label, lead.hostname))
                after = vhead()
                elections.append({'set': which, 'stopped': lead.hostname, 'kind': kind, 'term_before': before['term'],
                                  'term_after': after['term'], 'new_leader': after['producer'],
                                  'seconds': round(time.time() - t, 1)})
                self.check(ok and after['term'] > before['term'] and after['producer'] != lead.hostname,
                           '%s: the %s leader %s was stopped; term %d -> %d, the new leader is %s (%s), 4 more blocks after %.0f s'
                           % (label, kind, lead.hostname, before['term'], after['term'], after['producer'],
                              'Rust' if after['producer'].startswith('r') else 'C++', time.time() - t))
                account(some_producer(which), 'elc')
                irreversible_advances('%s without %s' % (label, lead.hostname), [n for n in which if nodes[n] is not lead])
                if mesh:
                    forwarded('%s without %s' % (label, lead.hostname))
                self.step('restart %s' % lead.hostname, lambda: restart(lead), required=True)
                self.step('%s catches up' % lead.hostname,
                          lambda: self.wait_head(lead, vhead()['blockNum'], timeout=180))
                blocks(3, '%s after %s is back' % (label, lead.hostname))
                if mesh:
                    forwarded('%s after %s is back' % (label, lead.hostname))
        self.report['elections'] = elections
        self.report['terms'] = terms
        self.report['sigkills'] = kills
        if mesh:
            self.report['forwarded_pairings'] = pairings
            want = ['C++ -> C++', 'C++ -> Rust', 'Rust -> C++', 'Rust -> Rust']
            self.check(all(pairings.get(k) for k in want),
                       'a transaction pushed to a producer that was not the leader was forwarded to the leader, its direct neighbour, and applied, in all four pairings (pushed to -> leader): %s'
                       % ', '.join('%s x%d' % (k, pairings.get(k, 0)) for k in want))
        self.report['crash_points'] = crashes

        # ---- the end ----
        on = some_producer(sets[-1][1])
        self.step('setSnapTime off',
                  lambda: on.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}))
        blocks(6, 'the end')
        failed_steps = [st for st in self.steps if not st['ok']]
        self.check(not failed_steps, 'every step ran (%d steps, %d failed)' % (len(self.steps), len(failed_steps)))
        for st in failed_steps[:8]:
            self.note('failed step: %s: %s' % (st['step'], st.get('error', '')[:300]))
        target = vhead()['blockNum']
        for n in everyone:
            try:
                self.wait_head(n, target, timeout=120)
            except Exception as e:
                self.note('%s: %s' % (n.hostname, str(e)[:200]))
        complaints = {n.hostname: self.cpp_complaints(n) for n in everyone if not getattr(n, 'is_rust', False)}
        # Every producer stops (while they stop, those still running may
        # elect a leader and produce a few more blocks, so they end on
        # different blocks). Then each is started again without a producer
        # name: nobody produces, every node fetches what it lacks through
        # the hub, and all of them end on one block.
        t_end = time.time()
        for n in [nodes[n] for n in names]:
            if self.running(n):
                self.stop_node(n)
        for n in [nodes[n] for n in names]:
            n.producer = None
            restart(n)
        windows.append((t_end - 2, time.time(), None))

        def converged():
            deadline = time.time() + 120
            since, last_heads = time.time(), None
            while time.time() < deadline:
                heads = [(self.head(n) or {}).get('blockNum') for n in everyone]
                if heads != last_heads:
                    last_heads, since = heads, time.time()
                elif len(set(heads)) == 1 and heads[0] is not None and time.time() - since >= 3:
                    return heads[0]
                time.sleep(0.5)
            raise TimeoutError('heads %s' % last_heads)
        end = self.step('every node, restarted without a producer name, reaches the same head', converged)
        self.check(end is not None, 'after every producer was stopped and restarted as a node that does not produce, all %d nodes are on block %s' % (len(everyone), end))
        for n in [nodes[n] for n in names]:
            if self.running(n):
                self.stop_node(n)
        if hub is not None:
            hub.shutdown()
        for child in self.children:
            self.stop(child)

        # ---- compare ----
        def ids_of(n):
            ids = {}
            for m in re.finditer(ACCEPTED, self.node_log(n), re.M):
                ids.setdefault(int(m.group(1)[:8], 16), set()).add(m.group(1))
            return ids

        def last_commit(n):
            commits = [int(m.group(2)) for m in re.finditer(COMMITTING, self.node_log(n), re.M)]
            return max(commits) if commits else 0
        # (`hub` in the names below: the reference node, which in a mesh
        # is the first C++ producer.)
        ref_name = 'the hub' if hub is not None else 'C++ node %s' % ref.hostname
        ids_hub = self.cpp_ids(ref)
        final = max(ids_hub)
        commit_hub = last_commit(ref)
        self.report['final'] = {'head': final, 'irreversible_hub': commit_hub, 'reference': ref.hostname}
        for n in everyone:
            if n is ref:
                continue
            ids = ids_of(n)
            c = last_commit(n)
            # What a node committed: every block up to its last "Committing
            # block" line. Blocks above it may have been on a fork.
            committed = [h for h in ids if h <= min(c, commit_hub) and h in ids_hub]
            differ = [h for h in committed if ids_hub[h] not in ids[h]]
            self.check(len(committed) > 0 and not differ,
                       '%s (%s): the %d blocks it committed and logged (up to %d) have the ids of the chain of %s%s'
                       % (n.hostname, 'Rust' if getattr(n, 'is_rust', False) else 'C++', len(committed), min(c, commit_hub), ref_name,
                          '' if not differ else '; first difference at block %d' % differ[0]))
            self.report.setdefault('committed', {})[n.hostname] = {'blocks': len(committed), 'irreversible': c}
        produced_by = {}
        for n in everyone:
            for num, ids in self.produced(n).items():
                if num in ids_hub and ids_hub[num] in ids:
                    produced_by[num] = n.hostname
        counts = {}
        for name in produced_by.values():
            counts[name] = counts.get(name, 0) + 1
        self.report['produced_in_final_chain'] = counts
        self.note('blocks of the final chain by producer: %s' % counts)
        self.check(any(name.startswith('r') for name in counts) and (any(name.startswith('c') for name in counts) or not cpp_sockets),
                   'blocks of the final chain were produced by Rust nodes and by C++ nodes: %s' % counts)

        # ---- state ----
        dump_hub = os.path.join(out, 'hub.statedump')
        self.tester_statedump(ref.dir, dump_hub)
        head_rows = self.head_of_dump(dump_hub)
        for n in everyone:
            if n is ref:
                continue
            path = os.path.join(out, n.hostname + '.statedump')
            try:
                if getattr(n, 'is_rust', False):
                    self.rs_dump_dir(n.dir, path)
                else:
                    self.tester_statedump(n.dir, path)
                ok, rows, text = self.compare_dumps('%s against %s' % (n.hostname, 'the C++ hub' if hub is not None else ref_name), dump_hub, path)
                if not ok and self.head_of_dump(path) != head_rows:
                    text += ' (the two stopped at different blocks)'
                self.check(ok, text)
                self.report.setdefault('rows', {})[n.hostname] = rows
            except Exception as e:
                self.check(False, 'state of %s: %s' % (n.hostname, str(e)[:300]))

        # ---- the logs ----
        for n in everyone:
            log = self.node_log(n)
            rust = getattr(n, 'is_rust', False)
            failures = len(re.findall(r'Consensus failure', log))
            verified = len(re.findall(r'Verified state checksum', log))
            self.check(failures == 0 and verified > 0,
                       '%s (%s): %d state checksums verified against the producers\' signatures, 0 consensus failures'
                       % (n.hostname, 'Rust' if rust else 'C++', verified))
            if not rust:
                restores = len(re.findall(r'Restored consensus record of ', log))
                if restores:
                    self.note('%s: its consensus record was read back at %d starts' % (n.hostname, restores))
                lines = complaints[n.hostname]
                p2p = [line for line in lines if '[p2p]' in line or '[peer ' in line or '[consensus]' in line or '[block]' in line or '[chain]' in line]
                # Known, and of the C++ router: an envelope that carries a
                # WasmProducerMessage (a forwarded pending transaction) for
                # another producer is dropped with "Wrong message type".
                # C++ producers cause it as Rust producers do.
                dropped = re.findall(r'Received message: to (\S+): wasm prod: producer=(\S+)\s*\n[^\n]*\[warning\][^\n]*Wrong message type', log)
                wrong = [line for line in p2p if 'Wrong message type' in line]
                # A peer that was killed with SIGKILL while this node was
                # writing to it: "Broken pipe", once per kill at most.
                # (On Linux the same moment reads "Connection reset by peer":
                # the killed process's socket still had unread data.)
                broken = [line for line in p2p
                          if line.rstrip().endswith(('Broken pipe', 'Connection reset by peer', 'End of file'))]
                if broken:
                    self.note('%s: %d "Broken pipe" or "Connection reset by peer" (%d producers were killed with SIGKILL or by a crash point)'
                              % (n.hostname, len(broken), len(kills) + len(crashes)))
                other_lines = [line for line in p2p if 'Wrong message type' not in line
                               and not (line in broken and len(broken) <= len(kills) + len(crashes))]
                # In a mesh the producers that are stopped, killed and
                # restarted are this node's direct peers: what the
                # transport says about a connection that broke or a dial
                # that failed while a peer was down (from its stop to 5 s
                # after it was back) is counted apart. Anything else, at
                # any time, is held against the run.
                link = []
                if mesh:
                    def link_line(line):
                        m = re.match(r'\[(\S+)\]', line)
                        t = parse_time(m.group(1)) if m else None
                        return (t is not None and re.search(TRANSPORT, line)
                                and any(t0 <= t <= (t1 or time.time()) + 5 for t0, t1, _ in windows))
                    link = [line for line in other_lines if link_line(line)]
                    other_lines = [line for line in other_lines if line not in link]
                    self.report.setdefault('link_lines', {})[n.hostname] = link[:60]
                from_cpp = sum(1 for _, sender in dropped if sender.startswith('c'))
                self.check(not other_lines and len(wrong) <= len(dropped),
                           'C++ node %s logged nothing above info about a peer, a block or consensus, except %d "Wrong message type" for forwarded-transaction and leave envelopes it does not route (%d of them from C++ producers, %d from Rust producers)%s; %d lines above info in all'
                           % (n.hostname, len(wrong), from_cpp, len(dropped) - from_cpp,
                              '' if not mesh else ' and %d lines of the transport about a peer that was stopped or killed at that moment' % len(link),
                              len(lines)))
                self.report.setdefault('wrong_message_type', {})[n.hostname] = {'from_cpp': from_cpp, 'from_rust': len(dropped) - from_cpp}
                for line in other_lines[:8]:
                    self.note('%s: %s' % (n.hostname, line[:300]))
            else:
                looked, silent = self.silent_connections(n)
                self.check(not silent, '%s: none of its %d peer connections that were open for 20 s or more went silent%s'
                           % (n.hostname, looked, '' if not silent else ': (start, peer, seconds open, messages received) %s' % silent[:6]))
                lines = [line for line in self.rs_complaints(n) if 'Could not open p2p connection' not in line]
                self.note('%s: %d lines above info (without failed dials)' % (n.hostname, len(lines)))
                for line in lines[:6]:
                    self.note('%s: %s' % (n.hostname, line[:300]))
                self.report.setdefault('rs_complaints', {})[n.hostname] = lines[:40]
                # Its votes: one candidate per term, over every start of
                # the node.
                voted = {}
                for m in re.finditer(r'\]: Signed vote: term=(\d+) candidate=(\S+) granted=true', log):
                    voted.setdefault(int(m.group(1)), set()).add(m.group(2))
                twice = sorted(t for t, c in voted.items() if len(c) > 1)
                if voted:
                    self.check(not twice, '%s voted in %d terms, never for two candidates in one term%s'
                               % (n.hostname, len(voted), '' if not twice else ': terms %s' % twice[:4]))
                    self.report.setdefault('signed', {}).setdefault(n.hostname, {})['vote'] = len(voted)
                restores = len(re.findall(r'\]: Restored consensus record of ', log))
                self.note('%s: its consensus record was read back at %d starts' % (n.hostname, restores))
                # What it signed: at most one block per height and term
                # (never two conflicting prepares or commits), over every
                # start of the node.
                for kind in ('prepare', 'commit'):
                    signed = {}
                    for m in re.finditer(r'\]: Signed %s: term=(\d+) id=([0-9A-F]{64})' % kind, log):
                        signed.setdefault((int(m.group(1)), int(m.group(2)[:8], 16)), set()).add(m.group(2))
                    conflicts = [k for k, v in signed.items() if len(v) > 1]
                    if signed or any(a == 'bft' for a, _, _ in sets):
                        self.check(not conflicts, '%s signed %d %ss, never two different blocks at one height in one term%s'
                                   % (n.hostname, len(signed), kind, '' if not conflicts else ': %s' % conflicts[:4]))
                        self.report.setdefault('signed', {}).setdefault(n.hostname, {})[kind] = len(signed)
        self.save(scenario, cluster, [])

    def produce_cft_phase(self):
        """Plan T24: CFT with 1 Rust + 2 C++ producers, then 2 Rust + 1
        C++, then 3 Rust; in each the leader is stopped and the others
        elect one."""
        self.mixed_cluster('produce-cft',
                           [('cft', ['ra', 'ca', 'cb'], 2), ('cft', ['ra', 'rb', 'ca'], 2), ('cft', ['ra', 'rb', 'rc'], 1)],
                           crash_points=() if self.args.no_crash_points else ('cft',))

    # ---- phase: produce-peers (the merge of T20 with T23 to T25) --------------

    def push_new_account(self, node, name, timeout=45):
        """Pushes `accounts::newAccount(name)` to a node with
        wait_for=block. (HTTP status, the error or None, seconds): the error
        is that of a transaction that is in no block (the reply's, or its
        trace's), or the words of a node that did not accept it or ended
        the wait."""
        from psibase import Action, Transaction
        trx = Transaction(node.get_tapos(), actions=[Action('root', 'accounts', 'newAccount',
                                                            {'name': name, 'authService': 'auth-any', 'mode': 2})], claims=[])
        packed = node.pack_signed_transaction(trx, [])
        t = time.time()
        try:
            with node.post('/push_transaction?wait_for=block', service='transact',
                           headers={'Content-Type': 'application/octet-stream'}, data=packed, timeout=timeout) as r:
                try:
                    psinode.reply_trace(r.json())
                    error = None
                except psinode.TransactionError as e:
                    error = e.trace['error']
                except Exception:
                    error = r.text[:200]
                return r.status_code, error, round(time.time() - t, 1)
        except Exception as e:
            return None, repr(e)[:160], round(time.time() - t, 1)

    def account_exists(self, node, name):
        """Whether `name` is an account on `node`'s chain: creating it again
        there fails with "account already exists"."""
        status, error, _ = self.push_new_account(node, name)
        return error is not None and 'already exists' in str(error)

    def rs_status(self, node):
        try:
            return unix_get(node.socketpath, '/native/admin/rs/status')
        except Exception:
            return None

    def produce_peers_phase(self):
        """A Rust producer whose peers are x-peers' (the merge of the
        production branch with the peers branch).

        Chain 1, booted and produced by the Rust node ra (unix socket and a
        loopback TCP port):
        a. C++ node 1 dials ra over its unix socket before the boot and
           follows from genesis; C++ node 2 dials it over TCP later and
           syncs from genesis; the Rust nodes rn and rt (no producer name)
           dial it too, over the unix socket and over TCP. `GET /peers` on
           both ends.
        d. A transaction is pushed to the nodes that do not produce (C++
           node 1, Rust node rn); the same on chain 2, whose producer is a
           C++ node. All four against what the C++ pair does.
        4. ra is killed with SIGKILL while its four peers are connected,
           and restarted: it recovers, produces, and the peers come back
           and follow. Then SIGTERM: it must exit within 5 s; restarted,
           the peers come back again. Which peers dial again by themselves
           is x-peers' business (the same wasm in both kinds of node): it
           is compared with chain 2, where the same four kinds of node
           dialled a C++ producer that is killed and restarted; a peer that
           does not come back by itself there either is told to connect
           (`POST /connect`), and must then follow.
        c. A snapshot file is made from C++ node 1's directory (the
           checkpoints in it were signed by ra) and loaded into a new Rust
           directory, rb, whose block log therefore starts at the snapshot.
           rb is started as a producer with a new key, follows ra, and is
           made the producer. An empty C++ node then dials rb: it is far
           behind the start of rb's block log, so rb sends it a snapshot,
           of a checkpoint rb signed itself. It then follows.
        At the end every node stops at one block; block ids and state."""
        scenario = 'produce-peers'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        pushed = {}

        def wait(node, num, timeout=300):
            try:
                return self.wait_head(node, num, timeout=timeout)
            except Exception:
                return None

        def incoming(node):
            try:
                return [e for e in self.cpp_peers(node) if not e['outgoing']]
            except Exception:
                return []

        def peers_back(prod, followers, since, limit, keep_busy=lambda seconds: time.sleep(seconds)):
            """After `prod` was restarted: for each (kind, name, node, url)
            the seconds until the node lists a connection to `url` again
            and follows, or None if it did not within `limit`."""
            times = {}
            deadline = time.time() + limit
            while time.time() < deadline and len(times) < len(followers):
                hp = self.head(prod)
                for kind, name, node, url in followers:
                    if kind in times or hp is None:
                        continue
                    try:
                        mine = [e for e in self.cpp_peers(node) if url in e['urls']]
                    except Exception:
                        mine = []
                    h = self.head(node)
                    if mine and h is not None and h['blockNum'] >= hp['blockNum'] - 1:
                        times[kind] = round(time.time() - since, 1)
                keep_busy(1)
            return {kind: times.get(kind) for kind, _, _, _ in followers}

        def show(back):
            return ', '.join('%s: %s' % (k, ('%.1f s' % v) if v is not None else 'not back') for k, v in back.items())

        # ---- chain 2 (the reference): a C++ producer and the same four kinds of node ----
        self.say('produce-peers: chain 2 (the reference): a C++ producer; nodes that do not produce dial it')
        ref = self.cluster(scenario + '-ref')
        port_c = free_port()
        ca = self.cpp_node(ref, 'ca', listen=['127.0.0.1:%d' % port_c])
        self.step('boot (chain 2)', lambda: ca.boot(packages=['Minimal', 'Explorer', 'AuthSig']), required=True)
        self.step('root uses auth-any (chain 2)',
                  lambda: ca.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        tcp_c = 'psibase.localhost:%d' % port_c
        cn = self.cpp_node(ref, extra_args=['--peer', ca.socketpath])    # '1'
        cnt = self.cpp_node(ref, extra_args=['--peer', tcp_c])           # '2'
        rn2 = self.rs_producer(ref, 'rn', peers=[ca.socketpath], producer=False)
        rt2 = self.rs_producer(ref, 'rt', peers=[tcp_c], producer=False)
        t_connected = time.time()
        ref_followers = [('C++ node, unix socket', '1', cn, ca.socketpath), ('C++ node, TCP', '2', cnt, 'http://' + tcp_c),
                         ('Rust node, unix socket', 'rn', rn2, ca.socketpath), ('Rust node, TCP', 'rt', rt2, 'http://' + tcp_c)]
        time.sleep(5)
        target = self.head(ca)['blockNum']
        synced = [name for _, name, n, _ in ref_followers if wait(n, target, timeout=120) is not None]
        self.check(len(synced) == 4, 'chain 2: the four nodes that dialled the C++ producer synced (%s)' % ', '.join(synced))
        for key, node, name in (('C++ node -> C++ producer', cn, 'fwdccppaaa'), ('Rust node -> C++ producer', rn2, 'fwdrcppaaa')):
            status, error, took = self.push_new_account(node, name)
            pushed[key] = {'status': status, 'error': error, 'seconds': took, 'included': self.account_exists(ca, name) if error is None else False}
            self.note('d: %s: %s' % (key, pushed[key]))
        # The reference for 4: the producer is killed when every connection
        # has been up for 40 s (x-peers dials a URL again at once only if
        # it was up for 30 s) and started again at once.
        time.sleep(max(0, 40 - (time.time() - t_connected)))
        ca.child.kill()
        ca.child.wait()
        ca.session.close()
        ca.start()
        t_back = time.time()
        self.step('blocks after the SIGKILL (chain 2)', lambda: self.wait_blocks(ca, 3, timeout=60))
        back_ref = peers_back(ca, ref_followers, t_back, 75)
        self.note('4 (reference): a C++ producer killed with SIGKILL and restarted: its peers connected again by themselves: %s' % show(back_ref))
        self.report['reconnect_reference'] = back_ref
        for n in (rn2, rt2):
            self.sigterm(n)
            n.session.close()
        for n in (cn, cnt, ca):
            n.shutdown()
        self.save(scenario + '-ref', ref, [])

        # ---- chain 1: a Rust producer ----
        cluster = self.cluster(scenario)
        port = free_port()
        tcp = 'psibase.localhost:%d' % port
        windows = []   # (from, to): a node that others dial was down
        ra = self.rs_producer(cluster, 'ra', listen=['127.0.0.1:%d' % port])
        cu = self.cpp_node(cluster, extra_args=['--peer', ra.socketpath])     # '1'
        self.say('produce-peers: the Rust producer boots the chain; C++ node 1 dialled it before the boot')
        self.step('boot', lambda: ra.boot(packages=['Minimal', 'Explorer', 'AuthSig']), required=True)
        self.step('root uses auth-any',
                  lambda: ra.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key_a = self.new_key(ra)
        self.step('producer ra gets a key (cft)',
                  lambda: ra.set_producers([{'name': 'ra', 'auth': key_a}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: ra.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)
        counter = [0]
        producer = [ra]

        def activity(seconds):
            """An account every second or so, pushed to the producer."""
            t_end = time.time() + seconds
            while time.time() < t_end:
                try:
                    self.push_account(producer[0], counter[0], 'ppr')
                except Exception as e:
                    self.note('push: %s' % str(e)[:120])
                counter[0] += 1
                time.sleep(0.8)

        activity(8)
        started_ct = self.head(ra)['blockNum']
        t0 = time.time()
        ct = self.cpp_node(cluster, extra_args=['--peer', tcp])   # '2'
        rn = self.rs_producer(cluster, 'rn', peers=[ra.socketpath], producer=False)
        rt = self.rs_producer(cluster, 'rt', peers=[tcp], producer=False)
        activity(6)
        target = self.head(ra)['blockNum']
        h = wait(cu, target)
        self.check(h is not None and min(self.cpp_ids(cu) or [99]) <= 2,
                   'a: C++ node 1, started with --peer <the Rust producer\'s unix socket> before the boot, dialled it and follows its chain from genesis (block %s of %d; first block it accepted: %s)'
                   % (h and h['blockNum'], target, min(self.cpp_ids(cu) or [0])))
        h = wait(ct, target)
        self.check(h is not None and min(self.cpp_ids(ct) or [99]) <= 2,
                   'a: C++ node 2, started with --peer psibase.localhost:%d (the Rust producer over loopback TCP) at block %d, dialled it and synced its chain from genesis in %.0f s (block %s of %d)'
                   % (port, started_ct, time.time() - t0, h and h['blockNum'], target))
        h = wait(rn, target)
        self.check(h is not None, 'a: the Rust node rn (no producer name), started with --peer <the Rust producer\'s unix socket>, synced (block %s of %d)' % (h and h['blockNum'], target))
        h = wait(rt, target)
        self.check(h is not None, 'a: the Rust node rt (no producer name), started with --peer %s (the Rust producer over TCP), synced (block %s of %d)' % (tcp, h and h['blockNum'], target))
        followers = [('C++ node, unix socket', '1', cu, ra.socketpath), ('C++ node, TCP', '2', ct, 'http://' + tcp),
                     ('Rust node, unix socket', 'rn', rn, ra.socketpath), ('Rust node, TCP', 'rt', rt, 'http://' + tcp)]
        for _, name, node, url in followers:
            try:
                pair, wrong = self.peer_pair(node, ra, url)
            except Exception as e:
                pair, wrong = None, str(e)[:200]
            self.check(pair is not None and not wrong and pair[0]['outgoing'] and not pair[1]['outgoing'],
                       'a: GET /peers on both ends of the connection %s made to the Rust producer: %s%s' % (name, json.dumps(pair), (' (' + wrong + ')') if wrong else ''))
        self.check(len(incoming(ra)) == 4, 'a: the Rust producer lists 4 incoming peer connections (%d)' % len(incoming(ra)))

        # ---- d: transactions pushed to nodes that do not produce ----
        self.say('produce-peers: transactions pushed to the nodes that do not produce')
        for key, node, name in (('C++ node -> Rust producer', cu, 'fwdcrustaa'), ('Rust node -> Rust producer', rn, 'fwdrrustaa')):
            status, error, took = self.push_new_account(node, name)
            pushed[key] = {'status': status, 'error': error, 'seconds': took, 'included': self.account_exists(ra, name) if error is None else False}
            self.note('d: %s: %s' % (key, pushed[key]))

        self.report['pushed_to_non_producers'] = pushed
        reference = pushed['C++ node -> C++ producer']
        alike = all((v['status'], v['error'], v['included']) == (reference['status'], reference['error'], reference['included']) for v in pushed.values())
        self.check(alike, 'd: a transaction pushed to a node that does not produce: all four pairings do what the C++ node with a C++ producer does (HTTP %s, error %r, included: %s): %s'
                   % (reference['status'], reference['error'], reference['included'],
                      '; '.join('%s: %s, %r, included %s, %.1f s' % (k, v['status'], v['error'], v['included'], v['seconds']) for k, v in sorted(pushed.items()))))

        def came_back(what, since):
            """The peers of the restarted ra: who dialled again by itself,
            against the reference; the others are told to connect."""
            back = peers_back(ra, followers, since, 100, keep_busy=activity)
            unix_back = all(v is not None for k, v in back.items() if 'unix' in k)
            same = {k: v is not None for k, v in back.items()} == {k: v is not None for k, v in back_ref.items()}
            self.check(unix_back and same,
                       '%s: its peers connected again by themselves and follow, as the peers of the C++ producer of chain 2 did: %s (chain 2: %s)'
                       % (what, show(back), show(back_ref)))
            told = []
            for kind, name, node, url in followers:
                if back[kind] is None:
                    told.append(name)
                    self.step('%s is told to connect to ra again' % name, lambda node=node, url=url: node.connect(url[len('http://'):] if url.startswith('http://') else url))
            if told:
                again = peers_back(ra, [f for f in followers if f[1] in told], time.time(), 60, keep_busy=activity)
                self.check(all(v is not None for v in again.values()),
                           '%s: the peers that do not dial again by themselves (%s; the same kinds as on chain 2) were told to connect (POST /connect) and follow: %s'
                           % (what, ', '.join(told), show(again)))
            n_in = len(incoming(ra))
            self.check(n_in == 4, '%s: the Rust producer lists 4 incoming peer connections again (%d)' % (what, n_in))
            return back

        # ---- 4: SIGKILL with incoming peers ----
        self.say('produce-peers: SIGKILL of the Rust producer with four incoming peers')
        activity(3)
        head_before = self.head(ra)['blockNum']
        produced_before = max(self.produced(ra))
        t_kill = time.time()
        ra.child.kill()
        ra.child.wait()
        ra.session.close()
        log_len = len(self.node_log(ra))
        ra.start()
        t_back = time.time()
        windows.append((t_kill - 2, t_back + 45))
        text = self.node_log(ra)[log_len:]
        m = re.search(r'\]: Read head block ([0-9A-F]{64})\s*$', text, re.M)
        read_head = int(m.group(1)[:8], 16) if m else None
        ok = self.step('blocks after the SIGKILL', lambda: self.wait_blocks(ra, 3, timeout=60)) is not None
        self.check(ok and read_head is not None and read_head >= max(head_before, produced_before),
                   '4: SIGKILL of the Rust producer with 4 incoming peers: the restart read head %s (last reported %d, last produced %d), %s, and it produces again'
                   % (read_head, head_before, produced_before, 'recovered its store' if 'recovering' in text else 'no recovery was needed'))
        self.report['sigkill'] = {'read_head': read_head, 'head_reported': head_before, 'last_produced': produced_before,
                                  'back': came_back('4: after the SIGKILL', t_back)}

        # ---- 4: SIGTERM with incoming peers ----
        self.say('produce-peers: SIGTERM of the Rust producer with four incoming peers')
        activity(3)
        n_in = len(incoming(ra))
        t_term = time.time()
        code, took = self.sigterm(ra)
        ra.session.close()
        self.check(code == 0 and took < 5, '4: SIGTERM of the Rust producer with %d incoming peers: exit status %s in %.2f s' % (n_in, code, took))
        ra.start()
        t_back = time.time()
        windows.append((t_term - 2, t_back + 45))
        # (The first commit after a start computes the state checksum of
        # every checkpoint whose revision the store still has: NOTES.md.)
        ok = self.step('blocks after the SIGTERM', lambda: self.wait_blocks(ra, 3, timeout=150)) is not None
        self.check(ok, '4: restarted after the SIGTERM, the Rust producer produces again (3 more blocks %.0f s after the start)' % (time.time() - t_back))
        self.report['sigterm'] = {'seconds': round(took, 2), 'producing_after': round(time.time() - t_back, 1),
                                  'back': came_back('4: after the SIGTERM and a restart', t_back)}

        # ---- c: a snapshot from a Rust producer ----
        self.say('produce-peers: a Rust producer whose block log starts at a snapshot serves a snapshot it signed')
        t_cu = time.time()
        cu.shutdown()
        snap = os.path.join(out, 'node1.snapshot')
        self.step('create-snapshot of C++ node 1', lambda: self.create_snapshot(cu, cu.dir, snap), required=True)
        cu.start()
        windows.append((t_cu - 2, time.time() + 5))
        rb_dir = os.path.join(cluster.dir, 'rb')
        os.makedirs(rb_dir, exist_ok=True)
        code, lines = self.rs_load(rb_dir, snap)
        self.check(code == 0, 'c: a Rust database loaded from a snapshot file whose checkpoint the Rust producer ra signed (%s)' % ' / '.join(lines)[-160:])
        # rb is a name this test has just made up, on a database that was
        # loaded from a snapshot a moment ago: no node has ever signed as
        # rb. A producer without a consensus record on a chain it did not
        # boot waits 5 to 10 minutes; the harness gives the first start of
        # a node in an empty directory --skip-consensus-record-wait
        # (psinode.py, new_producer; it looks when the node is started),
        # and this directory is not empty. So it is said here, for this
        # one start, as an operator who had loaded a snapshot for a new
        # producer would say it.
        rb = self.rs_producer(cluster, 'rb', peers=[ra.socketpath], start=False)
        rb.start(skip_record_wait=True)
        activity(4)
        h = wait(rb, self.head(ra)['blockNum'])
        self.check(h is not None, 'c: rb (-p rb, on the loaded database) dialled ra and follows (block %s)' % (h and h['blockNum']))
        key_b = self.new_key(rb)

        def hand_over():
            last = None
            for _ in range(10):
                try:
                    ra.set_producers([{'name': 'rb', 'auth': key_b}], algorithm='cft')
                    break
                except psinode.TransactionError as e:
                    last = e
                    time.sleep(2)
            else:
                raise last
            ra.wait(predicates.producers_are(['rb']), timeout=120)
            deadline = time.time() + 60
            while time.time() < deadline:
                if self.produced(rb):
                    return True
                time.sleep(0.5)
            raise TimeoutError('rb produced no block')
        ok = self.step('the producers become [rb]', hand_over) is not None
        producer[0] = rb
        rb_first = min(self.produced(rb)) if self.produced(rb) else None
        self.check(ok and rb_first is not None, 'c: rb became the producer (its first block: %s); ra follows it' % rb_first)
        activity(12)
        s = self.rs_status(rb)
        before_sent = s['snapshot']['sent'] if s else None
        far_started = self.head(rb)['blockNum']
        far = self.cpp_node(cluster, extra_args=['--peer', rb.socketpath])   # '3'
        deadline = time.time() + 180
        got = None
        while time.time() < deadline and got is None:
            got = self.head(far)
            activity(1)
        text = self.cpp_log(far)
        said = 'Receiving snapshot from peer' in text
        s = self.rs_status(rb)
        far_ids = self.cpp_ids(far)
        snap_block = (min(far_ids) - 1) if far_ids else (got and got['blockNum'])
        self.check(got is not None and said and s is not None and s['snapshot']['sent'] >= (before_sent or 0) + 1,
                   'c: C++ node 3 (empty, started with --peer <rb> when rb was at block %d) dialled the Rust producer and received a snapshot from it (%s); rb sent %s headers, %s parts, %s rows; node 3 has a head: %s'
                   % (far_started, 'it logged "Receiving snapshot from peer"' if said else 'no "Receiving snapshot from peer" in its log',
                      s and s['snapshot']['headersSent'], s and s['snapshot']['partsSent'], s and s['snapshot']['rowsSent'], got and got['blockNum']))
        self.check(snap_block is not None and rb_first is not None and snap_block >= rb_first,
                   'c: the snapshot is of block %s, a block rb produced (its first was %s): the checkpoint it was verified with was signed by the Rust producer rb'
                   % (snap_block, rb_first))
        activity(8)
        target = self.head(rb)['blockNum']
        h = wait(far, target, timeout=120)
        self.check(h is not None, 'c: node 3 then follows the Rust producer (block %s of %d)' % (h and h['blockNum'], target))
        self.report['snapshot'] = {'rb_first': rb_first, 'snapshot_block': snap_block, 'rb_status': s and s['snapshot']}

        # ---- the end: one block for everybody ----
        self.step('setSnapTime off',
                  lambda: rb.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}), required=True)
        self.step('blocks', lambda: self.wait_blocks(rb, 5), required=True)
        failed_steps = [st for st in self.steps if not st['ok']]
        self.check(not failed_steps, 'every step ran (%d steps, %d failed)' % (len(self.steps), len(failed_steps)))
        for st in failed_steps[:8]:
            self.note('failed step: %s: %s' % (st['step'], st.get('error', '')[:300]))
        cpp_nodes = [('1', cu), ('2', ct), ('3', far)]
        rust_nodes = [('ra', ra), ('rb', rb), ('rn', rn), ('rt', rt)]
        target = self.head(rb)['blockNum']
        for name, n in cpp_nodes + rust_nodes:
            if wait(n, target, timeout=120) is None:
                self.note('%s did not reach block %d' % (name, target))
        complaints = {name: self.cpp_complaints(n) for name, n in cpp_nodes}
        n_in = len(incoming(rb))
        t_end = time.time()
        code, took = self.sigterm(rb)
        rb.session.close()
        self.check(code == 0 and took < 5, '4: SIGTERM of the Rust producer rb mid-production with %d incoming and 1 outgoing peer connection: exit status %s in %.2f s' % (n_in, code, took))
        for name, n in cpp_nodes + [('ra', ra), ('rn', rn), ('rt', rt)]:
            self.stable_head(lambda n=n: self.head(n), seconds=3, timeout=40)
        heads = {name: self.head(n) for name, n in cpp_nodes + [('ra', ra), ('rn', rn), ('rt', rt)]}
        # The Rust nodes first: a C++ node whose `--peer` is still up may
        # not shut down (NOTES.md, "In the C++").
        for name, n in (('ra', ra), ('rn', rn), ('rt', rt)):
            code, took = self.sigterm(n)
            n.session.close()
            self.check(code == 0 and took < 5, 'SIGTERM of the Rust node %s: exit status %s in %.2f s' % (name, code, took))
        for name, n in cpp_nodes:
            n.shutdown()
        for child in self.children:
            self.stop(child)

        # ---- compare ----
        produced = {}
        for n in (ra, rb):
            for num, ids in self.produced(n).items():
                produced.setdefault(num, set()).update(ids)
        final = max(max(self.produced(rb)), max(self.produced(ra)))
        twice = [num for num, ids in produced.items() if len(ids) > 1]
        self.check(not twice, 'the Rust producers never produced two different blocks at one height (%d blocks, ra over 3 starts)%s'
                   % (len(produced), '' if not twice else ': heights %s' % twice[:5]))
        for name, n in cpp_nodes:
            ids = self.cpp_ids(n)
            common = sorted(set(ids) & set(produced))
            differ = [h for h in common if ids[h] not in produced[h]]
            self.check(heads[name] is not None and heads[name]['blockNum'] == final and common and not differ,
                       'C++ node %s accepted %d blocks with the ids the Rust producers logged (blocks %d..%d) and ended on the last block %d%s'
                       % (name, len(common), common[0] if common else 0, common[-1] if common else 0, final,
                          '' if not differ else '; first difference at block %d' % differ[0]))
            log = self.cpp_log(n)
            verified = len(re.findall(r'Verified state checksum', log))
            failures = len(re.findall(r'Consensus failure', log))
            self.check(verified > 0 and failures == 0, 'C++ node %s verified %d state checksums against the Rust producers\' signatures; 0 consensus failures' % (name, verified))
            p2p = [line for line in complaints[name] if '[p2p]' in line or '[peer ' in line or '[consensus]' in line or '[block]' in line or '[chain]' in line]

            def link_line(line):
                m = re.match(r'\[(\S+)\]', line)
                t = parse_time(m.group(1)) if m else None
                return t is not None and re.search(TRANSPORT, line) and any(t0 <= t <= t1 for t0, t1 in windows)
            link = [line for line in p2p if link_line(line)]
            rest = [line for line in p2p if line not in link]
            self.check(not rest, 'C++ node %s logged nothing above info about a peer, a block or consensus, except %d lines of the transport while the node it dials was down (killed, stopped, or itself restarted); %d lines above info in all'
                       % (name, len(link), len(complaints[name])))
            for line in rest[:6]:
                self.note('%s: %s' % (name, line[:300]))
            self.report.setdefault('link_lines', {})[name] = link[:40]
        for name, n in rust_nodes:
            looked, silent = self.silent_connections(n)
            self.check(not silent, '%s: none of its %d peer connections that were open for 20 s or more went silent%s'
                       % (name, looked, '' if not silent else ': (start, peer, seconds open, messages received) %s' % silent[:6]))
            lines = self.rs_complaints(n)
            self.note('%s: %d lines above info' % (name, len(lines)))
            for line in lines[:6]:
                self.note('%s: %s' % (name, line[:260]))
            self.report.setdefault('rs_complaints', {})[name] = lines[:40]
        dump_ref = os.path.join(out, 'node1.statedump')
        self.tester_statedump(cu.dir, dump_ref)
        for name, n in cpp_nodes[1:] + rust_nodes:
            path = os.path.join(out, name + '.statedump')
            try:
                if getattr(n, 'is_rust', False):
                    self.rs_dump_dir(n.dir, path)
                else:
                    self.tester_statedump(n.dir, path)
                ok, rows, text = self.compare_dumps('%s (%s) against C++ node 1' % (name, 'Rust' if getattr(n, 'is_rust', False) else 'C++'), dump_ref, path)
                self.check(ok, text)
                self.report.setdefault('rows', {})[name] = rows
            except Exception as e:
                self.check(False, 'state of %s: %s' % (name, str(e)[:300]))
        self.save(scenario, cluster, [])

        with open(os.path.join(out, 'report.json'), 'w') as f:
            json.dump({'checks': self.checks, 'report': self.report}, f, indent=1, sort_keys=True, default=str)

    def produce_cft_mesh_phase(self):
        """`produce-cft` without the hub: the producers are a full mesh of
        direct connections in both directions."""
        self.mixed_cluster('produce-cft-mesh',
                           [('cft', ['ra', 'ca', 'cb'], 2), ('cft', ['ra', 'rb', 'ca'], 2), ('cft', ['ra', 'rb', 'rc'], 1)], mesh=True)

    def produce_bft_mesh_phase(self):
        """`produce-bft` without the hub (see `produce_cft_mesh_phase`)."""
        which = self.args.bft_sets.split(',')
        self.mixed_cluster('produce-bft-mesh', [self.BFT_SETS[name] for name in which], kill_restart=True, mesh=True)

    BFT_SETS = {
        'cft0': ('cft', ['ra', 'ca', 'cb'], 0),
        'bft1': ('bft', ['ra', 'ca', 'cb', 'cc'], 2),
        'bft2': ('bft', ['ra', 'rb', 'ca', 'cb'], 2),
        'bft3': ('bft', ['ra', 'rb', 'rc', 'ca'], 2),
        'cft9': ('cft', ['ra', 'rb', 'ca'], 1),
    }

    def produce_bft_phase(self):
        """Plan T25: CFT, then BFT with 4 producers of which 1, 2, then 3
        are Rust (each change of the set is a joint consensus with Rust
        producers in the old and the new set), then CFT again. In each BFT
        set the leader is stopped (a view change) and a Rust producer is
        killed mid-round and restarted."""
        which = self.args.bft_sets.split(',')
        self.mixed_cluster('produce-bft', [self.BFT_SETS[name] for name in which], kill_restart=True,
                           crash_points=() if self.args.no_crash_points else ('bft',))

    # ---- phase: http -------------------------------------------------------

    def http_phase(self):
        """The requests of psinode-http/live/http_diff.py's corpus, sent to a
        C++ node and to the Rust node while both follow a producer that
        keeps making blocks with transactions in them. An answer names the
        block it was computed at (`Psibase-Block`); a pair of answers is
        compared when both name the same block, and the request is sent
        again when they do not."""
        sys.path.insert(0, os.path.join(NODE, 'psinode-http', 'live'))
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
        # Both followers are started the same way: `--peer <the producer>`,
        # which x-admin gives to x-peers, which dials (T20). So x-admin's
        # /config and x-peers' /peers are compared too.
        b = self.cpp_node(cluster, extra_args=['--peer', a.socketpath])
        rs = RustNode(self, scenario, 'rs', [a.socketpath], hosts=[b.hostname]).start()
        target = self.head(a)['blockNum']
        self.wait_head(b, target, timeout=300)
        rs.wait_head(target, timeout=600)
        self.say('http: both followers are at block %d; the producer goes on' % target)

        def normalized(resp, raw, opts, own_socket):
            n = http_diff.normalized(resp, opts.get('volatile'), own_socket if opts.get('own', False) else None, opts.get('trace', False))
            if b'GET /peers ' in raw and n.get('body'):
                # The one number in x-peers' list that is not the same for
                # two nodes with the same peer: the peer's own socket
                # number for the connection.
                n['body'] = re.sub(rb'"peerSocket":\d+', b'"peerSocket":N', bytes.fromhex(n['body'])).hex()
                n['headers'] = [h for h in n['headers'] if h[0] != 'content-length']
            return n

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
                equal = normalized(cpp, raw, opts, b.socketpath) == normalized(rust, raw, opts, rs.socketpath)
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
        # `GET /peers` on x-peers: both list their connection to the
        # producer (before T20 the Rust node's list was empty: its
        # connection was its native connector's).
        peers = [r for r in different if r not in known and b'GET /peers ' in bytes.fromhex(r['request'])]
        other = [r for r in different if r not in known]
        self.check(not other, '%d of %d requests answered alike by the C++ follower and the Rust node while both followed the producer; %d differ in a PSSZ error text, %d differ otherwise (%d of them x-peers\' list of peers, compared without the peer\'s socket number)'
                   % (len(results) - len(different), len(results), len(known), len(other), len(peers)))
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
        by the build's tester."""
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
        self.tester_statedump(a.dir, dump_a)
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
            path_tester = os.path.join(out, rs.name + '.by-tester.statedump')
            try:
                self.tester_statedump(rs.dir, path_tester)
                ok, rows, text = self.compare_dumps("%s's database read by the build's tester, against the C++ producer" % rs.name, dump_a, path_tester)
                self.check(ok, text)
            except Exception as e:
                self.check(False, "the build's tester reads %s's database: %s" % (rs.name, str(e)[:300]))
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

    # ---- phase: peers ------------------------------------------------------

    def cpp_peers(self, node):
        with node.get('/peers', service='x-peers') as reply:
            reply.raise_for_status()
            return reply.json()

    def cpp_p2p_log(self, node):
        """(connects, disconnects) a C++ node's peer manager logged: [(time, line)]."""
        # (The C++ says "Connected" at info; a connection's end is whatever
        # the stream said, and "closing websocket" at debug, once.)
        connects, disconnects = [], []
        for line in self.cpp_log(node).splitlines():
            m = re.match(r'\[(\S+)\] \[(?:info|debug)\] \[p2p\] \[peer (\d+)\][^:]*: (Connected|closing websocket)$', line)
            if m:
                (connects if m.group(3) == 'Connected' else disconnects).append((parse_time(m.group(1)), line))
        return connects, disconnects

    def peer_pair(self, dialer, acceptor, url):
        """The two ends of one connection as x-peers lists them: the
        dialer's entry for `url` and the acceptor's entry for it. Returns
        ((dialer entry, acceptor entry), what is wrong) with the numbers
        that differ from node to node taken out and checked against each
        other instead."""
        def peers_of(node):
            return node.peer_list() if isinstance(node, RustNode) else self.cpp_peers(node)

        def hosts_of(node):
            # --host <name> (C++ nodes), then --host psibase.localhost
            return (list(node.hosts) if isinstance(node, RustNode) else [node.hostname]) + ['psibase.localhost']
        mine = [e for e in peers_of(dialer) if url in e['urls']]
        if len(mine) != 1:
            return None, 'the dialer lists %d connections for %s' % (len(mine), url)
        d = mine[0]
        theirs = [e for e in peers_of(acceptor) if not e['outgoing'] and e['socket'] == d['peerSocket'] and e['peerSocket'] == d['socket']]
        if len(theirs) != 1:
            return None, 'the acceptor lists %d incoming connections with socket %s whose peer socket is %s' % (len(theirs), d['peerSocket'], d['socket'])
        t = theirs[0]
        wrong = []
        if not d['nodeId'] or not t['nodeId'] or d['nodeId'] == t['nodeId']:
            wrong.append('node ids %s / %s' % (d['nodeId'], t['nodeId']))

        def norm(entry, own, other):
            hosts = entry['hosts']
            if hosts == hosts_of(other):
                hosts = 'the hosts of the other node'
            elif hosts == hosts_of(own):
                hosts = 'the hosts of this node'
            return {'urls': ['URL' if u == url else u for u in entry['urls']], 'hosts': hosts,
                    'secure': entry['secure'], 'local': entry['local'], 'outgoing': entry['outgoing'],
                    'fields': sorted(entry.keys())}
        return (norm(d, dialer, acceptor), norm(t, acceptor, dialer)), '; '.join(wrong)

    def peers_phase(self):
        """Peers through the services (plan T20): the Rust node's peer
        connections are x-peers', as a C++ node's are.

        1. serve: a Rust node follows the C++ producer (it was started with
           `--peer`, so x-peers dialled); C++ nodes started with `--peer
           <the Rust node>` dial it over its unix socket and over TCP and
           get the chain from it; `GET /peers` on both ends of every
           connection, against a C++ pair of the same kind.
        2. connect: `POST /connect` and `/disconnect` on a Rust node and on
           a C++ node, the same requests, answers compared.
        3. reconnect: the peer of a Rust node and of a C++ node goes away
           and comes back; when each dials again.
        4. duplicates: two Rust nodes and a C++ node all started with each
           other as peers; connections made and ended over 60 s.
        5. snapshot: a C++ node with an empty database dials a Rust node
           whose block log starts at a snapshot.
        6. robust: clients that upgrade on /p2p and send garbage, nothing,
           or a flood."""
        scenario = 'peers'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        parts = set(self.args.peers_parts.split(','))
        rust_nodes = []
        port_a = free_port()
        a = self.cpp_node(cluster, 'a', listen=['127.0.0.1:%d' % port_a])
        self.say('peers: booting the C++ producer')
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)
        counter = [0]

        def activity(until_block=None, seconds=None):
            """An account every second or so."""
            t_end = time.time() + (10 ** 6 if seconds is None else seconds)
            while time.time() < t_end:
                h = self.head(a)
                if until_block is not None and h is not None and h['blockNum'] >= until_block:
                    break
                try:
                    self.push_account(a, counter[0], 'prs')
                except Exception as e:
                    self.note('push: %s' % str(e)[:120])
                counter[0] += 1
                time.sleep(0.8)
        self.say('peers: activity up to block %d' % self.args.peers_blocks)
        activity(until_block=self.args.peers_blocks)
        failed_steps = [s for s in self.steps if not s['ok']]
        self.check(not failed_steps, 'the workload on the C++ chain ran (%d steps, %d failed)' % (len(self.steps), len(failed_steps)))
        snap = None
        if 'snapshot' in parts:
            a.shutdown()
            snap = os.path.join(out, 'a.snapshot')
            self.step('create-snapshot a', lambda: self.create_snapshot(a, a.dir, snap), required=True)
            a.start()
            activity(seconds=5)

        def wait_cpp(node, num, timeout=300):
            try:
                return self.wait_head(node, num, timeout=timeout)
            except Exception as e:
                return None

        def wait_rs(rs, num, timeout=300):
            try:
                return rs.wait_head(num, timeout=timeout)
            except Exception as e:
                self.note('%s: %s' % (rs.name, str(e)[:200]))
                return None

        serve_nodes = []
        if 'serve' in parts:
            # ---- 1. serve ----
            self.say('peers: a Rust node follows the producer; C++ nodes dial the Rust node')
            port_rs = free_port()
            rs1 = RustNode(self, scenario, 'rs1', [a.socketpath], extra=['-l', '127.0.0.1:%d' % port_rs], hosts=['rs1']).start()
            rust_nodes.append(rs1)
            # The references: C++ nodes that dial the C++ producer.
            b = self.cpp_node(cluster, 'b', extra_args=['--peer', a.socketpath])
            bt = self.cpp_node(cluster, 'bt', extra_args=['--peer', 'psibase.localhost:%d' % port_a])
            target = self.head(a)['blockNum']
            s = wait_rs(rs1, target)
            self.check(s is not None, 'serve: rs1, started with --peer <the C++ producer\'s socket>, connected through x-peers and synced to block %s' % (s and s['head']['blockNum']))
            # C++ nodes whose only peer is the Rust node.
            c1 = self.cpp_node(cluster, 'c1', extra_args=['--peer', rs1.socketpath])
            c2 = self.cpp_node(cluster, 'c2', extra_args=['--peer', 'psibase.localhost:%d' % port_rs])
            # A Rust node that dials the C++ producer over TCP.
            rs4 = RustNode(self, scenario, 'rs4', ['psibase.localhost:%d' % port_a], hosts=['rs4']).start()
            rust_nodes.append(rs4)
            t0 = time.time()
            activity(seconds=10)
            target = self.head(a)['blockNum']
            for cn, how in ((c1, 'its unix socket'), (c2, 'loopback TCP port %d' % port_rs)):
                h = wait_cpp(cn, target)
                self.check(h is not None, 'serve: C++ node %s, started with --peer <rs1> (%s), dialled the Rust node and got the chain from it: block %s of %d in %.0f s'
                           % (cn.hostname, how, h and h['blockNum'], target, time.time() - t0))
            s = wait_rs(rs4, target)
            self.check(s is not None, 'serve: rs4, started with --peer psibase.localhost:%d (the C++ producer over TCP), synced to block %s' % (port_a, s and s['head']['blockNum']))
            for cn in (b, bt):
                wait_cpp(cn, target)
            # x-peers' lists, both ends of each connection.
            reference = {}
            for kind, dialer, acceptor, url in (('unix', b, a, a.socketpath), ('tcp', bt, a, 'http://psibase.localhost:%d' % port_a)):
                pair, wrong = self.peer_pair(dialer, acceptor, url)
                reference[kind] = pair
                self.check(pair is not None and not wrong, 'serve: reference: a C++ node dialling a C++ node over %s: GET /peers on both ends: %s%s'
                           % (kind, json.dumps(pair), (' (' + wrong + ')') if wrong else ''))
            for kind, dialer, acceptor, url, what in (
                    ('unix', c1, rs1, rs1.socketpath, 'C++ c1 dials Rust rs1'),
                    ('tcp', c2, rs1, 'http://psibase.localhost:%d' % port_rs, 'C++ c2 dials Rust rs1'),
                    ('unix', rs1, a, a.socketpath, 'Rust rs1 dials C++ a'),
                    ('tcp', rs4, a, 'http://psibase.localhost:%d' % port_a, 'Rust rs4 dials C++ a')):
                try:
                    pair, wrong = self.peer_pair(dialer, acceptor, url)
                except Exception as e:
                    pair, wrong = None, str(e)[:200]
                self.check(pair is not None and not wrong and pair == reference[kind],
                           'serve: %s over %s: GET /peers on both ends lists the other with the fields and values of the C++ pair%s'
                           % (what, kind, '' if pair == reference[kind] and not wrong else ': %s %s' % (json.dumps(pair), wrong)))
            self.report['peers_lists'] = {'rs1': rs1.peer_list(), 'a': self.cpp_peers(a), 'c1': self.cpp_peers(c1), 'c2': self.cpp_peers(c2)}
            serve_nodes = [c1, c2, b, bt]

        cpp_followers = list(serve_nodes)
        # When the script itself gave the nodes something to complain about
        # (bad requests, clients that hang up or misbehave): what a node
        # logged above info in these windows is counted, not held against it.
        provoked = []

        def unprovoked(lines):
            def at(line):
                return parse_time(line[1:].split(']')[0]) or 0
            return [line for line in lines if not any(t0 <= at(line) <= t1 for t0, t1 in provoked)]

        if 'connect' in parts:
            # ---- 2. connect, disconnect, p2p off ----
            self.say('peers: POST /connect and /disconnect on a Rust node and on a C++ node')
            rs2 = RustNode(self, scenario, 'rs2', [], hosts=['rs2']).start()
            rust_nodes.append(rs2)
            d = self.cpp_node(cluster, 'd')
            rs2.wait_head(0, timeout=60)
            t_provoked = time.time() - 1
            missing = os.path.join(self.work, scenario, 'nobody', 'socket')
            js = 'application/json'

            def run(where):
                """The same requests to x-peers of either node. [(what, status, content type, body)]"""
                results = []

                def ask(what, method, target, body=None, content_type=None, wait=None):
                    status, headers, data = http_request(where, method, target, body=body, content_type=content_type)
                    text = data.decode('utf-8', 'replace')
                    results.append([what, status, headers.get('content-type', ''), text])
                    return status, text

                def peers_when(pred, timeout=20):
                    deadline = time.time() + timeout
                    while True:
                        status, _, data = http_request(where, 'GET', '/peers')
                        entries = json.loads(data) if status == 200 else None
                        if (entries is not None and pred(entries)) or time.time() > deadline:
                            return entries
                        time.sleep(0.25)
                ask('peers, none', 'GET', '/peers')
                ask('connect, text/plain', 'POST', '/connect', body=json.dumps({'url': a.socketpath}).encode(), content_type='text/plain')
                ask('connect, GET', 'GET', '/connect', content_type=js)
                ask('connect, nobody there', 'POST', '/connect', body=json.dumps({'url': missing}).encode(), content_type=js)
                ask('connect, not JSON', 'POST', '/connect', body=b'{"url":', content_type=js)
                status, text = ask('connect, unix socket', 'POST', '/connect', body=json.dumps({'url': a.socketpath}).encode(), content_type=js)
                first = json.loads(text)['id'] if status == 200 else None
                entries = peers_when(lambda e: len(e) == 1 and e[0]['nodeId'] != 0 and e[0]['hosts'])
                results.append(['peers, one', 200, '', json.dumps([{k: v for k, v in e.items() if k not in ('socket', 'peerSocket', 'nodeId')} for e in entries or []], sort_keys=True)])
                ask('disconnect, no such id', 'POST', '/disconnect', body=b'{"id":99999}', content_type=js)
                ask('disconnect, text/plain', 'POST', '/disconnect', body=b'{"id":99999}', content_type='text/plain')
                ask('disconnect', 'POST', '/disconnect', body=json.dumps({'id': first}).encode(), content_type=js)
                entries = peers_when(lambda e: len(e) == 0)
                results.append(['peers, none after the disconnect', 200, '', json.dumps(entries)])
                ask('disconnect, again', 'POST', '/disconnect', body=json.dumps({'id': first}).encode(), content_type=js)
                status, text = ask('connect, tcp', 'POST', '/connect', body=json.dumps({'url': 'http://psibase.localhost:%d/' % port_a}).encode(), content_type=js)
                entries = peers_when(lambda e: len(e) == 1 and e[0]['nodeId'] != 0)
                results.append(['peers, one (tcp)', 200, '', json.dumps([{k: v for k, v in e.items() if k not in ('socket', 'peerSocket', 'nodeId')} for e in entries or []], sort_keys=True)])
                ask('urls', 'GET', '/urls')
                # Ids differ from node to node (they are socket numbers);
                # a URL's retry time is a clock reading.
                for r in results:
                    r[3] = re.sub(r'"id":\d+', '"id":N', r[3])
                    r[3] = re.sub(r'"retryTime":"?[-0-9.:TZ]+"?', '"retryTime":T', r[3])
                    r[3] = re.sub(r'\[::1\]:%d|127\.0\.0\.1:%d' % (port_a, port_a), 'LOOPBACK:PORT', r[3])
                return results
            try:
                got_cpp = run(d.socketpath)
                got_rs = run(rs2.socketpath)
            except Exception as e:
                got_cpp, got_rs = [], []
                self.check(False, 'connect: the requests: %r' % (e,))
            same = [x for x, y in zip(got_cpp, got_rs) if x == y]
            self.check(got_cpp and len(same) == len(got_cpp) == len(got_rs),
                       'connect: %d of %d requests to x-peers (/connect, /disconnect, /peers, /urls: good and bad) answered alike by the Rust node and the C++ node (status, content type, body)'
                       % (len(same), len(got_cpp)))
            for x, y in zip(got_cpp, got_rs):
                if x != y:
                    self.note('differs: %s\n      C++:  %s\n      Rust: %s' % (x[0], x[1:], y[1:]))
                else:
                    self.note('%s: %s %s' % (x[0], x[1], x[3][:150].replace('\n', ' ')))
            self.report['connect'] = {'cpp': got_cpp, 'rust': got_rs}
            # The effect: both follow the producer through the connection
            # the last request made.
            target = self.head(a)['blockNum']
            hd = wait_cpp(d, target)
            s2 = wait_rs(rs2, target)
            self.check(hd is not None and s2 is not None, 'connect: after POST /connect both follow the producer (C++ d at %s, rs2 at %s; the producer was at %d)'
                       % (hd and hd['blockNum'], s2 and s2['head']['blockNum'], target))
            cpp_followers.append(d)
            # --p2p off: /p2p answers a peer that is no named user with 401.
            rsn = RustNode(self, scenario, 'rsn', [], hosts=['rsn'], p2p=False).start()
            rust_nodes.append(rsn)
            dn = self.cpp_node(cluster, 'dn', p2p=False)
            rsn.wait_head(0, timeout=60)
            answers = {}
            for name, where in (('C++ with --p2p', d.socketpath), ('Rust with --p2p', rs2.socketpath),
                                ('C++ without', dn.socketpath), ('Rust without', rsn.socketpath)):
                try:
                    plain = http_request(where, 'GET', '/p2p')
                    sock, status, _ = ws_upgrade(where)
                    sock.close()
                    answers[name] = [status, plain[0], plain[2].decode('utf-8', 'replace')]
                except Exception as e:
                    answers[name] = repr(e)
            self.check(answers['C++ with --p2p'] == answers['Rust with --p2p'] and answers['C++ without'] == answers['Rust without']
                       and answers['Rust with --p2p'][0] == 101 and answers['Rust without'][0] == 401,
                       'connect: /p2p with and without --p2p: upgrade answered %s / %s by the Rust node as by the C++ node; without an upgrade: %s'
                       % (answers['Rust with --p2p'][0] if isinstance(answers['Rust with --p2p'], list) else answers['Rust with --p2p'],
                          answers['Rust without'][0] if isinstance(answers['Rust without'], list) else answers['Rust without'], answers))
            self.report['p2p_option'] = answers
            # A peer that connects to a node without --p2p.
            ok = {}
            for name, where in (('C++', d.socketpath), ('Rust', rs2.socketpath)):
                status, _, body = http_request(where, 'POST', '/connect', body=json.dumps({'url': dn.socketpath}).encode(), content_type=js)
                status2, _, body2 = http_request(where, 'POST', '/connect', body=json.dumps({'url': rsn.socketpath}).encode(), content_type=js)
                ok[name] = [status, body.decode('utf-8', 'replace'), status2, body2.decode('utf-8', 'replace')]
            self.check(ok['C++'] == ok['Rust'], 'connect: POST /connect to a C++ node and to a Rust node that run without --p2p is answered alike by both: %s' % ok['Rust'])
            for n in (dn,):
                n.shutdown()
            rsn.stop()
            rust_nodes.remove(rsn)
            provoked.append((t_provoked, time.time() + 1))

        if 'reconnect' in parts:
            # ---- 3. the peer goes away ----
            self.say('peers: a peer goes away and comes back (about 100 s)')
            x = self.cpp_node(cluster, 'x', extra_args=['--peer', a.socketpath])
            wait_cpp(x, self.head(a)['blockNum'])
            rsr = RustNode(self, scenario, 'rsr', [x.socketpath], hosts=['rsr']).start()
            rust_nodes.append(rsr)
            cr = self.cpp_node(cluster, 'cr', extra_args=['--peer', x.socketpath])
            t_start = time.time()
            wait_rs(rsr, self.head(a)['blockNum'])
            wait_cpp(cr, self.head(a)['blockNum'])
            activity(seconds=max(0.0, 10 - (time.time() - t_start)))
            # x goes away 10 s or so after the two started: before the 30 s
            # after which x-peers dials again at once.
            x.shutdown()
            t_down = time.time()
            activity(seconds=30)
            x.start()
            t_up = time.time()
            deadline = time.time() + 90
            while time.time() < deadline:
                if len(rsr.p2p_log()[0]) >= 2 and len(self.cpp_p2p_log(cr)[0]) >= 2:
                    break
                activity(seconds=1)

            def attempts(text):
                return [parse_time(m.group(1)) for m in re.finditer(r'^\[(\S+)\] \[warning\][^\n]*x-peers\.psibase\.localhost/p2p', text, re.M)]
            timeline = {}
            for name, connects, tries in (('rsr', rsr.p2p_log()[0], attempts(rsr.log_text())),
                                          ('cr', self.cpp_p2p_log(cr)[0], attempts(self.cpp_log(cr)))):
                t0 = connects[0][0] if connects else None
                timeline[name] = {'failed_attempts': [round(t - t0, 1) for t in tries] if t0 else None,
                                  'connects': [round(t - t0, 1) for t, _ in connects] if t0 else None}
            self.report['reconnect'] = {'timeline': timeline, 'down_after': round(t_down - t_start, 1), 'up_after': round(t_up - t_start, 1)}
            r, c = timeline['rsr'], timeline['cr']
            alike = (r['connects'] is not None and c['connects'] is not None and len(r['connects']) == len(c['connects']) == 2
                     and len(r['failed_attempts']) == len(c['failed_attempts'])
                     and all(abs(x1 - y1) <= 4 for x1, y1 in zip(r['connects'] + r['failed_attempts'], c['connects'] + c['failed_attempts'])))
            self.check(alike, 'reconnect: the peer of a Rust node and of a C++ node went away %.0f s after they started and came back %.0f s later; seconds after each node\'s first connection: Rust failed attempts %s, connected again %s; C++ failed attempts %s, connected again %s'
                       % (t_down - t_start, t_up - t_down, r['failed_attempts'], r['connects'] and r['connects'][1:], c['failed_attempts'], c['connects'] and c['connects'][1:]))
            target = self.head(a)['blockNum']
            s = wait_rs(rsr, target, timeout=60)
            h = wait_cpp(cr, target, timeout=60)
            self.check(s is not None and h is not None, 'reconnect: both follow again (rsr at %s, C++ cr at %s, the producer at %d)' % (s and s['head']['blockNum'], h and h['blockNum'], target))
            cpp_followers += [x, cr]
        else:
            rsr = None

        if 'duplicates' in parts:
            # ---- 4. everybody dials everybody ----
            self.say('peers: two Rust nodes and a C++ node all started with each other as peers; and three C++ nodes the same way (75 s)')
            dirs = os.path.join(self.work, scenario)
            names = {'mixed': ['rsa', 'rsb', 'cd'], 'cpp': ['ce', 'cf', 'cg']}
            trio = {}
            for group, members in names.items():
                socks = {n: os.path.join(dirs, n, 'socket') for n in members}
                for i, n in enumerate(members):
                    others = [socks[m] for m in members if m != n]
                    # The first of each group also follows the producer.
                    peers = others + ([a.socketpath] if i == 0 else [])
                    if n.startswith('rs'):
                        node = RustNode(self, scenario, n, peers, hosts=[n]).start()
                        rust_nodes.append(node)
                    else:
                        node = self.cpp_node(cluster, n, extra_args=sum((['--peer', q] for q in peers), []))
                        cpp_followers.append(node)
                    trio[n] = node
            activity(seconds=75)
            counts = {}
            for group, members in names.items():
                for n in members:
                    node = trio[n]
                    if isinstance(node, RustNode):
                        connects, disconnects = node.p2p_log()
                        entries = node.peer_list()
                    else:
                        connects, disconnects = self.cpp_p2p_log(node)
                        entries = self.cpp_peers(node)
                    late = [t for t, _ in connects + disconnects if t - connects[0][0] > 45] if connects else []
                    counts[n] = {'connects': len(connects), 'disconnects': len(disconnects), 'after_45s': len(late),
                                 'connections': len(entries), 'outgoing': len([e for e in entries if e['outgoing']]),
                                 'urls': sorted(len(e['urls']) for e in entries)}
            self.report['duplicates'] = counts
            for group, members in names.items():
                total = sum(counts[n]['connections'] for n in members)
                # Three pairs, one connection each, seen from both ends; and
                # the first node's connection to the producer.
                self.check(total == 7 and all(counts[n]['after_45s'] == 0 for n in members),
                           'duplicates: %s: after 75 s each pair has one connection (%s connection ends in all, 7 expected with the one to the producer) and none was made or ended after the first 45 s: %s'
                           % ('two Rust nodes and a C++ node' if group == 'mixed' else 'three C++ nodes (reference)',
                              total, {n: counts[n] for n in members}))
            mixed = sorted((counts[n]['connects'], counts[n]['disconnects']) for n in names['mixed'])
            ref = sorted((counts[n]['connects'], counts[n]['disconnects']) for n in names['cpp'])
            self.check(sum(c for c, _ in mixed) == sum(c for c, _ in ref) and sum(d for _, d in mixed) == sum(d for _, d in ref),
                       'duplicates: connections made and ended in the mixed trio as in the C++ trio: (made, ended) per node %s; C++ %s' % (mixed, ref))
            # They started from genesis a few hundred blocks behind; a debug
            # build gains two or three blocks a second on the chain.
            target = self.head(a)['blockNum']
            behind = []
            for n in names['mixed'] + names['cpp']:
                node = trio[n]
                got = wait_rs(node, target, timeout=300) if isinstance(node, RustNode) else wait_cpp(node, target, timeout=300)
                if got is None:
                    behind.append(n)
            self.check(not behind, 'duplicates: all six follow the producer through the connections that are left (block %d)%s'
                       % (target, '' if not behind else '; not there: %s' % behind))

        if 'snapshot' in parts:
            # ---- 5. a snapshot for a C++ node that dials in ----
            self.say('peers: a C++ node with an empty database dials a Rust node whose block log starts at a snapshot')
            rss = RustNode(self, scenario, 'rss', [a.socketpath], hosts=['rss'])
            rust_nodes.append(rss)
            code, lines = self.rs_load(rss.dir, snap)
            self.check(code == 0, 'snapshot: a Rust database loaded from the producer\'s snapshot file (%s)' % ' / '.join(lines)[-120:])
            rss.start()
            wait_rs(rss, self.head(a)['blockNum'])
            far = self.cpp_node(cluster, 'far', extra_args=['--peer', rss.socketpath])
            deadline = time.time() + 180
            got = None
            while time.time() < deadline and got is None:
                got = self.head(far)
                activity(seconds=1)
            text = self.cpp_log(far)
            said = 'Receiving snapshot from peer' in text
            s = rss.status()
            self.check(got is not None and said and s is not None and s['snapshot']['sent'] >= 1,
                       'snapshot: C++ node far (empty, started with --peer <rss>) dialled the Rust node and received a snapshot from it (%s) and has a head: %s; rss sent %s headers, %s parts, %s rows'
                       % ('it logged "Receiving snapshot from peer"' if said else 'no "Receiving snapshot from peer" in its log',
                          got and got['blockNum'], s and s['snapshot']['headersSent'], s and s['snapshot']['partsSent'], s and s['snapshot']['rowsSent']))
            activity(seconds=10)
            target = self.head(a)['blockNum']
            h = wait_cpp(far, target, timeout=120)
            self.check(h is not None, 'snapshot: far then follows the producer through the Rust node (block %s of %d)' % (h and h['blockNum'], target))
            cpp_followers.append(far)

        if 'robust' in parts and 'serve' in parts:
            # ---- 6. clients that misbehave on /p2p ----
            self.say('peers: clients that upgrade on /p2p and send garbage, nothing, or a flood')
            t_robust = time.time()
            base = rs1.sockets()

            def connections(entries):
                return sorted((e['socket'], e['peerSocket'], e['nodeId'], e['outgoing']) for e in entries)
            before_rs, before_b = connections(rs1.peer_list()), connections(self.cpp_peers(b))
            zero = bytes(4)
            cases = [
                ('a block message that does not decode', [ws_frame(b'\x22' + os.urandom(40))]),
                ('an InitMessage of a version nobody speaks', [ws_frame(b'\x01\x07\x00\x00\x00')]),
                ('an empty message', [ws_frame(b'')]),
                ('a message of a type x-peers does not know', [ws_frame(b'\xf0' + os.urandom(40))]),
                ('a text message', [ws_frame(b'hello', opcode=1)]),
                ('bytes that are no WebSocket frame', [b'\xff' * 64]),
                ('nothing', []),
                ('a flood: 20,000 messages of a peer type nobody handles', [ws_frame(b'\x3f' + b'x' * 100) * 20000]),
                ('a flood: 20,000 messages of an x-peers type nobody handles', [ws_frame(b'\xf0' + b'x' * 100) * 20000]),
                ('a flood: 48 messages of 1 MiB', [ws_frame(b'\x3f' + bytes(1 << 20), mask=zero)] * 48),
                ('a message over the 16 MiB limit', [ws_frame(b'\x3f' + bytes(17 << 20), mask=zero)]),
            ]

            def misbehave(where, frames):
                """(the upgrade's status; whether the node closed the
                connection within 6 s of the last byte, with a close frame
                (which the client answers) or without; whether all was
                taken)"""
                sock, status, _ = ws_upgrade(where, timeout=30)
                sent_all = True
                try:
                    for frame in frames:
                        sock.sendall(frame)
                except OSError:
                    sent_all = False
                close_frame, closed, _ = ws_read_until_closed(sock, 6)
                sock.close()
                return [status, ('closed by the node' if close_frame else 'dropped by the node') if closed else
                        ('close frame, then left open' if close_frame else 'left open'),
                        'all sent' if sent_all else 'the node stopped reading']
            # Where the Rust node does not do what the C++ node does, and why.
            known = {
                'a flood: 20,000 messages of an x-peers type nobody handles':
                    'x-peers fails on the first and asks for no more; the C++ node then never reads the socket again and keeps it until it stops, the Rust node closes it when the second message arrives',
            }
            results = []
            for what, frames in cases:
                try:
                    got = {'Rust (unix)': misbehave(rs1.socketpath, frames), 'C++': misbehave(b.socketpath, frames)}
                    if frames and len(frames[0]) < 4096:
                        got['Rust (tcp)'] = misbehave(('127.0.0.1', port_rs), frames)
                except Exception as e:
                    got = {'error': repr(e)}
                results.append((what, got))
                alike = 'error' not in got and all(v[:2] == got['C++'][:2] for v in got.values())
                if what in known and 'error' not in got:
                    self.check(got['C++'][1] == 'left open' and got['Rust (unix)'][1] == 'closed by the node',
                               'robust: a client that upgrades on /p2p and sends %s: a known difference (%s): C++ %s, Rust %s'
                               % (what, known[what], got['C++'], got['Rust (unix)']))
                    continue
                self.check(alike, 'robust: a client that upgrades on /p2p and sends %s: the Rust node does what the C++ node does: %s%s'
                           % (what, got.get('C++', got), '' if alike else '; Rust: %s' % got))
            self.report['robust'] = {'cases': results, 'baseline': base}
            # Nothing is left behind, and the peers did not notice.
            deadline = time.time() + 30
            now = rs1.sockets()
            while now != base and time.time() < deadline:
                time.sleep(0.5)
                now = rs1.sockets()
            self.check(now == base, 'robust: the Rust node\'s socket set is back at its baseline after %d misbehaving clients: %s (before: %s)'
                       % (sum(len(g) for _, g in results), now, base))
            after_rs, after_b = connections(rs1.peer_list()), connections(self.cpp_peers(b))
            self.check(after_rs == before_rs, 'robust: the Rust node\'s peer connections are the %d it had before (C++ b: %s)'
                       % (len(before_rs), 'the same' if after_b == before_b else 'it lists %d more: the sockets it keeps' % (len(after_b) - len(before_b))))
            h0 = self.head(c1)
            activity(seconds=6)
            h1 = self.head(c1)
            ha = self.head(a)
            self.check(h0 and h1 and ha and h1['blockNum'] > h0['blockNum'] and ha['blockNum'] - h1['blockNum'] <= 2,
                       'robust: C++ node c1 still follows the producer through the Rust node (block %s, the producer %s)' % (h1 and h1['blockNum'], ha and ha['blockNum']))
            provoked.append((t_robust - 1, time.time() + 1))
            self.report['robust']['after'] = now

        # ---- the end: one block for everybody ----
        activity(seconds=5)
        self.step('setSnapTime off',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}))
        settle = self.head(a)['blockNum'] + 6
        wait_cpp(a, settle, timeout=60)
        # Everybody is at the head, at the same moment, before the producer
        # stops: a node that is still syncing takes the producer's close
        # frame only after the blocks before it, and the producer waits for
        # its answer. (A Rust node that serves peers while it syncs gains
        # about half a block a second on the chain in a debug build.)
        deadline = time.time() + 600
        behind = None
        while time.time() < deadline:
            ha = self.head(a)
            behind = []
            for cn in cpp_followers:
                h = self.head(cn)
                if ha is None or h is None or h['blockNum'] < ha['blockNum'] - 2:
                    behind.append((cn.hostname, h and h['blockNum']))
            for rs in rust_nodes:
                h = rs.head()
                if ha is None or h is None or h < ha['blockNum'] - 2:
                    behind.append((rs.name, h))
            if not behind:
                break
            time.sleep(1)
        self.check(not behind, 'every node is within two blocks of the producer before it stops%s' % ('' if not behind else ': behind: %s (the producer: %s)' % (behind, self.head(a) and self.head(a)['blockNum'])))
        complaints = {n.hostname: unprovoked(self.cpp_complaints(n)) for n in [a] + cpp_followers}
        a.shutdown()
        time.sleep(1.0)
        ids_a = self.cpp_ids(a)
        final_a = max(ids_a)
        for rs in rust_nodes:
            wait_rs(rs, final_a, timeout=60)
        heads = {}
        for cn in cpp_followers:
            self.stable_head(lambda: self.head(cn), seconds=3, timeout=30)
            heads[cn.hostname] = self.head(cn)
        # The Rust nodes stop first. A C++ node that is told to shut down
        # while a peer of its `--peer` list is up dials it again from its
        # close handler, and then waits for that new connection to end:
        # it does not exit (the harness kills it after 10 s, which leaves
        # its database for the next start to recover). Seen with three C++
        # nodes that peer with each other; nothing of the Rust node's.
        final = {}
        for rs in rust_nodes:
            final[rs.name] = rs.status()
            code = rs.stop(signal.SIGTERM)
            self.check(code == 0, '%s stopped on SIGTERM with status %s' % (rs.name, code))
        for cn in cpp_followers:
            cn.shutdown()
        hung = [cn.hostname for cn in cpp_followers if not re.search(r'\]: Shutdown\s*$', self.cpp_log(cn)[-400:])]
        if hung:
            self.note('C++ nodes that did not exit within 10 s of POST /shutdown and were killed: %s' % hung)
        self.report['cpp_shutdown_hung'] = hung
        reference_only = ('ce', 'cf', 'cg')
        dump_a = os.path.join(out, 'a.statedump')
        self.tester_statedump(a.dir, dump_a)
        for cn in cpp_followers:
            if cn.hostname in hung and cn.hostname in reference_only:
                continue
            ids = self.cpp_ids(cn)
            common = sorted(set(ids) & set(ids_a))
            differ = [n for n in common if ids[n] != ids_a[n]]
            h = heads[cn.hostname]
            self.check(h is not None and h['blockNum'] == final_a and not differ,
                       'C++ node %s ended on block %s (the producer: %d); %d block ids equal to the producer\'s'
                       % (cn.hostname, h and h['blockNum'], final_a, len(common)))
            try:
                path = os.path.join(out, cn.hostname + '.statedump')
                self.tester_statedump(cn.dir, path)
                ok, rows, text = self.compare_dumps('the state of C++ node %s against the C++ producer' % cn.hostname, dump_a, path)
                self.check(ok, text)
            except Exception as e:
                self.check(False, 'state of %s: %s' % (cn.hostname, str(e)[:300]))
            lines = complaints[cn.hostname]
            p2p = [line for line in lines if '[p2p]' in line or '[peer ' in line or '[consensus]' in line]
            self.check(not p2p, 'C++ node %s logged nothing above info about a peer or consensus (%d lines above info in all)' % (cn.hostname, len(lines)))
            for line in p2p[:6]:
                self.note('%s: %s' % (cn.hostname, line[:260]))
        for rs in rust_nodes:
            s = final[rs.name]
            self.check(s is not None and s['head']['blockNum'] == final_a and s['head']['id'].upper() == ids_a[final_a],
                       '%s ended on the last block of the C++ producer (%d)' % (rs.name, final_a))
            try:
                path = os.path.join(out, rs.name + '.statedump')
                rs.dump(path)
                ok, rows, text = self.compare_dumps('the state of %s against the C++ producer' % rs.name, dump_a, path)
                self.check(ok, text)
            except Exception as e:
                self.check(False, 'state of %s: %s' % (rs.name, str(e)[:300]))
            # A dial that failed is a warning in both nodes (the C++ one's
            # is on the http channel): the producer was stopped first, and
            # x-peers dials a peer that went away at once.
            dials = [line for line in rs.complaints() if 'x-peers.psibase.localhost/p2p' in line]
            lines = [line for line in rs.complaints() if line not in dials]
            said = [line for line in lines if line not in unprovoked(lines)]
            lines = unprovoked(lines)
            if said:
                self.note('%s about what the script provoked: %d lines above info, e.g. %s' % (rs.name, len(said), [x[:200] for x in said[:4]]))
            self.check(not lines, '%s logged nothing above info but %d failed dials of a peer that was down (%d other lines)' % (rs.name, len(dials), len(lines)))
            for line in lines[:6]:
                self.note('%s: %s' % (rs.name, line[:260]))
        lines = [line for line in complaints['a'] if '[p2p]' in line or '[peer ' in line or '[consensus]' in line]
        self.check(not lines, 'the C++ producer logged nothing above info about a peer or consensus (%d lines)' % len(lines))
        self.save(scenario, cluster, rust_nodes)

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
        self.tester_statedump(a.dir, dump_a)
        self.tester_statedump(x.dir, dump_x)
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

    # ---- phase: snapshot (plan T26) ------------------------------------------

    def write_rows(self, path, rows):
        """A snapshot file from [(db, key, value)]."""
        with open(path, 'wb') as f:
            f.write(SNAPSHOT_MAGIC.to_bytes(4, 'little') + (0).to_bytes(4, 'little'))
            for db, key, value in rows:
                f.write(db.to_bytes(4, 'little') + len(key).to_bytes(4, 'little') + key
                        + len(value).to_bytes(4, 'little') + value)

    def tool_lines(self, text):
        """What a load-snapshot program wrote, without the C++ tester's
        backtrace; an abort is its message."""
        lines = []
        for line in text.splitlines():
            line = line.rstrip()
            if not line or line == 'Generating backtrace...' or line.startswith('<wasm offset'):
                continue
            if line.startswith('tester wasm asserted: '):
                line = line[len('tester wasm asserted: '):]
            lines.append(line)
        return lines

    # What a load-snapshot program says about the SNAPSHOT: the lines the
    # two programs are held to. Whatever else is on the same stream (what
    # a storage library says about the machine it runs on, say) is not the
    # program's result and is not compared: two programs are not expected
    # to log alike.
    LOAD_RESULT_LINES = ('Verified signature', 'Good signature from ', 'Signature verification failed',
                         'Snapshot successfully loaded', 'Chain: ', 'Head: ')

    def load_result(self, code, lines):
        """The result of a load-snapshot run from the lines it wrote: the
        named lines, in order, and for a refusal the sentence it ended
        with (its last line)."""
        result = [line for line in lines if line.startswith(self.LOAD_RESULT_LINES)]
        if code != 0 and lines and not lines[-1].startswith(self.LOAD_RESULT_LINES):
            result.append(lines[-1])
        return result

    def cpp_load(self, directory, path):
        r = subprocess.run([self.psibase, 'load-snapshot', directory, path], capture_output=True, text=True, timeout=300)
        return r.returncode, self.load_result(r.returncode, self.tool_lines(r.stdout + r.stderr))

    def rs_load(self, directory, path):
        tool = os.path.join(os.path.dirname(self.psinoder), 'psinoder-load-snapshot')
        r = subprocess.run([tool, '--artifacts', self.rs_artifacts, directory, path],
                           capture_output=True, text=True, timeout=300)
        return r.returncode, self.load_result(r.returncode, self.tool_lines(r.stdout + r.stderr))

    def rs_dump_dir(self, directory, path, dbs='0,2'):
        """--dump-state of a directory no node runs on. Returns the line it prints."""
        r = subprocess.run([self.psinoder, directory, '--dump-state', path, '--dump-dbs', dbs,
                            '--artifacts', 'none'],
                           capture_output=True, text=True, timeout=180)
        if r.returncode != 0:
            raise Exception('--dump-state of %s failed: %s %s' % (directory, r.stdout[-300:], r.stderr[-300:]))
        return r.stdout.strip()

    def rs_tool(self, name):
        """A program of the Rust node, beside psinoder."""
        return os.path.join(os.path.dirname(self.psinoder), name)

    def rs_create(self, directory, path, blocks=False, gzip=False):
        """`psinoder-create-snapshot` of a stopped node's directory:
        (status, the lines it wrote)."""
        argv = [self.rs_tool('psinoder-create-snapshot')] + (['--blocks'] if blocks else []) + (['--gzip'] if gzip else [])
        r = subprocess.run(argv + [directory, path], capture_output=True, text=True, timeout=300)
        return r.returncode, self.tool_lines(r.stdout + r.stderr)

    def create_snapshot(self, node, directory, path, blocks=False):
        """`psibase create-snapshot` (the C++ tool) of a stopped node's
        directory. Every time, `psinoder-create-snapshot` of the same
        directory too (gap 12): it must write the same bytes, or fail when
        the C++ tool fails."""
        argv = ['create-snapshot'] + (['--blocks'] if blocks else []) + [directory, path]
        r = node.run_psibase(argv, check=False, capture_output=True, text=True)
        made = r.returncode == 0 and os.path.exists(path)
        what = '`psinoder-create-snapshot%s` of %s' % (' --blocks' if blocks else '', os.path.basename(directory))
        if not os.path.exists(self.rs_tool('psinoder-create-snapshot')):
            self.check(False, 'create: psinoder-create-snapshot is not beside psinoder')
        else:
            rs_path = os.path.join(self.work, 'rs-made-%d.snapshot' % len(self.checks))
            code, lines = self.rs_create(directory, rs_path, blocks)
            if made:
                same = code == 0 and os.path.exists(rs_path) and filecmp.cmp(path, rs_path, shallow=False)
                self.check(same, 'create: %s writes the file `psibase create-snapshot` writes, byte for byte (%d bytes)%s'
                           % (what, os.path.getsize(path), '' if same else ': status %s, %s bytes, %s'
                              % (code, os.path.exists(rs_path) and os.path.getsize(rs_path), ' / '.join(lines)[-300:])))
            else:
                cpp_lines = self.tool_lines(r.stdout + r.stderr)
                self.check(code != 0 and not os.path.exists(rs_path),
                           'create: %s fails where `psibase create-snapshot` fails, and leaves no file: %s (C++: %s)'
                           % (what, ' / '.join(lines)[-200:], ' / '.join(cpp_lines)[-200:]))
            if os.path.exists(rs_path):
                os.remove(rs_path)
        if not made:
            if os.path.exists(path):
                os.remove(path)
            raise Exception('create-snapshot of %s failed: %s' % (directory, (r.stdout + r.stderr)[-400:]))
        return path

    def snapshot_phase(self):
        """Snapshots with the Rust node in each role of
        programs/psinode/tests/test_snapshot.py: loading a snapshot file made
        by C++, receiving a snapshot from a C++ node over p2p, serving one to
        a C++ node, and being the directory `psibase create-snapshot` reads."""
        scenario = 'snapshot'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        work = os.path.join(self.work, scenario)
        cluster = self.cluster(scenario)
        rust_nodes = []
        a = self.cpp_node(cluster, 'a')
        self.say('snapshot: booting the C++ producer')
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)
        # A Rust node that follows from genesis for the whole run.
        rsg = RustNode(self, scenario, 'rsg', [a.socketpath]).start()
        rust_nodes.append(rsg)
        counter = [0]

        def activity(until_block=None, seconds=None, watch=()):
            """An account every second or so; samples how far `watch` are behind."""
            t_end = time.time() + (seconds or 10 ** 6)
            lag = {rs.name: [] for rs in watch}
            while time.time() < t_end:
                h = self.head(a)
                if until_block is not None and h is not None and h['blockNum'] >= until_block:
                    break
                try:
                    self.push_account(a, counter[0], 'snp')
                except Exception as e:
                    self.note('push: %s' % str(e)[:120])
                counter[0] += 1
                h = self.head(a)
                for rs in watch:
                    s = rs.status()
                    if s is not None and h is not None:
                        lag[rs.name].append(h['blockNum'] - s['head']['blockNum'])
                time.sleep(0.8)
            return lag
        half = self.args.snapshot_blocks // 2
        self.say('snapshot: activity up to block %d' % self.args.snapshot_blocks)
        activity(until_block=half)
        # (ONE KEY FOR THE ONE PRODUCER. A producer takes a key of its own
        # at most once a day (`takeKey`), and nothing else gives a seated
        # producer another key: the change from one key to a second that
        # this run made here is no longer in it.)
        activity(until_block=self.args.snapshot_blocks)
        failed_steps = [s for s in self.steps if not s['ok']]
        self.check(not failed_steps, 'the workload on the C++ chain ran (%d steps, %d failed)' % (len(self.steps), len(failed_steps)))

        # ---- the snapshot file ----
        head_at_stop = self.head(a)['blockNum']
        a.shutdown()
        snap = os.path.join(out, 'a-1.snapshot')
        snap_blocks = os.path.join(out, 'a-1.blocks.snapshot')
        self.step('create-snapshot a', lambda: self.create_snapshot(a, a.dir, snap), required=True)
        self.step('create-snapshot --blocks a', lambda: self.create_snapshot(a, a.dir, snap_blocks, blocks=True), required=False)
        a.start()
        rows = read_dump(snap)
        counts = {}
        for db, _, _ in rows:
            counts[db] = counts.get(db, 0) + 1
        self.say('snapshot: the file has %s rows per database; the chain was at block %d' % (sorted(counts.items()), head_at_stop))

        # C++ reference: the C++ tool loads it into a new C++ directory.
        e = self.cpp_node(cluster, 'e', start=False)
        code_e, lines_e = self.cpp_load(e.dir, snap)
        self.check(code_e == 0 and 'Snapshot successfully loaded' in lines_e, 'C++ load-snapshot into a new directory: %s' % ' / '.join(lines_e)[:300])
        dump_e = os.path.join(out, 'e-loaded.statedump')
        self.tester_statedump(e.dir, dump_e, dbs=('0', '2', '3', '4'))
        snap_head = None
        for line in lines_e:
            if line.startswith('Head: '):
                snap_head = int(line[6:14], 16)
        self.report['file'] = {'chain_head_at_stop': head_at_stop, 'snapshot_block': snap_head, 'rows': {str(k): v for k, v in counts.items()},
                               'bytes': os.path.getsize(snap)}

        # (file) the Rust tool loads the same file into an empty Rust database.
        rsf = RustNode(self, scenario, 'rsf', [a.socketpath])
        rust_nodes.append(rsf)
        code, lines = self.rs_load(rsf.dir, snap)
        self.check(code == 0 and lines == lines_e,
                   'file: psinoder-load-snapshot loads the C++ snapshot (block %s) with the result lines of the C++ tool: %s' % (snap_head, ' / '.join(lines)[:300]))
        dump_f = os.path.join(out, 'rsf-loaded.statedump')
        line = self.rs_dump_dir(rsf.dir, dump_f, dbs='0,2,3,4')
        self.note(line)
        ok, n, text = self.compare_dumps('file: the state the Rust tool loaded (service, native, block log, block proofs), against the C++ tool\'s', dump_e, dump_f)
        self.check(ok, text)
        self.report['file']['rows_equal_after_load'] = n if ok else 0
        if os.path.exists(snap_blocks):
            d_cpp = os.path.join(work, 'cpp-load-blocks')
            d_rs = os.path.join(work, 'rs-load-blocks')
            c1, l1 = self.cpp_load(d_cpp, snap_blocks)
            c2, l2 = self.rs_load(d_rs, snap_blocks)
            ok = (c1 == c2 and l1 == l2)
            text = ''
            if ok and c1 == 0:
                p1, p2 = os.path.join(out, 'cpp-load-blocks.statedump'), os.path.join(out, 'rs-load-blocks.statedump')
                self.tester_statedump(d_cpp, p1, dbs=('0', '2', '3', '4'))
                self.rs_dump_dir(d_rs, p2, dbs='0,2,3,4')
                ok, n, text = self.compare_dumps('with --blocks', p1, p2)
                os.remove(p1)
                os.remove(p2)
            self.check(ok, 'file: the snapshot with the whole block log (--blocks): both tools exit %s / %s and write the same; %s' % (c1, c2, text or ' / '.join(l2)[:200]))

        # (file) corrupted files: both tools, new directories.
        footer = [i for i, r in enumerate(rows) if r[0] == 0xffffffff]
        blocklog = [i for i, r in enumerate(rows) if r[0] == 3]
        proofs = [i for i, r in enumerate(rows) if r[0] == 4 and len(r[2]) > 8]
        service = [i for i, r in enumerate(rows) if r[0] == 0 and len(r[2]) > 8]
        native = [i for i, r in enumerate(rows) if r[0] == 2 and len(r[2]) > 8]

        def flip(index, at, bit=1):
            changed = list(rows)
            db, key, value = changed[index]
            value = bytearray(value)
            value[at] ^= bit
            changed[index] = (db, key, bytes(value))
            return changed

        def without(indexes):
            return [r for i, r in enumerate(rows) if i not in indexes]
        with open(snap, 'rb') as f:
            raw = f.read()
        cases = [
            ('a corrupted signature (one bit of the state signature)', flip(footer[-1], -5), None, True),
            ('a corrupted row (one bit of a service row)', flip(service[len(service) // 2], -1, 0x40), None, True),
            ('a corrupted row (one bit of a native row)', flip(native[-1], -1, 0x40), None, True),
            ('a truncated tail (cut inside the last row)', None, raw[:-20], True),
            ('a truncated tail (cut inside a service row)', None, raw[:len(raw) // 3], True),
            ('a truncated tail (the signatures cut off)', without(footer[1:]), None, True),
            ('a truncated tail (the footer cut off)', without(footer), None, True),
        ]
        for n, i in enumerate(blocklog):
            cases.append(('a producer set that does not chain (header %d of %d of the block log removed: block %d)'
                          % (n + 1, len(blocklog), int.from_bytes(rows[i][1], 'big')), without([i]), None, False))
        cases.append(('a producer set that does not chain (every header removed)', without(blocklog), None, True))
        for n, i in enumerate(proofs):
            cases.append(('a producer set that does not chain (one bit of the signature of block %d)' % int.from_bytes(rows[i][1], 'big'),
                          flip(i, -1), None, False))
        agreed, refused_both, accepted_both = 0, 0, 0
        chain_refusals = 0
        table = []
        for n, (name, changed, data, must_refuse) in enumerate(cases):
            path = os.path.join(work, 'corrupt-%02d.snapshot' % n)
            if data is not None:
                with open(path, 'wb') as f:
                    f.write(data)
            else:
                self.write_rows(path, changed)
            d_cpp = os.path.join(work, 'cpp-corrupt-%02d' % n)
            d_rs = os.path.join(work, 'rs-corrupt-%02d' % n)
            c1, l1 = self.cpp_load(d_cpp, path)
            c2, l2 = self.rs_load(d_rs, path)
            same = (c1 == c2 and l1 == l2)
            agreed += same
            table.append({'case': name, 'cpp': [c1, l1], 'rust': [c2, l2]})
            if c2 != 0:
                # the Rust database is as a new one
                line = self.rs_dump_dir(d_rs, os.path.join(work, 'corrupt.statedump'))
                empty = ('head=1 ' in line and line.endswith('rows=0:0,2:0'))
                refused_both += (c1 != 0)
                chain_refusals += ('does not chain' in name)
                self.check(same and empty and c1 != 0,
                           'file: %s: refused by both with the same words (%s); the Rust database is empty afterwards (%s)'
                           % (name, ' / '.join(l2)[:200], line[:80]))
                if not same:
                    self.note('C++ (%s): %s' % (c1, ' / '.join(l1)[:300]))
            else:
                accepted_both += (c1 == 0)
                self.check(same and not must_refuse,
                           'file: %s: accepted by both (the header is not one the producer chain needs): %s' % (name, ' / '.join(l2)[:160]))
                if not same:
                    self.note('C++ (%s): %s' % (c1, ' / '.join(l1)[:300]))
            for d in (d_cpp, d_rs):
                shutil.rmtree(d, ignore_errors=True)
            os.remove(path)
        self.check(chain_refusals >= 1, 'file: %d of the files whose producer set does not chain were refused (by both tools)' % chain_refusals)
        # ... and over a database that holds the good snapshot: unchanged.
        path = os.path.join(work, 'corrupt-sig.snapshot')
        self.write_rows(path, flip(footer[-1], -5))
        c2, l2 = self.rs_load(rsf.dir, path)
        dump_f2 = os.path.join(out, 'rsf-after-refusal.statedump')
        self.rs_dump_dir(rsf.dir, dump_f2, dbs='0,2,3,4')
        with open(dump_f, 'rb') as f1, open(dump_f2, 'rb') as f2:
            unchanged = f1.read() == f2.read()
        self.check(c2 != 0 and unchanged, 'file: a refused file leaves a database that holds a snapshot unchanged (%s)' % ' / '.join(l2)[:200])
        os.remove(path)
        os.remove(dump_f2)
        self.report['file']['corrupted'] = {'cases': len(cases), 'same_words': agreed, 'refused_by_both': refused_both, 'accepted_by_both': accepted_both}
        with open(os.path.join(out, 'corrupted-files.json'), 'w') as f:
            json.dump(table, f, indent=1)

        # ---- the nodes ----
        # e: the C++ node loaded from the file; follows a. Serves snapshots.
        # (e is a name of this test, on a database that was loaded a moment
        # ago: nothing was ever signed as e. The harness does not say so by
        # itself for a directory that is not empty, psinode.py new_producer.)
        e.start(skip_record_wait=True)
        e.connect(a)
        # rsf: the Rust node loaded from the file; follows a.
        rsf.start()
        # rss: a second Rust node loaded from the file. It dials a (to
        # follow) and h, a C++ node with an empty database whose only peer
        # it is: h is behind this node's block log, so it is served a snapshot.
        h = self.cpp_node(cluster, 'h')
        rss = RustNode(self, scenario, 'rss', [a.socketpath, h.socketpath])
        rust_nodes.append(rss)
        code, lines = self.rs_load(rss.dir, snap)
        self.check(code == 0, 'serve: a second Rust database loaded from the file (%s)' % ' / '.join(lines)[-120:])
        rss.start()
        # rsp: a Rust node with an empty database whose peers are e (which
        # serves it a snapshot) and h2, a C++ node with an empty database
        # that is connected before the snapshot arrives (test_snapshot.py's
        # `h`): rsp passes the snapshot on.
        h2 = self.cpp_node(cluster, 'h2')
        rsp = RustNode(self, scenario, 'rsp', [e.socketpath, h2.socketpath]).start()
        rust_nodes.append(rsp)
        # g: a C++ node with an empty database, served by e (the reference
        # for a node that got its state over p2p).
        g = self.cpp_node(cluster, 'g')
        g.connect(e)
        # Behind relays that change the transfer once: a Rust and a C++ node each.
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)

        def corrupting_relay(name, kind):
            path = os.path.join(work, name + '.sock')
            self.spawn([self.tool('ws-relay'), '--listen', path, '--target', e.socketpath,
                        '--out', os.path.join(out, name + '.p2pcap'), '--seconds', str(self.args.time_limit),
                        '--corrupt', kind],
                       os.path.join(out, 'logs', name + '.log'))
            for _ in range(100):
                if os.path.exists(path):
                    break
                time.sleep(0.05)
            return path
        relays = {}
        bad_rs, bad_cpp = {}, {}
        for kind in ('part@3', 'snapsig@0'):
            tag = kind.split('@')[0]
            relays['rs-' + tag] = corrupting_relay('relay-rs-' + tag, kind)
            relays['cpp-' + tag] = corrupting_relay('relay-cpp-' + tag, kind)
            bad_rs[tag] = RustNode(self, scenario, 'rs' + tag, [relays['rs-' + tag]]).start()
            rust_nodes.append(bad_rs[tag])
            bad_cpp[tag] = self.cpp_node(cluster, 'c' + tag)
            self.connect_via(bad_cpp[tag], relays['cpp-' + tag])

        # (receive)
        def wait_applied(rs, timeout=240):
            deadline = time.time() + timeout
            while time.time() < deadline:
                s = rs.status()
                if s is not None and s['snapshot']['applied'] >= 1:
                    return s
                if not rs.alive():
                    raise Exception('%s exited with %s' % (rs.name, rs.child.returncode))
                time.sleep(0.25)
            raise TimeoutError('%s did not load a snapshot: %s' % (rs.name, rs.status()))
        try:
            s = wait_applied(rsp)
            snapshot_rsp = s['snapshot']
            self.check(True, 'receive: rsp (empty) loaded a snapshot over p2p from C++ node e: block %d, %d headers, %d parts, %d rows'
                       % (snapshot_rsp['appliedBlock']['blockNum'], snapshot_rsp['headersReceived'], snapshot_rsp['partsReceived'], snapshot_rsp['rowsReceived']))
            self.report['receive'] = dict(snapshot_rsp)
        except Exception as ex:
            self.check(False, 'receive: rsp loaded a snapshot over p2p from C++ node e: %s' % str(ex)[:300])
        for tag, reason in (('part', 'State checksum does not match'), ('snapsig', 'signature invalid')):
            rs, cn = bad_rs[tag], bad_cpp[tag]
            deadline = time.time() + 120
            seen_rs = seen_cpp = None
            while time.time() < deadline and not (seen_rs and seen_cpp):
                m = re.search(r'\] \[warning\][^\n]*?: ([^\n]*%s[^\n]*)$' % re.escape(reason), rs.log_text(), re.M)
                seen_rs = m.group(1) if m else None
                m = re.search(r'\] \[warning\][^\n]*?: ([^\n]*%s[^\n]*)$' % re.escape(reason), self.cpp_log(cn), re.M)
                seen_cpp = m.group(1).strip() if m else None
                time.sleep(0.5)
            self.check(seen_rs is not None and seen_cpp is not None and seen_rs == seen_cpp,
                       'receive: behind a relay that changes %s, the Rust node refuses the snapshot as the C++ node does: "%s" (C++: "%s")'
                       % ({'part': 'one bit of one row of a part', 'snapsig': 'one bit of a signature'}[tag], seen_rs, seen_cpp))
            # The relay changes one transfer; the next one is clean. The Rust
            # node reconnects by itself; the C++ node is told to.
            try:
                self.connect_via(cn, relays['cpp-' + tag])
            except Exception as ex:
                self.note('reconnecting %s: %s' % (cn.hostname, str(ex)[:120]))
            try:
                s = wait_applied(rs, timeout=120)
                self.check(True, 'receive: after the refused transfer, %s reconnected and loaded a clean snapshot (block %d)' % (rs.name, s['snapshot']['appliedBlock']['blockNum']))
            except Exception as ex:
                self.check(False, 'receive: after the refused transfer, %s loaded a clean snapshot: %s' % (rs.name, str(ex)[:300]))

        # (serve) h got a snapshot from rss; h2 from rsp.
        for cn, rs, how in ((h, rss, 'whose block log starts at the snapshot it was loaded from'),
                            (h2, rsp, 'which had just received that snapshot itself')):
            deadline = time.time() + 180
            got = None
            while time.time() < deadline and got is None:
                if self.head(cn) is not None:
                    got = self.head(cn)
                time.sleep(0.5)
            text = self.cpp_log(cn)
            said = 'Receiving snapshot from peer' in text
            m = re.search(r'Verifying snapshot with producers: (\S+)', text)
            s = rs.status()
            self.check(got is not None and said and s is not None and s['snapshot']['sent'] >= 1,
                       'serve: C++ node %s (empty, its only peer the Rust node %s, %s) received a snapshot from it (%s; producers %s) and has a head: %s; %s sent %s headers, %s parts, %s rows'
                       % (cn.hostname, rs.name, how, 'it logged "Receiving snapshot from peer"' if said else 'no "Receiving snapshot from peer" in its log',
                          m.group(1) if m else '?', got and got['blockNum'], rs.name,
                          s and s['snapshot']['headersSent'], s and s['snapshot']['partsSent'], s and s['snapshot']['rowsSent']))
            self.report.setdefault('serve', {})[cn.hostname] = s and dict(s['snapshot'])

        # ---- follow ----
        followers = [rsg, rsf, rss, rsp] + list(bad_rs.values())
        self.say('snapshot: %d s of following' % self.args.snapshot_follow)
        t_follow = time.time()
        lag = activity(seconds=self.args.snapshot_follow, watch=followers)
        for rs in followers:
            samples = lag[rs.name]
            self.check(len(samples) >= 10 and max(samples[len(samples) // 3:]) <= 3,
                       'follow: %s over %.0f s: %d samples, at most %s blocks behind the C++ head (after the first third: %s)'
                       % (rs.name, time.time() - t_follow, len(samples), samples and max(samples), samples and max(samples[len(samples) // 3:])))
        self.report['follow'] = {'seconds': round(time.time() - t_follow), 'max_lag': {k: (max(v) if v else None) for k, v in lag.items()}}

        # ---- the end: one last signed checkpoint, then everything stops ----
        self.step('setSnapTime off', lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}), required=True)
        self.step('blocks', lambda: self.wait_blocks(a, 6, timeout=120), required=True)
        cpp_followers = [e, g, h, h2] + list(bad_cpp.values())
        final = self.head(a)['blockNum']
        for rs in followers:
            try:
                rs.wait_head(final, timeout=90)
            except Exception as ex:
                self.note('catching up: %s' % str(ex)[:200])
        for cn in cpp_followers:
            try:
                self.wait_head(cn, final, timeout=90)
            except Exception as ex:
                self.note('catching up: %s' % str(ex)[:200])
        complaints = {n.hostname: self.cpp_complaints(n) for n in [a] + cpp_followers}
        a.shutdown()
        time.sleep(1.5)
        ids_a = self.cpp_ids(a)
        final_a = max(ids_a)
        for rs in followers:
            try:
                rs.wait_head(final_a, timeout=30)
            except Exception as ex:
                self.note('settling: %s' % str(ex)[:200])
        for cn in cpp_followers:
            try:
                self.wait_head(cn, final_a, timeout=30)
            except Exception as ex:
                self.note('settling: %s' % str(ex)[:200])
        heads = {}
        statuses = {}
        for rs in followers:
            s = rs.status()
            statuses[rs.name] = s
            heads[rs.name] = s and s['head']['blockNum']
        for cn in cpp_followers:
            hh = self.head(cn)
            heads[cn.hostname] = hh and hh['blockNum']
        for cn in cpp_followers:
            try:
                cn.shutdown()
            except Exception as ex:
                self.note('shutdown of %s: %s' % (cn.hostname, str(ex)[:120]))
        for rs in followers:
            code = rs.stop(signal.SIGTERM)
            self.check(code == 0, '%s stopped on SIGTERM with status %s' % (rs.name, code))
        self.note('the producer ended on block %d; heads: %s' % (final_a, heads))

        # block ids
        for rs in followers:
            ids = rs.accepted()
            common = sorted(set(ids) & set(ids_a))
            differ = [n for n in common if ids[n] != ids_a[n]]
            s = statuses[rs.name]
            self.check(heads[rs.name] == final_a and common and not differ,
                       '%s ended on block %s (the producer: %d); %d block ids (blocks %s to %s) equal to the ids the C++ producer logged; %s state checksums verified against signed ones, %s consensus failures'
                       % (rs.name, heads[rs.name], final_a, len(common), common and common[0], common and common[-1],
                          s and s['checksumsVerified'], len(re.findall(r'Consensus failure', rs.log_text()))))
            self.report.setdefault('ids', {})[rs.name] = len(common)

        # state, row for row
        dump_a = os.path.join(out, 'a.statedump')
        self.tester_statedump(a.dir, dump_a)
        for cn in cpp_followers:
            path = os.path.join(out, cn.hostname + '.statedump')
            try:
                self.tester_statedump(cn.dir, path)
                ok, n, text = self.compare_dumps('C++ node %s against the C++ producer' % cn.hostname, dump_a, path)
                if cn in (h, h2):
                    self.check(ok, 'serve: the state of ' + text)
                else:
                    self.note(text)
                os.remove(path)
            except Exception as ex:
                (self.check(False, 'serve: state of %s: %s' % (cn.hostname, str(ex)[:300])) if cn in (h, h2) else self.note('state of %s: %s' % (cn.hostname, str(ex)[:200])))
        for rs in followers:
            path = os.path.join(out, rs.name + '.statedump')
            try:
                rs.dump(path)
                ok, n, text = self.compare_dumps('the state of %s at the end, against the C++ producer' % rs.name, dump_a, path)
                self.check(ok, text)
                self.report.setdefault('rows', {})[rs.name] = n
                os.remove(path)
            except Exception as ex:
                self.check(False, 'the state of %s at the end: %s' % (rs.name, str(ex)[:300]))

        # (create) `psibase create-snapshot` of every directory.
        import hashlib
        made = {}
        files = {}
        for name, directory in [('a', a.dir)] + [(rs.name, rs.dir) for rs in followers] + [(cn.hostname, cn.dir) for cn in cpp_followers]:
            path = os.path.join(out, name + '-final.snapshot')
            try:
                self.create_snapshot(a, directory, path)
                with open(path, 'rb') as f:
                    data = f.read()
                made[name] = (len(data), hashlib.sha256(data).hexdigest())
                files[name] = path
            except Exception as ex:
                made[name] = 'failed: %s' % str(ex)[:300]
        self.report['create_snapshot'] = {k: (v if isinstance(v, str) else list(v)) for k, v in made.items()}

        def describe(name):
            v = made[name]
            return v if isinstance(v, str) else '%d bytes, sha256 %s...' % (v[0], v[1][:16])

        def rows_without_empty_proofs(name):
            return [r for r in read_dump(files[name]) if not (r[0] == 4 and len(r[2]) == 0)]
        how_started = {'rsg': 'followed from genesis', 'rsf': 'started from the snapshot file', 'rss': 'started from the snapshot file and served it',
                       'rsp': 'got its state over p2p from a C++ node', 'rspart': 'got its state over p2p after a refused transfer',
                       'rssnapsig': 'got its state over p2p after a refused transfer'}
        over_p2p = ('rsp', 'rspart', 'rssnapsig')
        self.note('create-snapshot of the C++ producer: %s' % describe('a'))
        for cn in cpp_followers:
            self.note('create-snapshot of C++ node %s: %s%s' % (cn.hostname, describe(cn.hostname),
                                                              ' (identical to the producer\'s)' if made[cn.hostname] == made['a'] else ''))
        for rs in followers:
            name = rs.name
            if not isinstance(made['a'], tuple) or not isinstance(made[name], tuple):
                self.check(False, 'create: `psibase create-snapshot` of %s (%s): %s; the producer: %s' % (name, how_started.get(name, ''), describe(name), describe('a')))
                continue
            if made[name] == made['a']:
                self.check(True, "create: `psibase create-snapshot` of %s's directory (%s) is byte-identical to that of the C++ producer's (%s)"
                           % (name, how_started.get(name, ''), describe(name)))
            elif name in over_p2p:
                # A node that got its state over p2p (C++ or Rust) has no
                # block proof row for a header that carries no signature;
                # the producer has one with an empty value. Compare with the
                # C++ node that got its state the same way, and with the
                # producer's file less those rows.
                same_as_g = isinstance(made.get('g'), tuple) and made[name] == made['g']
                same_less = rows_without_empty_proofs(name) == rows_without_empty_proofs('a')
                self.check(same_as_g and same_less,
                           "create: `psibase create-snapshot` of %s's directory (%s): %s; byte-identical to that of C++ node g, which got its state the same way: %s; equal to the producer's (%s) but for the producer's block proof rows with an empty value: %s"
                           % (name, how_started.get(name, ''), describe(name), same_as_g, describe('a'), same_less))
            else:
                self.check(False, "create: `psibase create-snapshot` of %s's directory (%s) differs from the producer's: %s against %s"
                           % (name, how_started.get(name, ''), describe(name), describe('a')))
        for path in files.values():
            if os.path.basename(path) not in ('a-final.snapshot',):
                os.remove(path)

        # the C++ nodes that were served by Rust nodes are content
        for cn in (h, h2):
            lines = complaints[cn.hostname]
            self.check(not lines, 'serve: C++ node %s, whose only peer was a Rust node, logged nothing above info (%d lines)' % (cn.hostname, len(lines)))
            for line in lines[:6]:
                self.note('%s: %s' % (cn.hostname, line[:260]))
        for cn in (a, e):
            lines = complaints[cn.hostname]
            self.note('C++ node %s: %d lines above info' % (cn.hostname, len(lines)))
            for line in lines[:6]:
                self.note('%s: %s' % (cn.hostname, line[:260]))
        for name in ('a-1.blocks.snapshot', 'e-loaded.statedump', 'rsf-loaded.statedump', 'a.statedump'):
            path = os.path.join(out, name)
            if os.path.exists(path):
                os.remove(path)
        self.save(scenario, cluster, rust_nodes)

    # ---- phase: snapshot-cluster (plan T26; programs/psinode/tests/test_snapshot.py) ----

    def snapshot_cluster_phase(self):
        """test_snapshot.py with Rust nodes: four C++ producers go CFT (3),
        BFT (4), CFT (3) with signed state checkpoints, so the snapshot's
        header chain has a change into BFT and one out of it (proved by a
        BlockConfirm of both producer sets). Then the roles of the C++
        test's nodes: e (loaded from the file) is a C++ node and a Rust
        node; g (empty, gets a snapshot from e) is a C++ node and a Rust
        node; h (empty, behind a node that loaded a snapshot) is a C++ node
        behind a Rust node, twice."""
        scenario = 'snapshot-cluster'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        names = ['a', 'b', 'c', 'd']
        nodes = [self.cpp_node(cluster, n) for n in names]
        a, b, c, d = nodes
        rust_nodes = []
        self.say('snapshot-cluster: booting')
        self.step('boot', lambda: a.boot(packages=['Minimal', 'Explorer', 'AuthSig']), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        for lower, upper in ((a, b), (b, c), (c, d), (a, c), (b, d), (a, d)):
            self.step('%s connects to %s' % (upper.hostname, lower.hostname),
                      lambda upper=upper, lower=lower: upper.connect(lower), required=True)
        for n in (b, c, d):
            self.step('%s syncs' % n.hostname, lambda n=n: self.wait_head(n, self.head(a)['blockNum']), required=True)
        # A Rust node that follows from genesis through every change.
        rsg = RustNode(self, scenario, 'rsg', [b.socketpath, c.socketpath]).start()
        rust_nodes.append(rsg)
        auth = [{'name': n.producer, 'auth': self.new_key(n)} for n in nodes]

        # Transactions go to a until the snapshot file is made (a is the
        # only producer at first), to b afterwards.
        def producers(which, algorithm, timeout=120):
            a.set_producers(which, algorithm=algorithm)
            a.wait(predicates.producers_are([p['name'] for p in which]), timeout=timeout)

        def accounts(n, tag):
            for i in range(n):
                try:
                    self.push_account(a, i, tag)
                except Exception as ex:
                    self.note('push: %s' % str(ex)[:120])
                time.sleep(0.8)
        self.step('cft with a, b, c', lambda: producers(auth[0:3], 'cft'), required=True)
        self.step('blocks (cft)', lambda: self.wait_blocks(a, 4, timeout=120), required=True)
        self.step('bft with a, b, c, d', lambda: producers(auth, 'bft'), required=True)
        self.step('setSnapTime 2', lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 2}), required=True)
        accounts(6, 'sca')
        self.step('cft with a, b, c again', lambda: producers(auth[0:3], 'cft'), required=True)
        accounts(8, 'scb')
        self.step('blocks (cft)', lambda: self.wait_blocks(a, 4, timeout=120), required=True)

        # ---- the snapshot file, from producer a's directory ----
        a.shutdown()
        snap = os.path.join(out, 'a-1.snapshot')
        self.step('create-snapshot a', lambda: self.create_snapshot(a, a.dir, snap), required=True)
        a.start()
        for other in (b, c, d):
            try:
                a.connect(other)
            except Exception as ex:
                self.note('a reconnecting to %s: %s' % (other.hostname, str(ex)[:120]))
        rows = read_dump(snap)
        counts = {}
        for db, _, _ in rows:
            counts[db] = counts.get(db, 0) + 1
        self.say('snapshot-cluster: the file has %s rows per database' % sorted(counts.items()))
        e = self.cpp_node(cluster, 'e', start=False)
        code_e, lines_e = self.cpp_load(e.dir, snap)
        self.check(code_e == 0, 'C++ load-snapshot into a new directory: %s' % ' / '.join(lines_e)[:300])
        dump_e = os.path.join(out, 'e-loaded.statedump')
        self.tester_statedump(e.dir, dump_e, dbs=('0', '2', '3', '4'))
        rsf = RustNode(self, scenario, 'rsf', [b.socketpath, c.socketpath])
        rust_nodes.append(rsf)
        code, lines = self.rs_load(rsf.dir, snap)
        self.check(code == 0 and lines == lines_e,
                   'file: psinoder-load-snapshot loads the snapshot of the chain that went CFT, BFT, CFT (%d headers in its block log) with the result lines of the C++ tool: %s'
                   % (counts.get(3, 0), ' / '.join(lines)[:300]))
        dump_f = os.path.join(out, 'rsf-loaded.statedump')
        self.note(self.rs_dump_dir(rsf.dir, dump_f, dbs='0,2,3,4'))
        ok, n, text = self.compare_dumps('file: the state the Rust tool loaded (service, native, block log, block proofs), against the C++ tool\'s', dump_e, dump_f)
        self.check(ok, text)
        # A file whose BFT proof is damaged: one bit of the block data row
        # (the BlockConfirm of the header that ends the change from BFT).
        proof = [i for i, r in enumerate(rows) if r[0] == 65]   # nativeSubjective: the BlockDataRow
        if proof:
            changed = list(rows)
            db, key, value = changed[proof[-1]]
            value = bytearray(value)
            value[-3] ^= 1
            changed[proof[-1]] = (db, key, bytes(value))
            path = os.path.join(self.work, scenario, 'corrupt-proof.snapshot')
            self.write_rows(path, changed)
            d1, d2 = os.path.join(self.work, scenario, 'cpp-corrupt'), os.path.join(self.work, scenario, 'rs-corrupt')
            c1, l1 = self.cpp_load(d1, path)
            c2, l2 = self.rs_load(d2, path)
            self.check(c1 != 0 and c2 != 0 and l1 == l2,
                       'file: one bit of the BFT irreversibility proof in the file: refused by both with the same words (%s; C++: %s)'
                       % (' / '.join(l2)[:200], ' / '.join(l1)[:200]))
            os.remove(path)
            for dd in (d1, d2):
                shutil.rmtree(dd, ignore_errors=True)
        else:
            self.check(False, 'file: the snapshot has no block data row (no BFT proof): %s' % sorted(counts.items()))

        # ---- the nodes ----
        # (as in the snapshot phase: e is a new name on a loaded database)
        e.start(skip_record_wait=True)
        e.connect(b)
        e.connect(c)
        rsf.start()
        h = self.cpp_node(cluster, 'h')
        rss = RustNode(self, scenario, 'rss', [b.socketpath, h.socketpath])
        rust_nodes.append(rss)
        code, lines = self.rs_load(rss.dir, snap)
        self.check(code == 0, 'serve: a second Rust database loaded from the file')
        rss.start()
        h2 = self.cpp_node(cluster, 'h2')
        rsp = RustNode(self, scenario, 'rsp', [e.socketpath, h2.socketpath]).start()
        rust_nodes.append(rsp)
        g = self.cpp_node(cluster, 'g')
        g.connect(e)
        deadline = time.time() + 240
        s = None
        while time.time() < deadline:
            s = rsp.status()
            if s is not None and s['snapshot']['applied'] >= 1:
                break
            time.sleep(0.25)
        ok = s is not None and s['snapshot']['applied'] >= 1
        self.check(ok, 'receive: rsp (empty) loaded a snapshot over p2p from C++ node e: %s' % (s and s['snapshot']))
        text = rsp.log_text()
        m = re.search(r'Verifying snapshot with producers: (\S+)', text)
        self.note('rsp verified the snapshot with producers %s' % (m.group(1) if m else '?'))
        for cn, rs in ((h, rss), (h2, rsp)):
            deadline = time.time() + 180
            got = None
            while time.time() < deadline and got is None:
                got = self.head(cn)
                time.sleep(0.5)
            said = 'Receiving snapshot from peer' in self.cpp_log(cn)
            s = rs.status()
            self.check(got is not None and said and s is not None and s['snapshot']['sent'] >= 1,
                       'serve: C++ node %s (empty, its only peer the Rust node %s) received a snapshot from it (%s) and has a head: %s; %s sent %s headers, %s parts, %s rows'
                       % (cn.hostname, rs.name, '"Receiving snapshot from peer"' if said else 'not logged', got and got['blockNum'], rs.name,
                          s and s['snapshot']['headersSent'], s and s['snapshot']['partsSent'], s and s['snapshot']['rowsSent']))
        followers = [rsg, rsf, rss, rsp]
        cpp_followers = [e, g, h, h2]
        self.say('snapshot-cluster: %d s of following' % self.args.snapshot_follow)
        t_end = time.time() + self.args.snapshot_follow
        lag = {rs.name: [] for rs in followers}
        i = 0
        while time.time() < t_end:
            try:
                self.push_account(b, i, 'scf')
            except Exception as ex:
                self.note('push: %s' % str(ex)[:120])
            i += 1
            hb = self.head(b)
            for rs in followers:
                s = rs.status()
                if s is not None and hb is not None:
                    lag[rs.name].append(hb['blockNum'] - s['head']['blockNum'])
            time.sleep(0.8)
        for rs in followers:
            samples = lag[rs.name]
            self.check(len(samples) >= 10 and max(samples[len(samples) // 3:]) <= 3,
                       'follow: %s: %d samples, at most %s blocks behind C++ producer b (after the first third: %s)'
                       % (rs.name, len(samples), samples and max(samples), samples and max(samples[len(samples) // 3:])))

        # ---- the end ----
        self.step('setSnapTime off', lambda: b.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}), required=True)
        self.step('blocks', lambda: self.wait_blocks(b, 6, timeout=120), required=True)
        failed_steps = [s for s in self.steps if not s['ok']]
        self.check(not failed_steps, 'the cluster went through every step (%d steps, %d failed)' % (len(self.steps), len(failed_steps)))
        complaints = {n.hostname: self.cpp_complaints(n) for n in (h, h2)}
        # Stop the producers (b last); everything else settles on b's last block.
        for n in (a, c, d):
            try:
                n.shutdown()
            except Exception:
                pass
        time.sleep(1)
        b.shutdown()
        time.sleep(1.5)
        self.stable_head(lambda: self.head(e), seconds=3, timeout=30)
        last = None
        for _ in range(40):
            now = [(rs.status() or {}).get('head') for rs in followers]
            if now == last:
                break
            last = now
            time.sleep(0.5)
        heads = {}
        statuses = {}
        for rs in followers:
            s = rs.status()
            statuses[rs.name] = s
            heads[rs.name] = s and (s['head']['blockNum'], s['head']['id'].upper())
        ids_e = self.cpp_ids(e)
        for cn in cpp_followers:
            hh = self.head(cn)
            heads[cn.hostname] = hh and hh['blockNum']
        head_e = heads['e']
        for cn in cpp_followers:
            try:
                cn.shutdown()
            except Exception as ex:
                self.note('shutdown of %s: %s' % (cn.hostname, str(ex)[:120]))
        ids_e = self.cpp_ids(e)
        for rs in followers:
            code = rs.stop(signal.SIGTERM)
            self.check(code == 0, '%s stopped on SIGTERM with status %s' % (rs.name, code))
        self.note('heads at the end: %s' % heads)
        ids_all = {}
        for n in nodes:
            ids_all.update(self.cpp_ids(n))
        for rs in followers:
            ids = rs.accepted()
            common = sorted(set(ids) & set(ids_e))
            differ = [n for n in common if ids[n] != ids_e[n]]
            s = statuses[rs.name]
            self.check(heads[rs.name] is not None and heads[rs.name][0] == head_e and heads[rs.name][1] == ids_e.get(head_e) and common and not differ,
                       '%s ended on block %s, as C++ node e (%s); %d block ids (blocks %s to %s) equal to the ids e logged; %s signed state checksums verified, %s consensus failures, %s peers disconnected for an error'
                       % (rs.name, heads[rs.name] and heads[rs.name][0], head_e, len(common), common and common[0], common and common[-1],
                          s and s['checksumsVerified'], len(re.findall(r'Consensus failure', rs.log_text())), s and s['peersDisconnectedForError']))

        # state, row for row, against C++ node e (a follower as they are)
        dump_ref = os.path.join(out, 'e.statedump')
        self.tester_statedump(e.dir, dump_ref)
        for cn in (b, g, h, h2):
            path = os.path.join(out, cn.hostname + '.statedump')
            try:
                self.tester_statedump(cn.dir, path)
                ok, n, text = self.compare_dumps('C++ node %s against C++ node e' % cn.hostname, dump_ref, path)
                if cn in (h, h2):
                    self.check(ok, 'serve: the state of ' + text)
                else:
                    self.note(text)
                os.remove(path)
            except Exception as ex:
                (self.check(False, 'serve: state of %s: %s' % (cn.hostname, str(ex)[:300])) if cn in (h, h2) else self.note('state of %s: %s' % (cn.hostname, str(ex)[:200])))
        for rs in followers:
            path = os.path.join(out, rs.name + '.statedump')
            try:
                rs.dump(path)
                ok, n, text = self.compare_dumps('the state of %s at the end, against C++ node e' % rs.name, dump_ref, path)
                self.check(ok, text)
                os.remove(path)
            except Exception as ex:
                self.check(False, 'the state of %s at the end: %s' % (rs.name, str(ex)[:300]))

        # (create) With several producers the signatures a node holds for a
        # checkpoint depend on where it sits: they are recorded in the order
        # they arrive, and (seen between C++ nodes too) a node with one way
        # to the producers gets only some of them. So beside the byte
        # comparison: the rows other than the footer's signatures must be
        # the producer's (but for the empty block proofs of a node that got
        # its state over p2p), and the signatures must be some of the
        # producer's.
        import hashlib
        made, parts = {}, {}

        def split(path):
            rows = read_dump(path)
            sigs = sorted(r for r in rows if r[0] == 0xffffffff and r[1][:3] == b'\x00\x01\x00')
            body = [r for r in rows if not (r[0] == 0xffffffff and r[1][:3] == b'\x00\x01\x00')]
            return body, [r for r in body if not (r[0] == 4 and len(r[2]) == 0)], sigs
        for name, directory in [(n.hostname, n.dir) for n in (b, e, g, h, h2)] + [(rs.name, rs.dir) for rs in followers]:
            path = os.path.join(out, name + '-final.snapshot')
            try:
                self.create_snapshot(b, directory, path)
                with open(path, 'rb') as f:
                    data = f.read()
                made[name] = (len(data), hashlib.sha256(data).hexdigest())
                parts[name] = split(path)
                os.remove(path)
            except Exception as ex:
                made[name] = 'failed: %s' % str(ex)[:300]
        self.report['create_snapshot'] = {k: (v if isinstance(v, str) else list(v)) for k, v in made.items()}
        for name in ('b', 'e', 'g', 'h', 'h2'):
            self.note('create-snapshot of C++ node %s: %s' % (name, made[name] if isinstance(made[name], str)
                                                              else '%d bytes, sha256 %s..., %d signatures' % (made[name][0], made[name][1][:16], len(parts[name][2]))))
        how_started = {'rsg': 'followed from genesis; peers b and c', 'rsf': 'started from the snapshot file; peers b and c',
                       'rss': 'started from the snapshot file and served it; one peer among the producers, b',
                       'rsp': 'got its state over p2p from C++ node e, its only way to the producers'}
        for rs in followers:
            name = rs.name
            if name not in parts or 'b' not in parts or 'g' not in parts:
                self.check(False, 'create: `psibase create-snapshot` of %s: %s; of b: %s' % (name, made.get(name), made.get('b')))
                continue
            twins = [other for other in ('b', 'e', 'g', 'h', 'h2') if made[other] == made[name]]
            over_p2p = name == 'rsp'
            body_ok = parts[name][1] == parts['b'][1] if over_p2p else parts[name][0] == parts['b'][0]
            sigs_ok = len(parts[name][2]) >= 1 and all(sig in parts['b'][2] for sig in parts[name][2])
            self.check(body_ok and sigs_ok and (twins or not over_p2p),
                       "create: `psibase create-snapshot` of %s's directory (%s): %d bytes, %d of producer b's %d signatures; byte-identical to that of C++ node(s) %s; every row but the signatures equal to producer b's%s: %s; its signatures are among b's: %s"
                       % (name, how_started[name], made[name][0], len(parts[name][2]), len(parts['b'][2]), ', '.join(twins) or 'none',
                          " (less b's block proof rows with an empty value)" if over_p2p else '', body_ok, sigs_ok))
        for cn in (h, h2):
            lines = complaints[cn.hostname]
            self.check(not lines, 'serve: C++ node %s, whose only peer was a Rust node, logged nothing above info (%d lines)' % (cn.hostname, len(lines)))
            for line in lines[:6]:
                self.note('%s: %s' % (cn.hostname, line[:260]))
        for name in ('e-loaded.statedump', 'rsf-loaded.statedump', 'e.statedump', 'a-1.snapshot'):
            path = os.path.join(out, name)
            if os.path.exists(path):
                os.remove(path)
        self.save(scenario, cluster, rust_nodes)

    # ---- phases: snapshot-make, storage-full (gap 12; SNAPSHOT-AND-BLOCKLOG.md) ----

    def rs_truncate(self, directory, start=None, dry_run=False):
        """`psinoder-truncate-block-log` of a stopped node's directory."""
        argv = [self.rs_tool('psinoder-truncate-block-log')]
        if start is not None:
            argv += ['--start', str(start)]
        if dry_run:
            argv.append('--dry-run')
        r = subprocess.run(argv + [directory], capture_output=True, text=True, timeout=300)
        return r.returncode, self.tool_lines(r.stdout + r.stderr)

    def rs_verify(self, directory):
        """`psinoder-verify-store` of a stopped node's directory."""
        r = subprocess.run([self.rs_tool('psinoder-verify-store'), directory], capture_output=True, text=True, timeout=900)
        return r.returncode, self.tool_lines(r.stdout + r.stderr)

    def block_log(self, directory, path, by):
        """({block: value}, {block: proof}) of a stopped node's directory at
        its head, read by the build's tester (`by` = 'cpp', the road for a
        C++ node's directory) or by psinoder."""
        if by == 'cpp':
            self.tester_statedump(directory, path, dbs=('3', '4'))
        else:
            self.rs_dump_dir(directory, path, dbs='3,4')
        rows = read_dump(path)
        os.remove(path)
        return ({int.from_bytes(k, 'big'): v for db, k, v in rows if db == 3},
                {int.from_bytes(k, 'big'): v for db, k, v in rows if db == 4})

    def snapshot_make_phase(self):
        """Gap 12: the Rust programs that make a snapshot file and truncate
        a block log, against the C++ ones and in live nodes.

        One C++ producer with signed state checkpoints; a Rust node (rsg)
        and a C++ node (cg) follow it from genesis. They are stopped and:
        1. make: `psinoder-create-snapshot` of each of the three
           directories, with and without --blocks, against `psibase
           create-snapshot` of the same directory, byte for byte; --gzip
           of both inflates to the same file;
        2. load: the file the Rust program made from the Rust node's
           directory is loaded by `psibase load-snapshot` (C++ node e) and
           by `psinoder-load-snapshot` (Rust nodes rsf and rb): the same
           words and the same rows;
        3. truncate: `psinoder-truncate-block-log` of rsg's and of cg's
           directory. The block log before and after, read by both nodes'
           tools; the snapshot file before and after; the store verified;
        4. the nodes start again. e and rsf follow the producer; an empty
           C++ node and an empty Rust node behind each truncated node (its
           only peer) are sent a snapshot and follow;
        5. produce: rb (`-p rb` on the database loaded from the Rust-made
           file) follows, is made the producer and produces; everybody
           follows it. At the end the state of every node, row for row."""
        import gzip as gzip_module
        scenario = 'snapshot-make'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        work = os.path.join(self.work, scenario)
        cluster = self.cluster(scenario)
        rust_nodes = []
        a = self.cpp_node(cluster, 'a')
        self.say('snapshot-make: booting the C++ producer')
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)
        rsg = RustNode(self, scenario, 'rsg', [a.socketpath]).start()
        rust_nodes.append(rsg)
        cg = self.cpp_node(cluster, 'cg')
        self.step('cg connects to a', lambda: cg.connect(a), required=True)
        producer = [a]
        counter = [0]

        def activity(until_block=None, seconds=None):
            t_end = time.time() + (seconds or 10 ** 6)
            while time.time() < t_end:
                h = self.head(producer[0])
                if until_block is not None and h is not None and h['blockNum'] >= until_block:
                    break
                try:
                    self.push_account(producer[0], counter[0], 'smk')
                except Exception as e:
                    self.note('push: %s' % str(e)[:120])
                counter[0] += 1
                time.sleep(0.8)
        blocks = max(60, self.args.snapshot_blocks // 2)
        self.say('snapshot-make: activity up to block %d' % blocks)
        activity(until_block=blocks // 2)
        # (ONE KEY FOR THE ONE PRODUCER. A producer takes a key of its own
        # at most once a day (`takeKey`), and nothing else gives a seated
        # producer another key: the change from one key to a second that
        # this run made here is no longer in it.)
        activity(until_block=blocks)
        target = self.head(a)['blockNum']
        self.step('rsg follows', lambda: rsg.wait_head(target, timeout=180), required=True)
        self.step('cg follows', lambda: self.wait_head(cg, target, timeout=180), required=True)

        # ---- everything stops ----
        code = rsg.stop(signal.SIGTERM)
        self.check(code == 0, 'rsg stopped on SIGTERM with status %s' % code)
        cg.shutdown()
        a.shutdown()

        # ---- 1. make ----
        files = {}
        for name, directory in (('a', a.dir), ('cg', cg.dir), ('rsg', rsg.dir)):
            for form in (False, True):
                path = os.path.join(out, '%s%s.snapshot' % (name, '.blocks' if form else ''))
                # (the comparison with the Rust program is in create_snapshot)
                if self.step('create-snapshot%s %s' % (' --blocks' if form else '', name),
                             lambda directory=directory, path=path, form=form: self.create_snapshot(a, directory, path, blocks=form),
                             required=(name == 'a' and not form)) is not None:
                    files[(name, form)] = path
        made_checks = [text for ok, text in self.checks if ok and text.startswith('create: `psinoder-create-snapshot')]
        self.check(len(made_checks) == 6, 'make: six files compared (three directories, with and without --blocks): %d identical' % len(made_checks))
        rs_snap = os.path.join(out, 'rsg.rs.snapshot')
        code, lines = self.rs_create(rsg.dir, rs_snap)
        self.check(code == 0 and os.path.exists(rs_snap), 'make: psinoder-create-snapshot of the Rust node\'s directory: %s' % ' / '.join(lines)[:200])
        rows = read_dump(rs_snap)
        counts = {}
        for db, _, _ in rows:
            counts[db] = counts.get(db, 0) + 1
        snap_head = None
        for db, key, value in rows:
            if db == 2 and key == b'\x00\x01\x00':
                snap_head = True
        self.say('snapshot-make: the Rust-made file has %s rows per database' % sorted(counts.items()))
        self.report['make'] = {'rows': {str(k): v for k, v in counts.items()}, 'bytes': os.path.getsize(rs_snap), 'has_status': bool(snap_head)}
        # --gzip: the compressed bytes are another deflate's; what they inflate to is the file
        gz_rs, gz_cpp = os.path.join(work, 'rs.snapshot.gz'), os.path.join(work, 'cpp.snapshot.gz')
        code, lines = self.rs_create(rsg.dir, gz_rs, gzip=True)
        r = a.run_psibase(['create-snapshot', '--gzip', rsg.dir, gz_cpp], check=False, capture_output=True, text=True)
        try:
            with open(rs_snap, 'rb') as f:
                plain = f.read()
            with gzip_module.open(gz_rs, 'rb') as f:
                inflated_rs = f.read()
            with gzip_module.open(gz_cpp, 'rb') as f:
                inflated_cpp = f.read()
            with open(gz_rs, 'rb') as f1, open(gz_cpp, 'rb') as f2:
                head_rs, head_cpp = f1.read(10), f2.read(10)
            self.check(code == 0 and r.returncode == 0 and inflated_rs == plain and inflated_cpp == plain,
                       'make: --gzip of both programs inflates to the file without it (%d bytes; compressed %d by the Rust program, %d by the C++; gzip headers %s and %s)'
                       % (len(plain), os.path.getsize(gz_rs), os.path.getsize(gz_cpp), head_rs.hex(), head_cpp.hex()))
        except Exception as ex:
            self.check(False, 'make: --gzip: %s' % str(ex)[:300])
        for path in (gz_rs, gz_cpp):
            if os.path.exists(path):
                os.remove(path)

        # ---- 2. load: the Rust-made file, by both programs ----
        e = self.cpp_node(cluster, 'e', start=False)
        code_e, lines_e = self.cpp_load(e.dir, rs_snap)
        self.check(code_e == 0 and 'Snapshot successfully loaded' in lines_e,
                   'load: `psibase load-snapshot` (C++) loads the file the Rust program made: %s' % ' / '.join(lines_e)[:300])
        rsf = RustNode(self, scenario, 'rsf', [a.socketpath])
        rust_nodes.append(rsf)
        code, lines = self.rs_load(rsf.dir, rs_snap)
        self.check(code == 0 and lines == lines_e,
                   'load: psinoder-load-snapshot loads it with the result lines of the C++ tool: %s' % ' / '.join(lines)[:300])
        dump_e, dump_f = os.path.join(out, 'e-loaded.statedump'), os.path.join(out, 'rsf-loaded.statedump')
        try:
            self.tester_statedump(e.dir, dump_e, dbs=('0', '2', '3', '4'))
            self.note(self.rs_dump_dir(rsf.dir, dump_f, dbs='0,2,3,4'))
            ok, n, text = self.compare_dumps('load: what the two programs loaded from the Rust-made file (service, native, block log, block proofs)', dump_e, dump_f)
            self.check(ok, text)
        except Exception as ex:
            self.check(False, 'load: the loaded states: %s' % str(ex)[:300])
        rb_dir = os.path.join(cluster.dir, 'rb')
        os.makedirs(rb_dir, exist_ok=True)
        code, lines = self.rs_load(rb_dir, rs_snap)
        self.check(code == 0, 'load: a second Rust database (for the producer rb) loaded from the file (%s)' % ' / '.join(lines)[-120:])

        # ---- 3. truncate ----
        truncated = {}
        for name, directory, by in (('rsg', rsg.dir, 'rs'), ('cg', cg.dir, 'cpp')):
            try:
                log_before, proofs_before = self.block_log(directory, os.path.join(work, 'log.statedump'), by)
                light = files[(name, False)]
                headers = sorted(int.from_bytes(k, 'big') for db, k, _ in read_dump(light) if db == 3)
                first, last = min(log_before), max(log_before)
                whole_before = sorted(log_before) == list(range(first, last + 1))
                # a dry run changes nothing
                code, lines = self.rs_truncate(directory, dry_run=True)
                log_dry, _ = self.block_log(directory, os.path.join(work, 'log.statedump'), by)
                self.check(code == 0 and log_dry == log_before and lines and lines[-1].startswith('Would truncate the block log'),
                           'truncate: %s: --dry-run says what it would do and changes nothing: %s' % (name, ' / '.join(lines)[:260]))
                # above the newest signed snapshot: refused, nothing changes
                code, lines = self.rs_truncate(directory, start=last + 1)
                log_refused, _ = self.block_log(directory, os.path.join(work, 'log.statedump'), by)
                self.check(code == 1 and log_refused == log_before and 'above the newest signed snapshot' in ' '.join(lines),
                           'truncate: %s: a start above the newest signed snapshot is refused and nothing changes: %s' % (name, ' / '.join(lines)[:200]))
                code, lines = self.rs_truncate(directory)
                m = re.search(r'it starts at block (\d+) \(was (\d+)\)', ' '.join(lines))
                start = int(m.group(1)) if m else None
                self.check(code == 0 and m is not None, 'truncate: %s (%s): %s' % (name, 'a Rust node\'s directory' if by == 'rs' else 'a C++ node\'s directory', ' / '.join(lines)[:300]))
                if start is None:
                    continue
                # after, read by BOTH nodes' tools
                log_cpp, proofs_cpp = self.block_log(directory, os.path.join(work, 'log.statedump'), 'cpp')
                log_rs, proofs_rs = self.block_log(directory, os.path.join(work, 'log.statedump'), 'rs')
                self.check(log_cpp == log_rs and proofs_cpp == proofs_rs,
                           "truncate: %s: the build's tester and psinoder read the same block log and proofs from the truncated directory (%d blocks, %d proofs)"
                           % (name, len(log_cpp), len(proofs_cpp)))
                # Below the start: the headers the snapshot file holds, and
                # those a snapshot of another stored state would hold (a
                # state stored while a change of producers was pending
                # needs every block of it). Nothing else.
                kept_headers = [n for n in sorted(log_cpp) if n < start]
                needed = [n for n in headers if n < start]
                expected = kept_headers + list(range(start, last + 1))
                whole = all(log_cpp.get(n) == log_before[n] for n in range(start, last + 1))
                smaller = all(len(log_cpp[n]) <= len(log_before[n]) for n in kept_headers)
                self.check(whole_before and sorted(log_cpp) == expected and whole and smaller
                           and all(n in kept_headers for n in needed) and len(kept_headers) < (start - first) / 2,
                           'truncate: %s: before, blocks %d to %d (whole: %s); after, %d headers below block %d (%s; the snapshot file holds %s of them) and every block from %d to %d as it was (%s)'
                           % (name, first, last, whole_before, len(kept_headers), start, kept_headers[:10], needed[:10], start, last, whole))
                self.check(all(proofs_cpp.get(n) == proofs_before[n] for n in proofs_before if n >= start)
                           and all(n in proofs_before for n in proofs_cpp),
                           'truncate: %s: every block proof from block %d is as it was; %d of %d below it are kept' % (
                               name, start, len([n for n in proofs_cpp if n < start]), len([n for n in proofs_before if n < start])))
                # guarantee 2: the snapshot file is the same file (made by the C++ program; the Rust one is compared with it)
                after = os.path.join(work, '%s-after.snapshot' % name)
                self.create_snapshot(a, directory, after)
                self.check(filecmp.cmp(light, after, shallow=False),
                           'truncate: %s: `psibase create-snapshot` writes the same file after the truncation as before (%d bytes)' % (name, os.path.getsize(light)))
                os.remove(after)
                code, lines = self.rs_truncate(directory)
                self.check(code == 0 and lines and lines[-1].startswith('Nothing to truncate'), 'truncate: %s: again: %s' % (name, ' / '.join(lines)[:200]))
                code, lines = self.rs_verify(directory)
                self.check(code == 0, 'truncate: %s: the store verifies: %s' % (name, ' / '.join(lines)[:200]))
                truncated[name] = {'start': start, 'first': first, 'last': last, 'headers': kept_headers,
                                   'blocks_before': len(log_before), 'blocks_after': len(log_cpp)}
            except Exception as ex:
                self.check(False, 'truncate: %s: %s' % (name, str(ex)[:400]))
        self.report['truncate'] = truncated

        # ---- 4. the nodes ----
        a.start()
        # (e: a name of this test on a database loaded a moment ago; see snapshot_phase)
        e.start(skip_record_wait=True)
        e.connect(a)
        rsf.start()
        rsg.start()
        cg.start()
        cg.connect(a)
        # Behind each truncated node, as its only peer: an empty C++ node
        # and an empty Rust node. They are behind the start of its block
        # log, so each is sent a snapshot.
        behind_cpp, behind_rs = {}, {}
        for name, socketpath in (('rsg', rsg.socketpath), ('cg', cg.socketpath)):
            cn = self.cpp_node(cluster, 'h' + name)
            behind_cpp[name] = cn
            rs = RustNode(self, scenario, 'rsh' + name, [socketpath]).start()
            rust_nodes.append(rs)
            behind_rs[name] = rs
            try:
                self.connect_via(cn, socketpath)
            except Exception as ex:
                self.note('%s connecting to %s: %s' % (cn.hostname, name, str(ex)[:160]))
        activity(seconds=10)
        for name in ('rsg', 'cg'):
            cn, rs = behind_cpp[name], behind_rs[name]
            deadline = time.time() + 240
            got, applied = None, None
            while time.time() < deadline and (got is None or applied is None):
                if got is None:
                    got = self.head(cn)
                s = rs.status()
                if s is not None and s['snapshot']['applied'] >= 1:
                    applied = s['snapshot']
                activity(seconds=1)
            said = 'Receiving snapshot from peer' in self.cpp_log(cn)
            start = truncated.get(name, {}).get('start')
            self.check(got is not None and said,
                       'serve: C++ node %s (empty; its only peer %s, whose block log was truncated to block %s) was sent a snapshot (%s) and has a head: %s'
                       % (cn.hostname, name, start, '"Receiving snapshot from peer"' if said else 'not logged', got and got['blockNum']))
            self.check(applied is not None,
                       'serve: Rust node %s (empty; its only peer %s) loaded a snapshot over p2p: %s'
                       % (rs.name, name, applied and 'block %d, %d headers, %d parts' % (applied['appliedBlock']['blockNum'], applied['headersReceived'], applied['partsReceived'])))
        s = rsg.status()
        self.check(s is not None and s['snapshot']['sent'] >= 2,
                   'serve: the truncated Rust node rsg sent %s snapshots (%s headers, %s parts)' % (
                       s and s['snapshot']['sent'], s and s['snapshot']['headersSent'], s and s['snapshot']['partsSent']))

        # ---- 5. produce: a Rust producer on the database loaded from the Rust-made file ----
        rb = self.rs_producer(cluster, 'rb', peers=[a.socketpath], start=False)
        rb.start(skip_record_wait=True)
        activity(seconds=4)
        try:
            h = self.wait_head(rb, self.head(a)['blockNum'], timeout=180)
        except Exception as ex:
            h = None
            self.note('rb: %s' % str(ex)[:200])
        self.check(h is not None, 'produce: rb (-p rb, on the database loaded from the Rust-made file) follows the producer (block %s)' % (h and h['blockNum']))
        key_b = self.new_key(rb)

        def hand_over():
            last = None
            for _ in range(10):
                try:
                    a.set_producers([{'name': 'rb', 'auth': key_b}], algorithm='cft')
                    break
                except psinode.TransactionError as ex:
                    last = ex
                    time.sleep(2)
            else:
                raise last
            a.wait(predicates.producers_are(['rb']), timeout=120)
            deadline = time.time() + 90
            while time.time() < deadline:
                if self.produced(rb):
                    return True
                time.sleep(0.5)
            raise TimeoutError('rb produced no block')
        ok = self.step('the producers become [rb]', hand_over) is not None
        rb_first = min(self.produced(rb)) if self.produced(rb) else None
        self.check(ok and rb_first is not None, 'produce: rb became the producer and produces (its first block: %s)' % rb_first)
        if rb_first is not None:
            producer[0] = rb
        activity(seconds=15)

        # ---- the end ----
        self.step('setSnapTime off',
                  lambda: producer[0].push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}), required=True)
        self.step('blocks', lambda: self.wait_blocks(producer[0], 6, timeout=120), required=True)
        failed_steps = [st for st in self.steps if not st['ok']]
        self.check(not failed_steps, 'every step ran (%d steps, %d failed)' % (len(self.steps), len(failed_steps)))
        for st in failed_steps[:8]:
            self.note('failed step: %s: %s' % (st['step'], st.get('error', '')[:300]))
        cpp_nodes = [a, e, cg] + list(behind_cpp.values())
        rs_followers = [rsg, rsf] + list(behind_rs.values())
        final = self.head(producer[0])['blockNum']
        for cn in cpp_nodes:
            try:
                self.wait_head(cn, final, timeout=120)
            except Exception as ex:
                self.note('catching up: %s' % str(ex)[:200])
        for rs in rs_followers:
            try:
                rs.wait_head(final, timeout=120)
            except Exception as ex:
                self.note('catching up: %s' % str(ex)[:200])
        complaints = {cn.hostname: self.cpp_complaints(cn) for cn in behind_cpp.values()}
        # The producer stops first; everything else settles on its last block.
        if producer[0] is rb:
            code, took = self.sigterm(rb, 'rb')
            self.check(code == 0, 'rb stopped on SIGTERM with status %s' % code)
            last_block = max(self.produced(rb))
        else:
            a.shutdown()
            last_block = max(self.cpp_ids(a))
        time.sleep(1.5)
        heads = {}
        for cn in cpp_nodes:
            if cn is a and producer[0] is a:
                continue
            try:
                heads[cn.hostname] = self.wait_head(cn, last_block, timeout=45)['blockNum']
            except Exception as ex:
                hh = self.head(cn)
                heads[cn.hostname] = hh and hh['blockNum']
        for rs in rs_followers:
            try:
                rs.wait_head(last_block, timeout=45)
            except Exception as ex:
                self.note('settling: %s' % str(ex)[:200])
            heads[rs.name] = rs.head()
        for cn in cpp_nodes:
            if cn is a and producer[0] is a:
                continue
            try:
                cn.shutdown()
            except Exception as ex:
                self.note('shutdown of %s: %s' % (cn.hostname, str(ex)[:120]))
        for rs in rs_followers:
            code = rs.stop(signal.SIGTERM)
            self.check(code == 0, '%s stopped on SIGTERM with status %s' % (rs.name, code))
        self.note('the producer ended on block %d; heads: %s' % (last_block, heads))
        how = {'e': 'C++, loaded from the Rust-made file', 'cg': 'C++, on its truncated block log', 'a': 'C++, the first producer',
               'hrsg': 'C++, sent a snapshot by the truncated Rust node', 'hcg': 'C++, sent a snapshot by the truncated C++ node',
               'rsg': 'Rust, on its truncated block log', 'rsf': 'Rust, loaded from the Rust-made file',
               'rshrsg': 'Rust, sent a snapshot by the truncated Rust node', 'rshcg': 'Rust, sent a snapshot by the truncated C++ node'}
        for name in sorted(heads):
            self.check(heads[name] == last_block, 'follow: %s (%s) ended on block %s, the producer\'s last (%d)' % (name, how.get(name, ''), heads[name], last_block))
        # state, row for row, against the C++ node that was the first producer
        dump_a = os.path.join(out, 'a.statedump')
        self.tester_statedump(a.dir, dump_a)
        for cn in cpp_nodes[1:]:
            path = os.path.join(out, cn.hostname + '.statedump')
            try:
                self.tester_statedump(cn.dir, path)
                ok, n, text = self.compare_dumps('the state of %s (%s) at the end, against C++ node a' % (cn.hostname, how.get(cn.hostname, '')), dump_a, path)
                self.check(ok, text)
                os.remove(path)
            except Exception as ex:
                self.check(False, 'the state of %s at the end: %s' % (cn.hostname, str(ex)[:300]))
        for name, directory in [(rs.name, rs.dir) for rs in rs_followers] + [('rb', rb.dir)]:
            path = os.path.join(out, name + '.statedump')
            try:
                self.rs_dump_dir(directory, path)
                ok, n, text = self.compare_dumps('the state of %s (%s) at the end, against C++ node a' % (name, how.get(name, 'Rust, the producer, on the database loaded from the Rust-made file')), dump_a, path)
                self.check(ok, text)
                os.remove(path)
            except Exception as ex:
                self.check(False, 'the state of %s at the end: %s' % (name, str(ex)[:300]))
        # the truncated nodes still say where their log starts, and their stores verify
        for name, directory in (('rsg', rsg.dir), ('cg', cg.dir)):
            start = truncated.get(name, {}).get('start')
            try:
                log_end, _ = self.block_log(directory, os.path.join(work, 'log.statedump'), 'rs')
                kept = truncated[name]['headers']
                self.check(sorted(log_end) == kept + list(range(start, max(log_end) + 1)),
                           'truncate: %s after it ran on: its block log is the kept headers and every block from %d to its head (%d)' % (name, start, max(log_end)))
            except Exception as ex:
                self.check(False, 'truncate: %s after it ran on: %s' % (name, str(ex)[:300]))
            code, lines = self.rs_verify(directory)
            self.check(code == 0, 'truncate: %s after it ran on: the store verifies: %s' % (name, ' / '.join(lines)[:200]))
        for cn in behind_cpp.values():
            lines = complaints[cn.hostname]
            self.note('C++ node %s, served by a truncated node: %d lines above info' % (cn.hostname, len(lines)))
            for line in lines[:6]:
                self.note('%s: %s' % (cn.hostname, line[:260]))
        for name in ('e-loaded.statedump', 'rsf-loaded.statedump', 'a.statedump', 'a.blocks.snapshot', 'cg.blocks.snapshot', 'rsg.blocks.snapshot',
                     'cg.snapshot', 'rsg.snapshot', 'rsg.rs.snapshot'):
            path = os.path.join(out, name)
            if os.path.exists(path):
                os.remove(path)
        self.save(scenario, cluster, rust_nodes)

    def segment_bytes(self, directory):
        """The size `database-max-size` is held against: the store's
        segment file, `state/segs` (the engine's `size_bytes`, the
        `Storage size` of the node's log). The other files under `state/`
        (the header, the control blocks, the state deltas) are not in it."""
        return os.path.getsize(os.path.join(directory, 'state', 'segs'))

    def store_bytes(self, directory):
        """The bytes of the files of a node's store."""
        total = 0
        for root, _, names in os.walk(os.path.join(directory, 'state')):
            for name in names:
                try:
                    total += os.path.getsize(os.path.join(root, name))
                except OSError:
                    pass
        return total

    def storage_full_phase(self):
        """Gap 12: the storage-full stop. One C++ producer. A Rust node
        (rsref) follows it without a limit; the size of its store decides a
        `database-max-size` below what the chain needs. A Rust node
        (rsfull) and a C++ node (cfull) are started with that limit on
        empty directories:
        1. each stops by itself, with the two critical lines of
           main.cpp and exit status 1;
        2. the Rust node's store is closed cleanly and verifies; what it
           holds is the chain up to a block the producer made;
        3. started again with the same limit it stops again the same way;
        4. started without the limit it catches up and follows; at the
           end its state is the producer's, row for row, and its store
           verifies. The C++ node the same."""
        scenario = 'storage-full'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        work = os.path.join(self.work, scenario)
        cluster = self.cluster(scenario)
        rust_nodes = []
        a = self.cpp_node(cluster, 'a')
        self.say('storage-full: booting the C++ producer')
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        counter = [0]

        def activity(seconds):
            t_end = time.time() + seconds
            while time.time() < t_end:
                try:
                    self.push_account(a, counter[0], 'sfl')
                except Exception as e:
                    self.note('push: %s' % str(e)[:120])
                counter[0] += 1
                time.sleep(0.8)
        rsref = RustNode(self, scenario, 'rsref', [a.socketpath]).start()
        rust_nodes.append(rsref)
        activity(15)
        self.step('rsref follows', lambda: rsref.wait_head(self.head(a)['blockNum'], timeout=240), required=True)
        MIB = 1 << 20
        # The limit is held against the segment file alone, so it is
        # worked out from that file and not from everything under
        # `state/` (which was 160 MiB more on a store of 224 MiB: no node
        # ever reached a limit taken from the sum).
        needed = self.segment_bytes(rsref.dir)
        files = self.store_bytes(rsref.dir)
        m = re.search(r'Storage size (\d+) MiB, may grow to (\d+) MiB', rsref.log_text())
        # Below what a node needs for this chain, by a segment (32 MiB) or
        # more, and above the 128 MiB the engine keeps for removes and
        # compaction (with a limit at or below that a new store cannot be
        # made at all, and both nodes end with the engine's error);
        # --storage-full-limit overrides it.
        limit = self.args.storage_full_limit or max(192 * MIB, (needed // (32 * MIB) - 1) * 32 * MIB)
        self.say('storage-full: the segment file of a follower of this chain is %d MiB (all its store\'s files: %d MiB; its log at start: %s); the limit is %d MiB' % (
            needed // MIB, files // MIB, m.group(0) if m else '?', limit // MIB))
        # What a node can fill is the limit less the engine's 128 MiB: a
        # store that needs more than that stops, though its segment file
        # (160 MiB since the store got smaller) is under the 192 MiB floor.
        usable = limit - 128 * MIB
        self.check(self.args.storage_full_limit or usable < needed,
                   'what the limit leaves to fill (%d MiB of %d MiB) is below the segment file of a node that holds the chain (%d MiB)' % (
                       usable // MIB, limit // MIB, needed // MIB))
        self.report['limit'] = {'reference_store_bytes': needed, 'reference_files_bytes': files, 'limit_bytes': limit}
        REACHED = r'\[critical\][^\n]*: The database has reached database-max-size: (\d+) MiB of (\d+) MiB\. Stopping\.'
        STOPPED = r'\[critical\][^\n]*: Stopped because the database is full; see database-max-size and database-min-free-space'

        def wait_exit(child, timeout):
            deadline = time.time() + timeout
            while time.time() < deadline:
                if child.poll() is not None:
                    return child.returncode
                activity(1)
            return None

        def lines_of(text):
            reached = re.findall(REACHED, text)
            return reached, len(re.findall(STOPPED, text)), [line for line in text.splitlines() if '[critical]' in line]

        # ---- the Rust node ----
        rsfull = RustNode(self, scenario, 'rsfull', [a.socketpath], extra=['--database-max-size', str(limit)]).start()
        rust_nodes.append(rsfull)
        code = wait_exit(rsfull.child, 300)
        text = rsfull.log_text()
        reached, stopped, critical = lines_of(text)
        self.check(code == 1, '1: the Rust node with database-max-size = %d MiB stopped by itself with status %s' % (limit // MIB, code))
        self.check(len(reached) == 1 and stopped == 1 and len(critical) == 2 and int(reached[0][1]) == limit // MIB,
                   '1: its log has the two critical lines of the C++ node and no other: "%s" / "%s"' % (
                       critical[0].split(']: ', 1)[-1] if critical else None, critical[-1].split(']: ', 1)[-1] if critical else None))
        accepted = rsfull.accepted()
        self.note('rsfull executed up to block %s before the stop; the producer is at %s' % (max(accepted) if accepted else None, self.head(a)['blockNum']))
        if code is None:
            rsfull.stop(signal.SIGKILL)
        code_v, lines_v = self.rs_verify(rsfull.dir)
        self.check(code_v == 0, '2: the store of the stopped Rust node verifies (it was closed cleanly): %s' % ' / '.join(lines_v)[:240])
        try:
            dump = os.path.join(work, 'rsfull-stopped.statedump')
            line = self.rs_dump_dir(rsfull.dir, dump)
            m = re.search(r'dump head=(\d+) ([0-9A-Fa-f]{64})', line)
            ids_a = self.cpp_ids(a)
            head_num = int(m.group(1)) if m else None
            self.check(m is not None and (head_num <= 1 or ids_a.get(head_num, '').upper() == m.group(2).upper()),
                       '2: what it holds is the chain up to block %s, a block of the producer\'s (%s)' % (head_num, line[:120]))
            os.remove(dump)
        except Exception as ex:
            self.check(False, '2: the stopped Rust node\'s head: %s' % str(ex)[:300])
        # the same limit: it starts, and stops again
        rsfull.start()
        code = wait_exit(rsfull.child, 240)
        reached2, stopped2, critical2 = lines_of(rsfull.log_text())
        self.check(code == 1 and len(reached2) == 2 and stopped2 == 2,
                   '3: started again with the same limit it stops again the same way (status %s, %d + %d critical lines)' % (code, len(reached2), stopped2))
        if code is None:
            rsfull.stop(signal.SIGKILL)
        code_v, lines_v = self.rs_verify(rsfull.dir)
        self.check(code_v == 0, '3: the store verifies again: %s' % ' / '.join(lines_v)[:240])
        # without the limit: it goes on
        rsfull.extra = []
        rsfull.start()
        try:
            s = rsfull.wait_head(self.head(a)['blockNum'], timeout=300)
            self.check(True, '4: started without the limit, the Rust node catches up (block %d)' % s['head']['blockNum'])
        except Exception as ex:
            self.check(False, '4: started without the limit, the Rust node catches up: %s' % str(ex)[:300])

        # ---- the C++ node, for the same lines ----
        cfull = self.cpp_node(cluster, 'cfull', extra_args=['--database-max-size', str(limit)])
        try:
            cfull.connect(a)
        except Exception as ex:
            self.note('cfull connecting: %s' % str(ex)[:200])
        code_c = wait_exit(cfull.child, 300)
        reached_c, stopped_c, critical_c = lines_of(self.cpp_log(cfull))
        # The C++ node says the first line and exits with status 1 too.
        # What it says last depends on what was refused: a block that had
        # no room is a block that failed, and when it is the only way
        # forward the node ends as for a consensus failure ("failed to
        # switch forks, because there is no viable head block", "Exiting
        # because of consensus failure") before the stop it posted is
        # run. The Rust node ends with "Stopped because the database is
        # full" in both cases (SNAPSHOT-AND-BLOCKLOG.md).
        last_c = critical_c[-1].split(']: ', 1)[-1] if critical_c else None
        self.check(code_c == 1 and len(reached_c) == 1,
                   '1: the C++ node with the same limit says the same first line and exits with status %s: "%s"; its last critical line: "%s"' % (
                       code_c, critical_c[0].split(']: ', 1)[-1] if critical_c else None, last_c))
        self.note('the C++ node %s' % ('ended with "Stopped because the database is full"' if stopped_c else
                                       'did NOT end with "Stopped because the database is full": %d critical lines' % len(critical_c)))
        self.report['cpp_last_critical'] = last_c
        self.report['stops'] = {'rust': {'reached': reached, 'critical': len(critical)}, 'cpp': {'status': code_c, 'reached': reached_c, 'critical': len(critical_c)}}
        if code_c is None:
            cfull.child.kill()
            cfull.child.wait()

        # ---- the end ----
        activity(8)
        final = self.head(a)['blockNum']
        for rs in (rsref, rsfull):
            try:
                rs.wait_head(final, timeout=120)
            except Exception as ex:
                self.note('catching up: %s' % str(ex)[:200])
        a.shutdown()
        time.sleep(1.5)
        ids_a = self.cpp_ids(a)
        final_a = max(ids_a)
        heads = {}
        for rs in (rsref, rsfull):
            try:
                rs.wait_head(final_a, timeout=45)
            except Exception as ex:
                self.note('settling: %s' % str(ex)[:200])
            heads[rs.name] = rs.head()
            code = rs.stop(signal.SIGTERM)
            self.check(code == 0, '%s stopped on SIGTERM with status %s' % (rs.name, code))
        failed_steps = [st for st in self.steps if not st['ok']]
        self.check(not failed_steps, 'every step ran (%d steps, %d failed)' % (len(self.steps), len(failed_steps)))
        dump_a = os.path.join(out, 'a.statedump')
        self.tester_statedump(a.dir, dump_a)
        for rs in (rsref, rsfull):
            path = os.path.join(out, rs.name + '.statedump')
            try:
                rs.dump(path)
                ok, n, text = self.compare_dumps('4: the state of %s at the end (block %s; the producer: %d), against the C++ producer' % (rs.name, heads[rs.name], final_a), dump_a, path)
                self.check(ok and heads[rs.name] == final_a, text)
                os.remove(path)
            except Exception as ex:
                self.check(False, '4: the state of %s at the end: %s' % (rs.name, str(ex)[:300]))
        code_v, lines_v = self.rs_verify(rsfull.dir)
        self.check(code_v == 0, '4: the store of the node that had been full verifies at the end: %s' % ' / '.join(lines_v)[:240])
        ids = rsfull.accepted()
        common = sorted(set(ids) & set(ids_a))
        differ = [n for n in common if ids[n] != ids_a[n]]
        self.check(common and not differ, '4: %d block ids of the node that had been full equal the producer\'s' % len(common))
        os.remove(dump_a)
        self.save(scenario, cluster, rust_nodes)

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
        # The C++ reference is a build from before the fix (a threshold of
        # confirmations is a threshold of distinct producers); the Rust node
        # has it, so here the two differ, and that is what is checked.
        refused = [line for line in r['complaints'] if 'Confirmations must be ordered by producer' in line]
        self.check(r['proofs_rewritten'] >= 3 and r['commits_at_or_after'] == 0 and len(refused) >= 1,
                   'the Rust node behind the same kind of relay refused every such proof and did not advance irreversibility on one (%d proofs, last commit %s, before the first of them, block %s; it said: %s)'
                   % (r['proofs_rewritten'], r['last_commit'], r['first_proof_of'], refused[0][-60:] if refused else None))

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
        self.tester_statedump(f.dir, dump_f)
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
    parser.add_argument('--build', required=True, help='the C++ build tree (psinode, rust/release/psibase, share/)')
    parser.add_argument('--phase', required=True, choices=['single', 'bad', 'cluster', 'through', 'kill', 'http', 'snapshot', 'snapshot-cluster',
                                                           'peers', 'produce', 'produce-dev', 'produce-cft', 'produce-bft',
                                                           'produce-peers', 'produce-cft-mesh', 'produce-bft-mesh', 'run-pool', 'call-limits', 'service-count',
                                                           'ui-events', 'snapshot-make', 'storage-full'])
    parser.add_argument('--psinoder', default=os.path.join(NODE, 'target', 'debug', 'psinoder'))
    parser.add_argument('--tools', default=os.path.join(NODE, 'target', 'debug'),
                        help='where ws-relay is (cargo build -p psinode-difftest --bins)')
    parser.add_argument('--state-dump', required=True, help='the state-dump wasm tool (psinode-difftest/state-dump), run under --tester')
    parser.add_argument('--tester', required=True,
                        help="the tester that runs --state-dump: the build's own (CMake: PSIBASE_TESTER_EXECUTABLE)")
    parser.add_argument('--work', help='scratch directory (default: a new /tmp/psinoder-sync-*)')
    parser.add_argument('--out', help='where reports and logs go (default: <work>/out)')
    parser.add_argument('--keep', action='store_true', help='keep the scratch directory')
    parser.add_argument('--time-limit', type=int, default=1400)
    parser.add_argument('--before-seconds', type=int, default=150, help='single: seconds of transfers before the Rust node starts')
    parser.add_argument('--follow-seconds', type=int, default=130, help='single: seconds of live follow')
    parser.add_argument('--kinds', default='signature,header,producer,transaction,startblock', help='bad: the corruptions')
    parser.add_argument('--packages', nargs='*', default=['Minimal', 'Explorer', 'AuthSig', 'TestUsers'])
    parser.add_argument('--install', nargs='*', default=['Nop', 'Kvtests', 'Docs'])
    parser.add_argument('--transfers', type=int, default=10)
    parser.add_argument('--events-count', type=int, default=60, help='ui-events: transactions pushed per measurement')
    parser.add_argument('--events-no-compare', action='store_true',
                        help='ui-events: without the two measurements for comparison (a block at a time; the C++ node)')
    parser.add_argument('--no-conformance', action='store_true')
    parser.add_argument('--rs-extra', default='', help='through: extra options for psinoder')
    parser.add_argument('--rs-trace', action='store_true', help='through: PSINODE_RS_TRACE=1 (the link logs every write)')
    parser.add_argument('--through-timeout', type=int, default=240)
    parser.add_argument('--through-blocks', type=int, default=10, help='through: blocks before the two nodes start')
    parser.add_argument('--kills', type=int, default=5, help='kill: SIGKILLs mid-sync and again mid-follow, per database-sync mode')
    parser.add_argument('--sync-modes', default='none,flush', help='kill: the database-sync modes')
    parser.add_argument('--seed', type=int, help='kill: the seed of the random moments (default: the time)')
    parser.add_argument('--snapshot-blocks', type=int, default=220, help='snapshot: the height at which the snapshot file is made')
    parser.add_argument('--snapshot-follow', type=int, default=70, help='snapshot: seconds of following after the snapshots are loaded')
    parser.add_argument('--storage-full-limit', type=int, default=0,
                        help='storage-full: database-max-size in bytes for the nodes that fill (default: from the size of a follower\'s store)')
    parser.add_argument('--peers-parts', default='serve,connect,reconnect,duplicates,snapshot,robust', help='peers: which parts to run')
    parser.add_argument('--peers-blocks', type=int, default=60, help='peers: blocks before the nodes start')
    parser.add_argument('--no-through', action='store_true', help='single: without the C++ node that syncs through a Rust node')
    parser.add_argument('--no-aux', action='store_true', help='cluster: without the pair of followers behind proof-rewriting relays')
    parser.add_argument('--cpp-psinode',
                        help='the C++ psinodec that runs the nodes this script calls C++. Without it those nodes run psinoder too, '
                             'and the output names them "%s"' % CPP_ROLE.replace('%', '%%'))
    parser.add_argument('--cpp-kill', action='store_true',
                        help='produce-bft: also SIGKILL a C++ producer mid-round and compare its consensus record with what the others saw it sign (needs a C++ node that keeps the record)')
    parser.add_argument('--no-crash-points', action='store_true',
                        help='produce-cft, produce-bft: without the kills right after a vote / a prepare / a commit')
    parser.add_argument('--bft-sets', default='cft0,bft1,bft2,bft3,cft9',
                        help='produce-bft: the configurations to go through (cft0, bft1, bft2, bft3, cft9)')
    parser.add_argument('--aot-cache', default='/tmp/psinoder-fixtures-cache/native-aot',
                        help="the C++ nodes' cache of compiled services")
    args = parser.parse_args()
    if args.work is None:
        args.work = tempfile.mkdtemp(prefix='psinoder-integ-', dir='/tmp')
    # (the real path, unless that is too long for a unix socket's path and
    # --work is a short link to it: socket_paths.py)
    args.work = socket_paths.work_path(args.work)
    if args.out is None:
        args.out = os.path.join(args.work, 'out')
    args.tester = os.path.abspath(args.tester)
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
         'kill': live.kill_phase, 'http': live.http_phase,
         'snapshot': live.snapshot_phase, 'snapshot-cluster': live.snapshot_cluster_phase,
         'peers': live.peers_phase,
         'produce': live.produce_phase, 'produce-dev': live.produce_dev_phase,
         'produce-cft': live.produce_cft_phase,
         'produce-bft': live.produce_bft_phase,
         'produce-peers': live.produce_peers_phase,
         'produce-cft-mesh': live.produce_cft_mesh_phase,
         'produce-bft-mesh': live.produce_bft_mesh_phase,
         'run-pool': live.run_pool_phase,
         'call-limits': live.call_limits_phase,
         'service-count': live.service_count_phase,
         'ui-events': live.ui_events_phase,
         'snapshot-make': live.snapshot_make_phase,
         'storage-full': live.storage_full_phase}[args.phase]()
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
    # Requests the harness sent again because a node closed an idle
    # kept-alive connection as they were sent (psinode.py, API.request: at
    # most KEEPALIVE_RETRY_LIMIT in a run; beyond that the request fails
    # and so does its step).
    if psinode.keepalive_retries:
        live.report['keepalive_retries'] = psinode.keepalive_retries
    print('keep-alive retries: %d (at most %d are made)%s' % (
        len(psinode.keepalive_retries), psinode.KEEPALIVE_RETRY_LIMIT,
        ''.join('\n  %(method)s %(host)s%(path)s, %(idle)s s idle, timeout %(timeout)s' % r for r in psinode.keepalive_retries)), flush=True)
    failed = [text for ok, text in live.checks if not ok]
    print('%d checks, %d failed' % (len(live.checks), len(failed)), flush=True)
    for text in failed:
        print('  FAILED: ' + text[:400], flush=True)
    if failed:
        status = 1
    live.report['cpp_nodes_run'] = live.psinode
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
