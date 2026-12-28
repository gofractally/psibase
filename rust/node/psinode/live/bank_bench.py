#!/usr/bin/env python3
"""The bank benchmark of the Rust node: many accounts, skewed signed
transfers from several client processes, and what the chain's state
deltas, their merging and joining cost (doc/consensus/state-deltas.md).

    B="rust/node/psinode/live/bank.sh <work dir>"     # (bank.sh names the paths of this checkout)
    $B start                    # a producer `prod` on a new dev chain (or the chain of the work directory again)
    $B setup                    # the issuer, its token, the accounts (psibase-bank setup)
    $B load --clients 5 --connections 512 --seconds 60     # one load, what the blocks hold
    $B load --clients 5 --rate 800 --seconds 7100 --monitor 10   # a long one, the merge thread watched
    $B load --clients 1 --rate 100 --seconds 60 --target prod --latency   # signing to the block being received, at two nodes
    $B sizes                    # block deltas, the delta set, blocks, the database
    $B sync --ways set,deltas,replay-noproofs,replay       # a fresh node to the producer's head, four ways
    $B stop

Phase 1 (one producer) from a clean checkout, on macOS or Linux:

    # 1. Build. The service packages and the `psibase` command come from the
    #    CMake build (doc: the repository's build instructions); the node and
    #    the load tool from cargo, release:
    cmake --build build                      # share/psibase/packages, rust/release/psibase
    (cd rust/node && cargo build --release -p psinode -p psinode-replay)
    (cd rust && cargo build --release -p psibase-load)     # psibase-bank
    # 2. The chain and the accounts (about 10 minutes for a million; a dev
    #    chain's treasury pays for about 900,000: see "Accounts" below).
    W=/some/empty/scratch/bank-p1; L=rust/node/psinode/live
    $L/bank.sh $W start
    $L/bank.sh $W setup --accounts 1000000 --chunk 100 --parallel 96   # (phase 1 asked for a million; 896,700 were made)
    # 3. The sweep: offered rates, 5 clients of 1000 connections, 30 s each;
    #    then a closed loop with 8000 in flight and a profile (macOS `sample`).
    uptime
    $L/bank_sweep.sh $W sweep 1000 30 600 900 1100 1300 1500 1800 2200
    $L/bank.sh $W load --clients 5 --connections 1600 --seconds 40 --sample 10 --label closed | tail -1 >> $W/sweep.jsonl
    python3 $L/bank_show.py $W/sweep.jsonl
    python3 $L/tps_bench.py --work /tmp/x profile $W/sample-closed-*.txt   # the threads of the profile
    # 4. The long run (two hours), sizes, the merge thread, four ways to sync.
    $L/bank.sh $W load --clients 5 --connections 400 --rate 800 --seconds 7100 --monitor 10 --label long
    $L/bank.sh $W sizes
    python3 $L/bank_analyze.py $W <first block of the long run> <its last>     # ("blocks" of the load's result)
    $L/bank.sh $W sync --ways set,deltas,replay-noproofs,replay --from-block <first> --to-block <last>
    $L/bank.sh $W stop
    $L/bank.sh $W offline --ways deltas,set          # psinode-rs-delta-bench on the stopped node

Accounts. On a dev chain the producer's treasury (about 1e11 units of the
billing token) runs out near 800,000 to 900,000 accounts: creating an
account is billed to the `accounts` service at a price that rises with
the state. The default (750,000) fits. Asked for more, `setup` reports
`failed_chunks`, prints each failed chunk on stderr (`# create from N:
...`) and writes "existing": <the first account of the lowest failed
chunk> into <work dir>/chain.json itself: the clients then draw from all
the accounts asked for and draw again when an account is not below that
one (psibase-bank client --existing).

Connections. A push is answered when the transfer is in a block, and a
connection has one request at a time, so a connection carries one
transfer a block: clients x connections is a ceiling of the included
rate. `load` without --connections takes 256 a client or enough for twice
--rate. (Phase 1: 15,000 connections in all made the node's intake
collapse; stay well below.)

Latency. `load --latency`: each transfer's memo ends with the wall-clock
time read immediately before it was signed (psibase-bank client
--memo-time: each is signed when it is due and sent at once), and two
observers (psibase-bank observe), each on one node's unix socket, note
when each new block is first readable at that node, and when that node
first says it is irreversible (the `irreversible` of
/native/admin/rs/status, the node's commit index, which its loop
publishes after every event), and subtract the time in the memo of each
transfer in it: signing to the block, and signing to finality. On a
chain started with `start --consensus-log` the nodes also log when they
sign their prepare and their commit of a block (BFT), and the load
reports where the time from a block being closed to its being
irreversible goes at each observed node (`timeline_ms`). One observer is on a node the clients
push to, the other on a node they do not push to: another producer
(`--target` names fewer than all), or a node that produces nothing
(`start --followers 1`). A node tells a client of a new block only
through a service; the observers ask for the status every 2 ms
(--observe-poll-us), and `resolution_ms` of each says how long before a
block was received the node last had said "not yet". All on one machine:
one clock, no network between the nodes.

The chain stays in --work between commands; the producer runs detached
(its pid is in <work>/chain.json) until `stop`. `<prefix>` has
share/psibase/packages and rust/release/psibase (a CMake build directory).
Every command prints one JSON object and appends it to <work>/results.jsonl.

What is counted as included is read from the blocks (`psibase-bank scan`),
not from what the clients were answered. Only the Python standard library.
"""
import argparse
import base64
import hashlib
import ctypes
import json
import os
import random
import re
import signal
import socket
import statistics
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import socket_paths  # noqa: E402
from tps_bench import ADMIN_ENROLL_PASSWORD, ADMIN_ENROLL_VARIABLE, CONFIG, LOG_FILTER, LOG_FORMAT, PRODUCED, cpu_seconds, parse_time, raise_files  # noqa: E402

ADMIN = 'x-admin.psibase.localhost'
ISSUER = 'bankissuer'
VALIDATED = re.compile(r'^\[(\S+?)Z?\] \[info\] \[block\]: Validated block: (\d+) transactions, ([0-9.]+) ms ([0-9A-F]{64})', re.M)
SIGNED = re.compile(r'^\[(\S+?)Z?\] \[debug\] \[consensus\]: Signed (prepare|commit): term=\d+ id=([0-9A-Fa-f]{64})', re.M)
DELTA_SET = re.compile(r'^\[(\S+?)Z?\] \[info\][^\n]*?: Delta set at block (\d+): ([0-9a-f]{64}) \((\d+) deltas\)', re.M)



def node_socket(directory):
    """The unix socket of the node in `directory`: refused here, with the
    reason, if its path is longer than a unix socket's may be
    (socket_paths.py), not by the node when it is started."""
    return socket_paths.socket_path(os.path.join(directory, 'socket'))

def unix_request(path, method, target, host=ADMIN, body=None, content_type=None, timeout=30):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    try:
        s.connect(path)
        head = '%s %s HTTP/1.1\r\nHost: %s\r\nConnection: close\r\n' % (method, target, host)
        if content_type:
            head += 'Content-Type: %s\r\n' % content_type
        if body is not None:
            head += 'Content-Length: %d\r\n' % len(body)
        s.sendall(head.encode() + b'\r\n' + (body or b''))
        data = b''
        while True:
            chunk = s.recv(1 << 20)
            if not chunk:
                break
            data += chunk
    finally:
        s.close()
    head, _, body = data.partition(b'\r\n\r\n')
    status = int(head.split(b' ')[1]) if head.startswith(b'HTTP/') else 0
    if b'chunked' in head.lower():
        out, rest = b'', body
        while rest:
            size, _, rest = rest.partition(b'\r\n')
            n = int(size.split(b';')[0] or b'0', 16)
            if n == 0:
                break
            out, rest = out + rest[:n], rest[n + 2:]
        body = out
    return status, body


def admin_get(sock, target, timeout=30):
    status, body = unix_request(sock, 'GET', target, timeout=timeout)
    if status == 404:
        return None
    if status != 200:
        raise Exception('%s: HTTP %s %r' % (target, status, body[:120]))
    return json.loads(body)


def checker_hash(sock, account):
    """The hash of the code the checker account `account` holds now on
    the chain of the node at `sock`: 32 bytes, read from the node's list
    (GET /common/checkers) by the reader of the node's tests in Python
    (programs/psinode/tests/psibase.py, unpack_checkers). An error where
    the node gives no list or the list has no entry for the account: no
    claim can be formed for a key of that type, and none is formed any
    other way."""
    repo = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..', '..')
    for folder in (('programs', 'psinode', 'tests'), ('external', 'psio', 'python', 'src')):
        path = os.path.normpath(os.path.join(repo, *folder))
        if path not in sys.path:
            sys.path.insert(0, path)
    import psibase
    status, body = unix_request(sock, 'GET', '/common/checkers', host='psibase.localhost')
    if status != 200:
        raise Exception("the node's /common/checkers does not give the checkers of this chain's keys: HTTP %s %r"
                        % (status, body[:120]))
    code_hash = psibase.unpack_checkers(body).get(psibase.AccountNumber.parse(account))
    if code_hash is None:
        raise Exception('this chain has no checker for that type of key (its node lists no code for `%s`)' % account)
    return code_hash


def du(path):
    """Bytes of the files under a path (their lengths; and the blocks the
    file system holds for them, which differ for a sparse database file)."""
    length = blocks = count = 0
    if os.path.isfile(path):
        st = os.stat(path)
        return {'bytes': st.st_size, 'on_disk': st.st_blocks * 512, 'files': 1}
    for root, _, files in os.walk(path):
        for f in files:
            try:
                st = os.lstat(os.path.join(root, f))
            except OSError:
                continue
            length += st.st_size
            blocks += st.st_blocks * 512
            count += 1
    return {'bytes': length, 'on_disk': blocks, 'files': count}


class _ThreadInfo(ctypes.Structure):
    _fields_ = [('user', ctypes.c_uint64), ('system', ctypes.c_uint64), ('cpu_usage', ctypes.c_int32), ('policy', ctypes.c_int32),
                ('run_state', ctypes.c_int32), ('flags', ctypes.c_int32), ('sleep_time', ctypes.c_int32), ('curpri', ctypes.c_int32),
                ('priority', ctypes.c_int32), ('maxpriority', ctypes.c_int32), ('name', ctypes.c_char * 64)]


def thread_cpu(pid):
    """{thread name: CPU seconds so far (user + system)} of a process, the
    threads of one name summed (macOS: proc_pidinfo). {} where it cannot
    be read."""
    try:
        lib = ctypes.CDLL('/usr/lib/libproc.dylib')
        ids = (ctypes.c_uint64 * 4096)()
        n = lib.proc_pidinfo(pid, 6, ctypes.c_uint64(0), ids, ctypes.sizeof(ids))
        out = {}
        for i in range(max(0, n) // 8):
            info = _ThreadInfo()
            if lib.proc_pidinfo(pid, 5, ctypes.c_uint64(ids[i]), ctypes.byref(info), ctypes.sizeof(info)) == ctypes.sizeof(info):
                name = info.name.decode(errors='replace') or 'main'
                out[name] = out.get(name, 0.0) + (info.user + info.system) / 1e9
        return out
    except Exception:
        return {}


def thread_cores(before, after, wall):
    """Cores each thread used between two readings, the busiest first."""
    used = {name: (after[name] - before.get(name, 0.0)) / wall for name in after}
    return {name: round(v, 3) for name, v in sorted(used.items(), key=lambda kv: -kv[1]) if v >= 0.001}


def load_average():
    return [round(x, 2) for x in os.getloadavg()]


class Chain:
    def __init__(self, args):
        self.args = args
        self.work = os.path.abspath(args.work)
        self.build = os.path.abspath(args.build)
        self.bin = os.path.abspath(args.bin)
        self.psibase = os.path.join(self.build, 'rust', 'release', 'psibase')
        self.bank = os.path.abspath(args.bank)
        self.path = os.path.join(self.work, 'chain.json')
        self.state = json.load(open(self.path)) if os.path.exists(self.path) else {}
        self.dir = os.path.join(self.work, 'prod')
        self.socket = node_socket(self.dir)
        self.log = os.path.join(self.dir, 'log')

    def save(self):
        with open(self.path + '.new', 'w') as f:
            json.dump(self.state, f, indent=1)
        os.replace(self.path + '.new', self.path)

    def result(self, value):
        value['at'] = time.strftime('%Y-%m-%dT%H:%M:%S')
        with open(os.path.join(self.work, 'results.jsonl'), 'a') as f:
            f.write(json.dumps(value) + '\n')
        print(json.dumps(value), flush=True)

    # ---- the nodes ----------------------------------------------------------

    def node_env(self, merge=None):
        env = dict(os.environ)
        env.setdefault(ADMIN_ENROLL_VARIABLE, ADMIN_ENROLL_PASSWORD)
        env['PSINODE_RS_PREFIX'] = self.build
        merge = merge or self.state.get('merge')
        if merge:
            env['PSINODE_RS_STATE_DELTA_MERGE'] = merge
        return env

    def spawn_node(self, directory, argv, env, limit=180):
        """Starts a psinode-rs detached from this script; waits until it
        answers on its socket. Returns its pid."""
        log = open(os.path.join(directory, 'log'), 'a')
        child = subprocess.Popen(argv, stdout=subprocess.DEVNULL, stderr=log, env=env, start_new_session=True,
                                 preexec_fn=raise_files)
        sock = node_socket(directory)
        deadline = time.time() + limit
        while time.time() < deadline:
            if child.poll() is not None:
                raise Exception('the node stopped (%s): %s' % (child.returncode, open(log.name, errors='replace').read()[-1500:]))
            try:
                if admin_get(sock, '/native/admin/rs/status', timeout=3) is not None:
                    return child.pid
            except Exception:
                time.sleep(0.2)
        raise Exception('the node did not answer')

    def node_argv(self, directory, extra):
        # A socket and no TCP port: nothing is served over plain HTTP on a
        # port (rust/node/psinode/VAULT.md, section 8a)
        return [os.path.join(self.bin, 'psinode-rs'), directory, '--insecure-test-mode', '-l', node_socket(directory),
                '--host', 'psibase.localhost', '--p2p',
                '--usage-metering', 'off', '--ui-events', 'off',
                '--artifacts', os.path.join(self.args.cache, 'rs-artifacts')] + extra

    def write_config(self, directory):
        os.makedirs(directory, exist_ok=True)
        path = os.path.join(directory, 'config')
        if not os.path.exists(path):
            with open(path, 'x') as f:
                log_filter = LOG_FILTER + (' or Channel = consensus' if getattr(self.args, 'consensus_log', False) else '')
                f.write(CONFIG % (self.args.service_threads, log_filter, LOG_FORMAT))

    def psibase_cli(self, args, timeout=900, check=True):
        if '-a' in args:
            args = args + ['--proxy', 'unix:' + self.socket]
        r = subprocess.run([self.psibase] + args, capture_output=True, text=True, timeout=timeout)
        if check and r.returncode != 0:
            raise Exception('psibase %s: exit %d: %s' % (' '.join(args[:3]), r.returncode, (r.stdout + r.stderr)[-800:]))
        return r

    def push(self, actions, sign=None, name='actions'):
        path = os.path.join(self.work, name + '.json')
        with open(path, 'w') as f:
            json.dump(actions, f)
        return self.psibase_cli(['push', '-a', self.url()] + (['-s', sign] if sign else []) + [path], timeout=120)

    def url(self):
        return 'http://psibase.localhost/'

    def graphql(self, service, query, timeout=10):
        status, body = unix_request(self.socket, 'POST', '/graphql', host='%s.psibase.localhost' % service,
                                    body=query.encode(), content_type='application/graphql', timeout=timeout)
        result = json.loads(body)
        if result.get('errors'):
            raise Exception(str(result['errors'])[:300])
        return result['data']

    def status(self):
        return admin_get(self.socket, '/native/admin/rs/status', timeout=10)

    def head(self):
        return self.status()['head']['blockNum']

    def running(self):
        pid = self.state.get('pid')
        if not pid:
            return False
        try:
            os.kill(pid, 0)
            return True
        except OSError:
            return False

    def start(self):
        a = self.args
        os.makedirs(self.work, exist_ok=True)
        os.makedirs(a.cache, exist_ok=True)
        if self.running():
            raise SystemExit('the producer runs already (pid %d)' % self.state['pid'])
        new = not self.state
        if new:
            if os.path.exists(self.dir):
                raise SystemExit('%s exists and there is no chain.json' % self.dir)
            key = os.path.join(self.work, 'block.wif')
            r = subprocess.run([self.psibase, 'key', 'generate'], capture_output=True, text=True, check=True)
            with open(os.open(key, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
                f.write(r.stdout.split()[0] + '\n')
            # The producer's ACCOUNT has a key of its own: what the producer
            # sends, and what the producers authorize, is signed with it. The
            # block key signs blocks and nothing else.
            account_key = os.path.join(self.work, 'prod-account.wif')
            r = subprocess.run([self.psibase, 'key', 'generate'], capture_output=True, text=True, check=True)
            with open(os.open(account_key, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
                f.write(r.stdout.split()[0] + '\n')
            self.state = {'block_key': key, 'producer_key': account_key, 'merge': a.merge, 'extra': a.node_option}
        self.write_config(self.dir)
        with open(self.state['block_key']) as f:
            secret = f.read().strip()
        argv = self.node_argv(self.dir, ['-p', 'prod', '--key', secret] + self.state.get('extra', []))
        self.state['argv'] = [x if x != secret else '<block key>' for x in argv]
        self.state['pid'] = self.spawn_node(self.dir, argv, self.node_env())
        self.save()
        out = {'command': 'start', 'pid': self.state['pid'], 'socket': self.socket, 'argv': self.state['argv'],
               'merge': self.state.get('merge') or 'default (8,3,100000000)'}
        if new:
            t = time.time()
            self.psibase_cli(['boot', '-a', self.url(), '-p', 'prod', '--block-key', self.state['block_key'],
                              '-k', self.state['producer_key']])
            count, since = -1, time.time()
            deadline = time.time() + 300
            while time.time() < deadline:
                try:
                    n = len(self.graphql('packages', '{ installed(first: 200) { edges { node { name } } } }')['installed']['edges'])
                except Exception:
                    n = 0
                if n != count:
                    count, since = n, time.time()
                elif n > 0 and time.time() - since > 4:
                    break
                time.sleep(1)
            out.update({'booted_packages': count, 'boot_seconds': time.time() - t})
            if not a.congestion_pricing:
                # The billing service raises its prices while blocks are
                # full; a load at the ceiling would price its hot senders
                # out. "Congested" is set to a level no block reaches.
                def address(trustee, beneficiary, kind):
                    return {'trustee': trustee, 'beneficiary': beneficiary, 'kind': kind, 'tag': '0'}
                self.push([{'sender': 'prod', 'service': 'tokens', 'method': 'transfer',
                            'data': {'token_id': 1, 'from': address('prod', 'prod', 0), 'to': address('vserver', 'vserver', 31),
                                     'amount': {'value': 10 ** 8}, 'memo': 'fuel', 'data': '', 'flags': 0, 'terms': 0}}],
                          sign=self.state['producer_key'], name='fuel-vserver')
                self.push([{'sender': 'vserver', 'service': 'vserver', 'method': m,
                            'data': {'idle_ppm': 999998, 'congested_ppm': 999999}} for m in ('cpu_thresholds', 'net_thresholds')],
                          sign=self.state['producer_key'], name='thresholds')
            self.state['congestion_pricing'] = bool(a.congestion_pricing)
            out['congestion_pricing'] = self.state['congestion_pricing']
            self.state['booted'] = True
            self.save()
        # The other producers (phase 2): each a psinode-rs with a key of
        # its own, a peer of every one started before it
        others = self.state.get('others')
        if new and a.producers > 1:
            others = []
            for i in range(1, a.producers):
                name = 'prod' + 'abcdefghijklmnopqrstuvwxyz'[i]
                key = os.path.join(self.work, '%s.wif' % name)
                r = subprocess.run([self.psibase, 'key', 'generate'], capture_output=True, text=True, check=True)
                with open(os.open(key, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
                    f.write(r.stdout.split()[0] + '\n')
                others.append({'name': name, 'key': key, 'dir': os.path.join(self.work, name)})
            self.state['others'] = others
        for i, node in enumerate(others or []):
            self.write_config(node['dir'])
            with open(node['key']) as f:
                secret = f.read().strip()
            peers = [self.socket] + [node_socket(o['dir']) for o in others[:i]]
            extra = ['-p', node['name'], '--key', secret] + self.state.get('extra', [])
            # a producer on a directory with no database has signed nothing
            if not os.path.exists(os.path.join(node['dir'], 'state')):
                extra += ['--skip-consensus-record-wait']
            for peer in peers:
                extra += ['--peer', peer]
            node['pid'] = self.spawn_node(node['dir'], self.node_argv(node['dir'], extra), self.node_env())
            self.save()
        if new and a.producers > 1 and not a.defer_consensus:
            self.consensus(out)
        # Nodes that produce nothing: peers of every producer's (for an
        # observer of `load --latency` on a node nothing is pushed to)
        followers = self.state.get('followers')
        if new and a.followers:
            followers = [{'name': 'follow' + 'abcdefghijklmnopqrstuvwxyz'[i],
                          'dir': os.path.join(self.work, 'follow' + 'abcdefghijklmnopqrstuvwxyz'[i])} for i in range(a.followers)]
            self.state['followers'] = followers
        for node in followers or []:
            self.write_config(node['dir'])
            extra = list(self.state.get('extra', []))
            for peer in [self.socket] + [node_socket(o['dir']) for o in others or []]:
                extra += ['--peer', peer]
            node['pid'] = self.spawn_node(node['dir'], self.node_argv(node['dir'], extra), self.node_env())
            self.save()
        if followers:
            out['followers'] = [{'name': o['name'], 'pid': o['pid'], 'socket': node_socket(o['dir'])} for o in followers]
        if others:
            out['others'] = [{'name': o['name'], 'pid': o['pid'], 'socket': node_socket(o['dir'])} for o in others]
        out['head'] = self.head()
        self.result(out)

    def consensus(self, out=None):
        """Makes every node of the chain a producer (start does this for a new chain)."""
        a = self.args
        others = self.state['others']
        out = {'command': 'consensus'} if out is None else out
        report = 'command' in out and out['command'] == 'consensus'
        # A producer's claim names the code that checks its key by the hash
        # the chain's node gives for that code now, all 32 bytes
        code_hash = checker_hash(self.socket, 'verify-k1').hex()
        def claim(name, key):
            r = subprocess.run([self.psibase, 'key', 'show', key], capture_output=True, text=True, check=True)
            body = ''.join(line for line in r.stdout.splitlines() if line and not line.startswith('-----'))
            return {'name': name, 'auth': {'verifier': code_hash, 'rawData': base64.b64decode(body).hex()}}
        producers = [claim('prod', self.state['block_key'])] + [claim(o['name'], o['key']) for o in others]
        # every node at the producer's head before the set changes
        for o in others:
            self.wait_head(node_socket(o['dir']), o['pid'], self.head() - 1, 300)
        # A producer authorizes through its ACCOUNT: a producer whose name
        # is no account's counts for nothing, and with too few that count
        # the producers could authorize nothing after the change. The
        # other producers' accounts are open (auth-any): a benchmark's.
        for o in others:
            self.psibase_cli(['create', '-a', self.url(), '-s', self.state['producer_key'], '-i', o['name']], timeout=120)
        # (the sender of a transaction pays for it: `producers` needs fuel)
        def address(trustee, beneficiary, kind):
            return {'trustee': trustee, 'beneficiary': beneficiary, 'kind': kind, 'tag': '0'}
        self.push([{'sender': 'prod', 'service': 'tokens', 'method': 'transfer',
                    'data': {'token_id': 1, 'from': address('prod', 'prod', 0), 'to': address('vserver', name, 31),
                             'amount': {'value': 10 ** 8}, 'memo': 'fuel', 'data': '', 'flags': 0, 'terms': 0}}
                   for name in ['producers'] + [o['name'] for o in others]],
                  sign=self.state['producer_key'], name='fuel-producers')
        # A producer with a key joins a set only as a candidate that has
        # proven the key (regCandidate): the node that holds the key signs
        # a digest made for that account and that claim (its admin API),
        # and the account registers with the signature.
        for o, producer in zip(others, producers[1:]):
            status, body = unix_request(node_socket(o['dir']), 'POST', '/native/admin/keys/prove',
                                        body=json.dumps({'account': o['name'], 'claim': producer['auth']}).encode(),
                                        content_type='application/json')
            if status != 200:
                raise Exception('%s does not prove its block key: %s %s' % (o['name'], status, body[-300:]))
            self.push([{'sender': o['name'], 'service': 'producers', 'method': 'regCandidate',
                        'data': {'endpoint': '', 'claim': producer['auth'], 'proof': json.loads(body)['proof']}}],
                      name='candidate-' + o['name'])
        # The set is the producers' own decision: the one producer in
        # force proposes it, and its proposal is all the yes it needs. It
        # keeps the key it has; the others take the keys they registered.
        self.push([{'sender': 'prod', 'service': 'producers', 'method': 'propose',
                    'data': {'change': {'Set': {'bft': a.consensus == 'bft', 'producers': [p['name'] for p in producers]}}}}],
                  sign=self.state['producer_key'], name='consensus')
        self.state['consensus'] = '%s, %d producers' % (a.consensus, len(producers))
        self.save()
        time.sleep(8)
        out['consensus'] = self.state['consensus']
        out['log_consensus'] = re.findall(r'Active producers: [^\n]*', open(self.log, errors='replace').read())[-2:]
        if report:
            out['head'] = self.head()
            self.result(out)

    def leader(self):
        """The producer that made the newest block (by the nodes' logs)."""
        best = (0, 'prod')
        for n in self.nodes():
            path = self.log if n[1] == self.dir else os.path.join(n[1], 'log')
            with open(path, 'rb') as f:
                f.seek(max(0, os.path.getsize(path) - 400000))
                found = PRODUCED.findall(f.read().decode(errors='replace'))
            if found:
                best = max(best, (int(found[-1][1][:8], 16), n[0]))
        return best[1]

    def nodes(self):
        """(name, directory, socket, pid) of every producer, the one that booted first."""
        return [('prod', self.dir, self.socket, self.state.get('pid'))] + [
            (o['name'], o['dir'], node_socket(o['dir']), o.get('pid')) for o in self.state.get('others', [])]

    def stop_pid(self, pid, limit=120):
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            return
        deadline = time.time() + limit
        while time.time() < deadline:
            try:
                os.kill(pid, 0)
            except OSError:
                return
            # (a child of this script stays a zombie until it is waited for)
            try:
                if os.waitpid(pid, os.WNOHANG)[0] == pid:
                    return
            except ChildProcessError:
                pass
            time.sleep(0.2)
        os.kill(pid, signal.SIGKILL)

    def stop(self):
        t = time.time()
        for o in reversed(self.state.get('others', []) + self.state.get('followers', [])):
            if o.get('pid'):
                self.stop_pid(o['pid'])
                o['pid'] = None
        if self.running():
            self.stop_pid(self.state['pid'])
        self.state['pid'] = None
        self.save()
        self.result({'command': 'stop', 'seconds': time.time() - t})

    # ---- the accounts -------------------------------------------------------

    def setup(self):
        a = self.args
        s = self.state
        out = {'command': 'setup', 'load': load_average()}
        if 'token' not in s:
            wif = os.path.join(self.work, 'account.wif')
            pem = os.path.join(self.work, 'account.pem')
            r = subprocess.run([self.psibase, 'key', 'generate'], capture_output=True, text=True, check=True)
            with open(os.open(wif, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
                f.write(r.stdout.split()[0] + '\n')
            r = subprocess.run([self.psibase, 'key', 'show', '--private', '--pem', wif], capture_output=True, text=True, check=True)
            with open(os.open(pem, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
                f.write(r.stdout)
            for attempt in range(8):
                r = self.psibase_cli(['create', '-a', self.url(), '-s', s['producer_key'], '-k', wif, ISSUER], timeout=120, check=False)
                if r.returncode == 0:
                    break
                time.sleep(2)
            else:
                raise Exception('create %s: %s' % (ISSUER, (r.stdout + r.stderr)[-500:]))

            def address(trustee, beneficiary, kind):
                return {'trustee': trustee, 'beneficiary': beneficiary, 'kind': kind, 'tag': '0'}
            self.push([{'sender': 'prod', 'service': 'tokens', 'method': 'transfer',
                        'data': {'token_id': 1, 'from': address('prod', 'prod', 0), 'to': address('vserver', name, 31),
                                 'amount': {'value': 500000 * 10000}, 'memo': 'fuel', 'data': '', 'flags': 0, 'terms': 0}}
                       for name in [ISSUER, 'transact', 'accounts']], sign=s['producer_key'], name='fuel')
            self.push([{'sender': ISSUER, 'service': 'tokens', 'method': 'create',
                        'data': {'precision': 4, 'max_issued': {'value': 9 * 10 ** 15}}}], sign=wif, name='create')
            token = None
            for tid in range(1, 1000):
                try:
                    t = self.graphql('tokens', '{ token(tokenId: %d) { id issuer } }' % tid)['token']
                except Exception:
                    break
                if t is None:
                    break
                if t['issuer'] == ISSUER:
                    token = t
            if token is None:
                raise Exception('no token of the issuer after create')
            s.update({'token': token['id'], 'account_wif': wif, 'account_pem': pem, 'accounts': 0})
            self.save()
        first = s.get('accounts', 0)
        if a.accounts > first:
            argv = [self.bank, 'setup', '-a', self.url(), '--unix', self.socket,
                    '--accounts', str(a.accounts), '--first', str(first), '--account-key', s['account_wif'],
                    '--sign', s['account_pem'], '--producer-key', s['producer_key'], '--issuer', ISSUER,
                    '--token-id', str(s['token']), '--balance', str(a.balance), '--fuel', str(a.fuel),
                    '--hot-fuel', str(a.hot_fuel), '--chunk', str(a.chunk), '--parallel', str(a.parallel)]
            head0, cpu0, t = self.head(), cpu_seconds(s['pid']), time.time()
            r = subprocess.run(argv, stdout=subprocess.PIPE, text=True, preexec_fn=raise_files)
            if r.returncode != 0 or not r.stdout.strip():
                raise Exception('psibase-bank setup: exit %d' % r.returncode)
            made = json.loads(r.stdout.strip().splitlines()[-1])
            cpu1 = cpu_seconds(s['pid'])
            out.update(made)
            out.update({'wall_seconds': time.time() - t, 'blocks': [head0, self.head()],
                        'node_cpu_seconds': sum(cpu1) - sum(cpu0), 'load_end': load_average()})
            # With failed chunks (the treasury of a dev chain's producer
            # pays for about 800,000 accounts) the accounts below the
            # lowest failed chunk are complete: the clients draw from
            # those alone.
            s['accounts'] = a.accounts
            s['balance'] = a.balance
            if made['failed_chunks']:
                s['existing'] = made['complete_below']
                if s['existing'] < 2:
                    raise Exception('setup made no accounts: %s' % made['failures'])
            self.save()
            out['existing'] = s.get('existing') or s['accounts']
        out['accounts_total'] = s.get('accounts', 0)
        out['token'] = s['token']
        self.result(out)

    # ---- a load -------------------------------------------------------------

    def scan(self, first, last, run_id=0, listed=None):
        argv = [self.bank, 'scan', '--socket', self.socket, '--from', str(first), '--to', str(last), '--run-id', str(run_id)] + (['--list', listed] if listed else [])
        r = subprocess.run(argv, capture_output=True, text=True)
        if r.returncode != 0:
            raise Exception('psibase-bank scan: %s' % r.stderr[-600:])
        lines = [json.loads(line) for line in r.stdout.strip().splitlines()]
        return lines[:-1], lines[-1]

    def delta_set(self):
        try:
            return admin_get(self.socket, '/native/admin/rs/state-delta-set', timeout=10)
        except Exception:
            return None

    def monitor(self, stop, every, rows):
        """While a load runs: the head, the last finished checkpoint, the
        node's CPU, the files of the deltas."""
        pid = self.state['pid']
        deltas = os.path.join(self.dir, 'state', 'state-deltas')
        self.set_ids = {}
        while not stop.wait(every):
            try:
                row = {'t': time.time(), 'head': self.head(), 'cpu': cpu_seconds(pid), 'load': load_average()[0],
                       'threads': thread_cpu(pid)}
                the_set = self.delta_set()
                if the_set:
                    row['checkpoint'] = the_set.get('checkpoint')
                    row['standing'] = len(the_set.get('standing', []))
                    row['decided'] = len(the_set.get('decided', []))
                others = []
                for o in self.state.get('others', []):
                    try:
                        sock = node_socket(o['dir'])
                        other_set = admin_get(sock, '/native/admin/rs/state-delta-set', timeout=10) or {}
                        others.append([admin_get(sock, '/native/admin/rs/status', timeout=10)['head']['blockNum'], other_set.get('checkpoint')])
                    except Exception:
                        others.append(None)
                if others:
                    row['others'] = others
                merged = os.path.join(deltas, 'merged')
                if os.path.isdir(merged):
                    names = os.listdir(merged)
                    row['merged_files'] = len(names)
                    row['partial'] = len([n for n in names if n.endswith('.partial')])
                    row['merged_bytes'] = du(merged)['bytes']
                    row['sets_bytes'] = du(os.path.join(deltas, 'sets'))['bytes']
                    row['block_delta_files'] = len([n for n in os.listdir(deltas) if n.endswith('.delta')])
                try:
                    row['attest'] = admin_get(self.socket, '/native/admin/rs/delta-set-attested', timeout=10)
                except Exception:
                    pass
                # the id of every set every node has made (a set that an
                # attested one replaced is removed later: seen here first)
                for name, directory, _, _ in self.nodes():
                    d = os.path.join(directory, 'state', 'state-deltas', 'sets')
                    seen = self.set_ids.setdefault(name, {})
                    for f in (os.listdir(d) if os.path.isdir(d) else []):
                        if f.endswith('.set') and f[:8] not in seen:
                            try:
                                seen[f[:8]] = hashlib.sha256(open(os.path.join(d, f), 'rb').read()).hexdigest()
                            except OSError:
                                pass
                rows.append(row)
            except Exception as e:
                rows.append({'t': time.time(), 'error': str(e)[:200]})

    def load(self):
        a = self.args
        s = self.state
        if not self.running():
            raise SystemExit('the producer does not run')
        run_id = random.getrandbits(31) | 1
        out = {'command': 'load', 'label': a.label, 'clients': a.clients, 'connections': a.connections, 'rate': a.rate,
               'seconds': a.seconds, 'warmup': a.warmup, 'wait_for': a.wait_for, 'dist': a.dist, 'skew': a.skew,
               'accounts': s['accounts'], 'existing': s.get('existing') or s['accounts'], 'seed': a.seed, 'run_id': '%08x' % run_id, 'load_before': load_average()}
        if not a.connections:
            a.connections = max(256, int(2 * a.rate / a.clients) + 1) if a.rate else 256
            out['connections'] = a.connections
        if s.get('accounts', 0) < 2:
            raise SystemExit('chain.json has no accounts: run setup first')
        total = a.warmup + a.seconds
        head0 = self.head()
        start = time.time()
        children = []
        nodes = self.nodes()
        out['producers'] = [n[0] for n in nodes]
        out['leader'] = self.leader()
        # which nodes the clients push to: all of them in turn, the one
        # that makes the blocks now, all but that one, or those named
        targets = nodes
        if a.target == 'leader':
            targets = [n for n in nodes if n[0] == out['leader']]
        elif a.target == 'others':
            targets = [n for n in nodes if n[0] != out['leader']]
        elif a.target != 'all':
            targets = [n for n in nodes if n[0] in a.target.split(',')]
        out['targets'] = [n[0] for n in targets]
        observers = []
        if a.latency:
            # One observer on a node the clients push to and one on a node
            # they do not push to (a follower, or a producer --target left out)
            followers = [(o['name'], o['dir'], node_socket(o['dir']), o.get('pid')) for o in s.get('followers', [])]
            pushed = [n[0] for n in targets]
            if a.observe:
                watched = [n for name in a.observe.split(',') for n in nodes + followers if n[0] == name]
            else:
                watched = targets[:1] + [n for n in followers + nodes if n[0] not in pushed][:1]
            if not [n for n in watched if n[0] not in pushed]:
                raise SystemExit('--latency: the clients push to every node. Start a node nothing is pushed to (start --followers 1) or name fewer with --target')
            for n in watched:
                sock = node_socket(n[1])
                behind = head0 - admin_get(sock, '/native/admin/rs/status', timeout=10)['head']['blockNum']
                if behind > 2:
                    raise SystemExit('--latency: %s is %d blocks behind' % (n[0], behind))
                listed = os.path.join(self.work, 'latency-%08x-%s.txt' % (run_id, n[0]))
                argv = [self.bank, 'observe', '--socket', sock, '--run-id', str(run_id), '--seconds', str(total + a.settle + 4),
                        '--poll-us', str(a.observe_poll_us), '--list', listed, '--blocks', listed[:-4] + '-blocks.txt']
                err = open(os.path.join(self.work, 'observe-%s.err' % n[0]), 'w')
                observers.append((n[0], 'pushed to' if n[0] in pushed else 'not pushed to', listed,
                                  subprocess.Popen(argv, stdout=subprocess.PIPE, stderr=err, text=True)))
        for i in range(a.clients):
            sock = targets[i % len(targets)][2]
            argv = [self.bank, 'client', '-a', self.url(), '--unix', sock,
                    '--accounts', str(s['accounts']), '--existing', str(s.get('existing', 0)),
                    '--token-id', str(s['token']), '--sign', s['account_pem'],
                    '--seed', str(a.seed), '--client', str(i), '--run-id', str(run_id), '--dist', a.dist,
                    '--skew', str(a.skew), '-c', str(a.connections), '--rate', str(a.rate / a.clients if a.rate else 0),
                    '--duration', str(total), '--wait-for', a.wait_for, '--signers', str(a.signers),
                    '--expire-seconds', str(a.expire_seconds)]
            if a.rate:
                # A signed transfer must not wait in the client's queue for
                # longer than it is valid: at most 4 s of the client's rate
                argv += ['--queue', str(int(max(32, min(2048, 4 * a.rate / a.clients))))]
            if a.outcomes:
                argv += ['--outcomes', os.path.join(self.work, 'outcomes-%08x-%d.txt' % (run_id, i))]
            if a.latency:
                argv += ['--memo-time']
            out.setdefault('client_targets', []).append(targets[i % len(targets)][0])
            err = open(os.path.join(self.work, 'client%d.err' % i), 'w')
            children.append(subprocess.Popen(argv, stdout=subprocess.PIPE, stderr=err, text=True, preexec_fn=raise_files))
        rows, stop = [], threading.Event()
        watcher = None
        if a.monitor:
            watcher = threading.Thread(target=self.monitor, args=(stop, a.monitor, rows), daemon=True)
            watcher.start()
        # (the clients fill their queues of signed transfers first: up to a few seconds)
        time.sleep(a.warmup + 2)
        cpu0, wall0, threads0 = cpu_seconds(s['pid']), time.time(), thread_cpu(s['pid'])
        all0 = {n[0]: (cpu_seconds(n[3]), thread_cpu(n[3])) for n in nodes}
        def messages():
            found = {}
            for n in nodes:
                try:
                    st = admin_get(node_socket(n[1]), '/native/admin/rs/status', timeout=10)
                    found[n[0]] = (st['messagesReceived'], st['messagesSent'])
                except Exception:
                    pass
            return found
        messages0 = messages()
        out['load_start'] = load_average()
        sampler = None
        if a.sample:
            time.sleep(min(10, a.seconds / 4))
            out['sample'] = os.path.join(self.work, 'sample-%s-%08x.txt' % (a.label or 'load', run_id))
            sampler = subprocess.Popen(['sample', str(s['pid']), str(a.sample), '-file', out['sample']],
                                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(max(0, start + total - 1 - time.time()))
        cpu1, wall1, threads1 = cpu_seconds(s['pid']), time.time(), thread_cpu(s['pid'])
        if len(nodes) > 1:
            out['every_node'] = {}
            for n in nodes:
                c0, t0 = all0[n[0]]
                c1, t1 = cpu_seconds(n[3]), thread_cpu(n[3])
                if not c0 or not c1:
                    # (the node was stopped while the load ran)
                    out['every_node'][n[0]] = {'cores_used': 0, 'threads_cores': {}, 'stopped': True}
                    continue
                out['every_node'][n[0]] = {'cores_used': (sum(c1) - sum(c0)) / (wall1 - wall0),
                                           'threads_cores': dict(list(thread_cores(t0, t1, wall1 - wall0).items())[:8])}
            out['all_nodes_cores_used'] = sum(v['cores_used'] for v in out['every_node'].values())
        messages1 = messages()
        out['load_end'] = load_average()
        clients = []
        for i, child in enumerate(children):
            text, _ = child.communicate(timeout=total + 300)
            if child.returncode != 0 or not text.strip():
                raise Exception('client %d: exit %s: %s' % (i, child.returncode, open(os.path.join(self.work, 'client%d.err' % i)).read()[-600:]))
            clients.append(json.loads(text.strip().splitlines()[-1]))
        if sampler:
            sampler.wait(timeout=a.sample + 120)
        stop.set()
        if watcher:
            watcher.join()
        time.sleep(a.settle)
        if observers:
            # Signing to the block being received, each transfer signed in
            # the measured window (the warm-up left out), at each node
            def spread(ms):
                ms = sorted(ms)
                if not ms:
                    return {'count': 0}
                at = lambda p: round(ms[max(1, min(len(ms), -(-len(ms) * p // 100))) - 1], 3)  # noqa: E731
                return {'count': len(ms), 'min': round(ms[0], 3), 'p50': at(50), 'p90': at(90), 'p99': at(99), 'max': round(ms[-1], 3),
                        'mean': round(statistics.mean(ms), 3)}
            out['latency'], seen = {}, {}
            in_window = lambda signed: wall0 * 1e6 < signed <= wall1 * 1e6  # noqa: E731
            closed = {}
            for n in nodes:
                for m in PRODUCED.finditer(open(os.path.join(n[1], 'log'), errors='replace').read()):
                    closed[int(m.group(2)[:8], 16)] = (parse_time(m.group(1)), n[0])
            for name, role, listed, child in observers:
                text, _ = child.communicate(timeout=120)
                if child.returncode != 0 or not text.strip():
                    raise Exception('observer of %s: exit %s: %s' % (name, child.returncode, open(os.path.join(self.work, 'observe-%s.err' % name)).read()[-600:]))
                whole = json.loads(text.strip().splitlines()[-1])
                timed = [[int(x) for x in line.split()] for line in open(listed)]
                timed = [t for t in timed if in_window(t[3])]
                seen[name] = {(t[0], t[1]): (t[4], t[5]) for t in timed}
                # Where the time of a block goes at this node, by its log
                # (milliseconds; the log's times are whole milliseconds)
                # and by the observer (received, irreversible)
                directory = [n[1] for n in nodes + [(o['name'], o['dir']) for o in s.get('followers', [])] if n[0] == name][0]
                log = open(os.path.join(directory, 'log'), errors='replace').read()
                at = {}
                for m in VALIDATED.finditer(log):
                    b = at.setdefault(int(m.group(4)[:8], 16), {})
                    b['validated'], b['validation'], b['transactions'] = parse_time(m.group(1)), float(m.group(3)) / 1000, int(m.group(2))
                    b['validation_start'] = b['validated'] - b['validation']
                for m in SIGNED.finditer(log):
                    at.setdefault(int(m.group(3)[:8], 16), {}).setdefault('signed_' + m.group(2), parse_time(m.group(1)))
                for line in open(listed[:-4] + '-blocks.txt'):
                    number, received, final, _ = [int(x) for x in line.split()]
                    b = at.setdefault(number, {})
                    b['received'] = received / 1e6
                    if final:
                        b['irreversible'] = final / 1e6
                for number, (t, by) in closed.items():
                    at.setdefault(number, {}).update({'closed': t, 'by': by})
                mine = [b for b in at.values() if 'closed' in b and wall0 < b['closed'] <= wall1]
                steps = [('closed_to_validation_start', 'closed', 'validation_start'), ('validation', 'validation_start', 'validated'),
                         ('validated_to_signed_prepare', 'validated', 'signed_prepare'), ('closed_to_signed_prepare', 'closed', 'signed_prepare'),
                         ('signed_prepare_to_signed_commit', 'signed_prepare', 'signed_commit'),
                         ('signed_commit_to_irreversible', 'signed_commit', 'irreversible'),
                         ('closed_to_received', 'closed', 'received'), ('received_to_irreversible', 'received', 'irreversible'),
                         ('closed_to_irreversible', 'closed', 'irreversible')]
                timeline = {}
                for whose, chosen in (('blocks_it_produced', [b for b in mine if b['by'] == name]), ('blocks_of_others', [b for b in mine if b['by'] != name])):
                    if chosen:
                        timeline[whose] = {'blocks': len(chosen)}
                        for step, x, y in steps:
                            values = [1000 * (b[y] - b[x]) for b in chosen if x in b and y in b]
                            if values:
                                timeline[whose][step] = spread(values)
                out['latency'][name] = {
                    'node': role,
                    'signed_to_block_received_ms': spread([(t[4] - t[3]) / 1000 for t in timed]),
                    'signed_to_final_ms': spread([(t[5] - t[3]) / 1000 for t in timed if t[5]]),
                    'not_final_when_the_observer_ended': len([t for t in timed if not t[5]]),
                    'timeline_ms': timeline,
                    'whole_run': {k: whole[k] for k in ('blocks', 'transfers', 'without_time', 'received_before_signed', 'in_a_block_again',
                                                        'failed_requests', 'connections_made', 'not_final_at_the_end', 'latency_ms', 'final_ms',
                                                        'block_received_to_final_ms', 'block_interval_ms', 'resolution_ms', 'final_resolution_ms')}}
            names = [o[0] for o in observers]
            if len(names) >= 2:
                both = set(seen[names[0]]) & set(seen[names[1]])
                out['latency']['%s after %s ms' % (names[1], names[0])] = {
                    'block_received': spread([(seen[names[1]][k][0] - seen[names[0]][k][0]) / 1000 for k in both]),
                    'final': spread([(seen[names[1]][k][1] - seen[names[0]][k][1]) / 1000 for k in both if seen[names[1]][k][1] and seen[names[0]][k][1]])}
            out['latency_note'] = ('signed_to_block_received_ms: for each transfer signed in the measured window, the time the block that holds it '
                                   'was first read at that node minus the time in its memo (read immediately before it was signed); '
                                   'signed_to_final_ms: the same for the time that node\'s status first named the block or a later one as irreversible; '
                                   'the node is asked for its status every %d us (resolution_ms, final_resolution_ms: for each block, from the last status that did not show it being asked for to the one that shows it being received); '
                                   'timeline_ms: per block closed in the window, between the lines of that node\'s log (closed: the producer\'s "Produced block"; validation: the "Validated block" time, its start that long before the line; '
                                   'signed_prepare, signed_commit: with start --consensus-log, BFT) and the observer\'s received and irreversible' % a.observe_poll_us)
        head1 = self.head()
        failures = {}
        for c in clients:
            for k, v in c['failures'].items():
                failures[k] = failures.get(k, 0) + v
        out['client'] = {
            'submitted': sum(c['submitted'] for c in clients), 'accepted': sum(c['accepted'] for c in clients),
            'failed': sum(c['failed'] for c in clients), 'failures': failures,
            'seconds': max(c['seconds'] for c in clients),
            'latency_ms': {k: max(c['latency_ms'][k] for c in clients) if k == 'max' else statistics.median(c['latency_ms'][k] for c in clients)
                           for k in ('p50', 'p90', 'p99', 'max')},
            'latency_note': 'p50/p90/p99: the median over the clients of each client\'s percentile; max: the largest',
            'queue_wait_fraction': max(c['queue_wait_fraction'] for c in clients),
            'late_seconds_per_connection': max(c['late_seconds_per_connection'] for c in clients),
            'per_client_accepted': [c['accepted'] for c in clients],
        }
        user, system = cpu1[0] - cpu0[0], cpu1[1] - cpu0[1]
        out['node_cpu'] = {'user': user, 'system': system, 'wall': wall1 - wall0, 'cores_used': (user + system) / (wall1 - wall0)}
        out['node_threads_cores'] = thread_cores(threads0, threads1, wall1 - wall0)
        # What the blocks hold
        blocks, whole = self.scan(head0 + 1, head1, run_id, os.path.join(self.work, 'included-%08x.txt' % run_id) if a.outcomes else None)
        if a.outcomes:
            # What each client was told against what the blocks hold
            where = {}
            for line in open(os.path.join(self.work, 'included-%08x.txt' % run_id)):
                c, n, b = line.split()
                where.setdefault((int(c), int(n)), []).append(int(b))
            out['outcomes'] = []
            for i in range(a.clients):
                told = [line.rstrip('\n').split('\t') for line in open(os.path.join(self.work, 'outcomes-%08x-%d.txt' % (run_id, i)))]
                yes = [int(t[0]) for t in told if not t[2]]
                no = [(int(t[0]), t[2]) for t in told if t[2]]
                kinds = {}
                for n, kind in no:
                    k = kinds.setdefault(kind[:70], [0, 0])
                    k[0] += 1
                    k[1] += (i, n) in where
                out['outcomes'].append({'client': i, 'target': out['client_targets'][i], 'told_yes': len(yes),
                                        'told_yes_in_chain': len([n for n in yes if (i, n) in where]),
                                        'told_yes_not_in_chain': len([n for n in yes if (i, n) not in where]),
                                        'told_no': len(no), 'told_no_but_in_chain': len([n for n, _ in no if (i, n) in where]),
                                        'told_no_by_kind [count, in chain]': kinds,
                                        'in_chain': len([k for k in where if k[0] == i]),
                                        'in_chain_never_answered': len([k for k in where if k[0] == i]) - len([n for n in yes if (i, n) in where]) - len([n for n, _ in no if (i, n) in where])})
            out['in_more_than_one_block'] = len([k for k, v in where.items() if len(v) > 1])
        out['blocks'] = [head0 + 1, head1]
        out['included'] = whole['transfers']
        out['repeated'] = whole.get('repeated')
        out['repeated_note'] = 'transfers of this run that are in the blocks more than once'
        out['included_note'] = 'transfers of this run in the blocks of the run, counted from the blocks'
        produced = {}
        for n in nodes:
            path = self.log if n[1] == self.dir else os.path.join(n[1], 'log')
            for m in PRODUCED.finditer(open(path, errors='replace').read()):
                produced[int(m.group(2)[:8], 16)] = parse_time(m.group(1))
        window = [b for b in blocks if b['block'] in produced and wall0 < produced[b['block']] <= wall1]
        if window:
            before = [produced[n] for n in produced if produced[n] <= wall0]
            span = produced[window[-1]['block']] - (max(before) if before else wall0)
            transfers = sum(b['transfers'] for b in window)
            per_block = [b['transfers'] for b in window]
            times = [produced[b['block']] for b in window]
            gaps = [y - x for x, y in zip(times, times[1:])]
            out['window'] = {
                'blocks': len(window), 'span_seconds': span, 'transfers': transfers, 'per_second': transfers / span,
                'per_block': {'min': min(per_block), 'median': statistics.median(per_block), 'max': max(per_block)},
                'block_bytes': {'median': statistics.median(b['bytes'] for b in window), 'max': max(b['bytes'] for b in window)},
                'block_interval_seconds': {'min': min(gaps), 'median': statistics.median(gaps), 'max': max(gaps),
                                           'mean': statistics.mean(gaps)} if gaps else None,
                'node_cpu_ms_per_transfer': 1000 * (user + system) * (span / (wall1 - wall0)) / max(1, transfers),
            }
        if len(nodes) > 1 and window and transfers:
            out['messages_per_transfer'] = {n: {'received': (messages1[n][0] - messages0[n][0]) / transfers, 'sent': (messages1[n][1] - messages0[n][1]) / transfers}
                                            for n in messages1 if n in messages0}
            out['messages_note'] = 'p2p messages of each node in the measured window / the transfers in the blocks of that window (the blocks\' own messages are in it)'
        log = open(self.log, errors='replace').read()
        out['log'] = {'warnings': len(re.findall(r'\] \[warning\]', log)), 'errors': len(re.findall(r'\] \[(?:error|critical)\]', log))}
        if rows:
            ok = [r for r in rows if 'head' in r]
            per = self.checkpoint_blocks()
            lags = [(r['head'] - r['checkpoint']) / per for r in ok if r.get('checkpoint')]
            out['merge'] = {
                'blocks_a_checkpoint': per,
                'lag_checkpoints': {'max': max(lags), 'median': statistics.median(lags), 'last': lags[-1]} if lags else None,
                'lag_note': '(head - last finished checkpoint) / blocks a checkpoint, sampled every %g s; below 1 the merge thread is at the newest checkpoint there is' % a.monitor,
                'samples': len(ok), 'errors': len(rows) - len(ok),
            }
            if len(ok) >= 2:
                span = ok[-1]['t'] - ok[0]['t']
                out['merge']['threads_cores_whole_run'] = thread_cores(ok[0]['threads'], ok[-1]['threads'], span)
                busy = ok[-1]['threads'].get('state-delta-merge', 0) - ok[0]['threads'].get('state-delta-merge', 0)
                out['merge']['merge_thread_cpu_seconds'] = busy
                out['merge']['delta_thread_cpu_seconds'] = ok[-1]['threads'].get('state-delta', 0) - ok[0]['threads'].get('state-delta', 0)
            with open(os.path.join(self.work, 'monitor-%08x.json' % run_id), 'w') as f:
                json.dump(rows, f)
            if len(nodes) > 1:
                ids = self.set_ids
                every = sorted(set().union(*[set(v) for v in ids.values()]))
                out['set_ids'] = {'checkpoints_seen': len(every), 'on_every_node': len([c for c in every if all(c in ids[n] for n in ids)]),
                                  'differing': [int(c, 16) for c in every if len({ids[n][c] for n in ids if c in ids[n]}) > 1],
                                  'note': 'the sha256 of each sets/<checkpoint>.set of each node, read every %g s while the load ran' % a.monitor}
                with open(os.path.join(self.work, 'set-ids-%08x.json' % run_id), 'w') as f:
                    json.dump(ids, f)
        self.result(out)

    def checkpoint_blocks(self):
        f, l = 16, 2
        if self.state.get('merge'):
            f, l = [int(x) for x in self.state['merge'].split(',')[:2]]
        return f ** l

    # ---- sizes --------------------------------------------------------------

    def sizes(self):
        state = os.path.join(self.dir, 'state')
        deltas = os.path.join(state, 'state-deltas')
        out = {'command': 'sizes', 'head': self.head() if self.running() else None}
        block_deltas = [f for f in os.listdir(deltas) if f.endswith('.delta')]
        sizes = {int(f[:8], 16): os.path.getsize(os.path.join(deltas, f)) for f in block_deltas}
        out['block_deltas'] = {'files': len(sizes), 'bytes': sum(sizes.values()),
                               'first': min(sizes) if sizes else None, 'last': max(sizes) if sizes else None}
        out['merged_dir'] = du(os.path.join(deltas, 'merged'))
        out['sets_dir'] = du(os.path.join(deltas, 'sets'))
        the_set = self.delta_set() if self.running() else None
        if the_set:
            out['delta_set'] = the_set
        out['state_dir'] = du(state)
        out['state_dir_without_deltas'] = {k: out['state_dir'][k] - du(deltas)[k] for k in ('bytes', 'on_disk')}
        out['state_dir_files'] = {name: du(os.path.join(state, name)) for name in sorted(os.listdir(state)) if name != 'state-deltas'}
        out['node_dir_files'] = {name: du(os.path.join(self.dir, name)) for name in sorted(os.listdir(self.dir)) if name not in ('state', 'socket')}
        out['block_delta_sizes'] = None
        with open(os.path.join(self.work, 'block-delta-sizes.json'), 'w') as f:
            json.dump(sizes, f)
        self.result(out)

    def sets(self):
        """Whether every producer has the same delta set at every checkpoint."""
        found = {}
        for name, directory, _, _ in self.nodes() + [(os.path.basename(d), d, 0, 0) for d in self.args.also]:
            d = os.path.join(directory, 'state', 'state-deltas', 'sets')
            found[name] = {int(f[:8], 16): open(os.path.join(d, f), 'rb').read() for f in os.listdir(d) if f.endswith('.set')} if os.path.isdir(d) else {}
        names = sorted(found)
        every = sorted(set().union(*[set(v) for v in found.values()]))
        common = [c for c in every if all(c in found[n] for n in names)]
        differ = [c for c in common if len({found[n][c] for n in names}) > 1]
        self.result({'command': 'sets', 'nodes': names, 'checkpoints_of_each': {n: len(found[n]) for n in names},
                     'checkpoints_of_all': len(common), 'first': common[0] if common else None, 'last': common[-1] if common else None,
                     'differing': differ,
                     'set_ids': {c: hashlib.sha256(found[names[0]][c]).hexdigest() for c in common[-3:]},
                     'missing_somewhere': [c for c in every if c not in common][:20]})

    def attest(self):
        """What every node logged as attested: whether they agree, how many
        blocks after a checkpoint its set was revealed, and how long after
        the checkpoint's block it was attested (its revealing block
        irreversible on that node)."""
        line = re.compile(r'^\[(\S+?)Z?\] [^\n]*Delta set attested: the set at block (\d+) is ([0-9A-Fa-f]{64}) \(revealed by block (\d+)', re.M)
        nodes = self.nodes()
        produced, found = {}, {}
        for n in nodes:
            text = open(self.log if n[1] == self.dir else os.path.join(n[1], 'log'), errors='replace').read()
            for m in PRODUCED.finditer(text):
                produced[int(m.group(2)[:8], 16)] = parse_time(m.group(1))
            found[n[0]] = {int(m.group(2)): (m.group(3).lower(), int(m.group(4)), parse_time(m.group(1))) for m in line.finditer(text)}
        per = self.checkpoint_blocks()
        every = sorted(set().union(*[set(v) for v in found.values()]))
        first = self.args.first or (every[0] if every else 0)
        every = [c for c in every if c >= first]
        on_all = [c for c in every if all(c in found[n] for n in found)]
        expected = list(range(every[0], every[-1] + 1, per)) if every else []
        reveal = [found[nodes[0][0]][c][1] - c for c in on_all]
        lag = [max(found[n][c][2] for n in found) - produced[c] for c in on_all if c in produced]
        def summary(v):
            return {'min': min(v), 'median': statistics.median(v), 'max': max(v)} if v else None
        self.result({'command': 'attest', 'nodes': [n[0] for n in nodes], 'blocks_a_checkpoint': per,
                     'first': every[0] if every else None, 'last': every[-1] if every else None,
                     'checkpoints_in_range': len(expected), 'attested_on_every_node': len(on_all),
                     'not_attested': [c for c in expected if c not in on_all][:40],
                     'differing_ids': [c for c in on_all if len({found[n][c][0] for n in found}) > 1],
                     'differing_revealing_block': [c for c in on_all if len({found[n][c][1] for n in found}) > 1],
                     'reveal_lag_blocks': summary(reveal),
                     'attested_seconds_after_checkpoint_block': summary(lag),
                     'attested_note': 'the last of the nodes to log it, after the checkpoint block was produced',
                     'attested_per_node': {n: len([c for c in found[n] if c >= first]) for n in found}})

    # ---- a fresh node to the producer's head ---------------------------------

    def same_state(self, sock, pid=None, limit=900):
        """Whether the node at `sock` has the producer's state checksum at
        one block (state_deltas_live.py's `same_state`). The node is
        first let reach the producer's head; then both are asked at the
        same moment, again and again, until both have answered for one
        block (a checksum of a large state takes many blocks' time)."""
        deadline = time.time() + limit
        while time.time() < deadline:
            try:
                if admin_get(sock, '/native/admin/rs/status', timeout=10)['head']['blockNum'] >= self.head() - 1:
                    break
            except Exception:
                pass
            time.sleep(0.5)
        seen = ({}, {})

        def ask(path, answers):
            try:
                checksum = admin_get(path, '/native/admin/rs/state-checksum', timeout=600)
                answers[checksum['blockId']] = checksum
            except Exception:
                time.sleep(0.2)
        while time.time() < deadline:
            threads = [threading.Thread(target=ask, args=(path, answers)) for path, answers in zip((self.socket, sock), seen)]
            for t in threads:
                t.start()
            for t in threads:
                t.join()
            both = set(seen[0]) & set(seen[1])
            if both:
                block = max(both)
                return seen[0][block] == seen[1][block], block
        return False, None

    def follower(self, directory, extra, limit=180):
        self.write_config(directory)
        argv = self.node_argv(directory, ['--peer', self.socket] + extra)
        return self.spawn_node(directory, argv, self.node_env(), limit), argv

    def genesis(self):
        """The id of the chain's first block (block 2), from the log of the node that booted it."""
        return re.search(r'Produced block[^0-9A-F\n]*(00000002[0-9A-F]{56})', open(self.log, errors='replace').read()).group(1)

    def wait_head(self, sock, pid, target, limit, marks=()):
        """Polls a node's head until it is `target`: (seconds from now,
        {mark: seconds when the head first was at or past it})."""
        start, seen = time.time(), {}
        while time.time() - start < limit:
            try:
                head = admin_get(sock, '/native/admin/rs/status', timeout=10)['head']['blockNum']
            except Exception:
                head = 0
                try:
                    os.kill(pid, 0)
                except OSError:
                    raise Exception('the node stopped: %s' % open(os.path.join(os.path.dirname(sock), 'log'), errors='replace').read()[-1200:])
            now = time.time() - start
            for mark in marks:
                if head >= mark and mark not in seen:
                    seen[mark] = now
            if head >= target:
                return now, seen
            time.sleep(0.05)
        raise Exception('head %s after %d s, not %d' % (head, limit, target))

    def sync(self):
        a = self.args
        if not self.running():
            raise SystemExit('the producer does not run')
        sync_tool = os.path.join(self.bin, 'psinode-rs-delta-sync')
        _, whole = self.scan(2, self.head() - 1, 0)
        chain = {'blocks': whole['blocks'], 'transactions': whole['transactions'], 'bank_transfers': whole['transfers'],
                 'block_bytes': whole['block_bytes'], 'proof_bytes': whole['proof_bytes'], 'through': whole['to']}
        # --from-dir: set and deltas are taken from a node started on that
        # directory (one that kept every block's delta: a producer that
        # prunes has only those after the attested set)
        source, source_pid = self.socket, None
        if a.from_dir:
            source_pid, _ = self.follower(a.from_dir, [])
            source = node_socket(a.from_dir)
            self.wait_head(source, source_pid, self.head() - 1, 900)
        for way in a.ways.split(','):
            directory = os.path.join(self.work, 'sync-' + way)
            subprocess.run(['rm', '-rf', directory])
            out = {'command': 'sync', 'way': way, 'chain': chain, 'load_before': load_average()}
            target = self.head()
            out['producer_head_at_start'] = target
            pid = None
            try:
                if way in ('set', 'deltas'):
                    argv = [sync_tool] + (['--block-deltas'] if way == 'deltas' else []) + [directory, source]
                    out['source'] = a.from_dir or 'the producer'
                    before = os.times()
                    t = time.time()
                    r = subprocess.run(argv, capture_output=True, text=True, timeout=a.limit)
                    out['seconds'] = time.time() - t
                    after = os.times()
                    out['cpu_seconds'] = (after.children_user - before.children_user) + (after.children_system - before.children_system)
                    out['exit'] = r.returncode
                    out['output'] = r.stdout.strip().splitlines()
                    out['notes'] = [line for line in r.stderr.strip().splitlines() if not line.startswith('at block')][-6:]
                    if r.returncode != 0:
                        raise Exception('psinode-rs-delta-sync: %s' % r.stderr[-600:])
                    fetched = 0
                    for line in out['output']:
                        m = re.match(r'Delta set at block (\d+) \S+ (\d+) deltas, (\d+) bytes', line)
                        if m:
                            out['set'] = {'checkpoint': int(m.group(1)), 'deltas': int(m.group(2)), 'bytes': int(m.group(3))}
                            fetched += int(m.group(3))
                        m = re.match(r'Applied (\d+) state deltas, (\d+) bytes', line)
                        if m:
                            out['block_deltas'] = {'deltas': int(m.group(1)), 'bytes': int(m.group(2))}
                            fetched += int(m.group(2))
                        m = re.match(r'Head: block (\d+)', line)
                        if m:
                            out['synced_to'] = int(m.group(1))
                    out['bytes_fetched'] = fetched
                    out['bytes_note'] = 'the canonical bytes of the deltas (headers and the framing of the stream not counted)'
                    # The node on that database, as a peer: it runs the blocks after
                    t = time.time()
                    pid, argv = self.follower(directory, [])
                    out['then_node_start_seconds'] = time.time() - t
                    took, _ = self.wait_head(node_socket(directory), pid, self.head() - 1, 600)
                    out['then_to_the_head_seconds'] = took
                    if a.follow:
                        # ... and follows: its head against the producer's, every second
                        behind = []
                        for _ in range(a.follow):
                            time.sleep(1)
                            behind.append(self.head() - admin_get(node_socket(directory), '/native/admin/rs/status', timeout=10)['head']['blockNum'])
                        out['following'] = {'seconds': a.follow, 'blocks_behind': {'max': max(behind), 'median': statistics.median(behind), 'last': behind[-1]}}
                elif way == 'join':
                    # The node's own option: an empty database, the id of
                    # the chain's first block and nothing else. It takes
                    # the set the producers attested and the block deltas
                    # after it from one node, then runs blocks.
                    nodes = self.nodes()
                    source = node_socket(nodes[a.source % len(nodes)][1])
                    extra = ['--delta-sync-from', source, '--trusted-genesis', self.genesis()]
                    t = time.time()
                    pid, argv = self.follower(directory, extra, limit=a.limit)
                    out['seconds'] = out['node_start_seconds'] = time.time() - t
                    out['seconds_note'] = 'from starting the node on an empty directory to its answering on its socket: the join is done before it listens'
                    out['source'] = nodes[a.source % len(nodes)][0]
                    out['argv'] = argv[1:]
                    text = open(os.path.join(directory, 'log'), errors='replace').read()
                    out['join_lines'] = [line[-420:] for line in text.splitlines() if 'Delta join' in line][-6:]
                    m = re.search(r'Delta join: at block (\d+) in ([0-9.]+) s(?:; the delta set at block (\d+) \((\d+) deltas, (\d+) bytes\))?; (\d+) block deltas, (\d+) bytes', text)
                    if m:
                        out['synced_to'] = int(m.group(1))
                        out['join_seconds_by_the_node'] = float(m.group(2))
                        if m.group(3):
                            out['set'] = {'checkpoint': int(m.group(3)), 'deltas': int(m.group(4)), 'bytes': int(m.group(5))}
                        out['block_deltas'] = {'deltas': int(m.group(6)), 'bytes': int(m.group(7))}
                        out['bytes_fetched'] = int(m.group(5) or 0) + int(m.group(7))
                    out['attested'] = 'ATTESTED' in text and 'UNATTESTED' not in text
                    out['cpu_seconds'] = sum(cpu_seconds(pid) or (0, 0))
                    took, _ = self.wait_head(node_socket(directory), pid, self.head() - 1, 900)
                    out['then_to_the_head_seconds'] = took
                    if a.follow:
                        behind = []
                        for _ in range(a.follow):
                            time.sleep(1)
                            behind.append(self.head() - admin_get(node_socket(directory), '/native/admin/rs/status', timeout=10)['head']['blockNum'])
                        out['following'] = {'seconds': a.follow, 'blocks_behind': {'max': max(behind), 'median': statistics.median(behind), 'last': behind[-1]}}
                else:
                    extra = ['--block-proofs', 'none'] if way == 'replay-noproofs' else []
                    t = time.time()
                    pid, argv = self.follower(directory, extra)
                    out['node_start_seconds'] = time.time() - t
                    marks = [m for m in (a.from_block - 1, a.to_block) if m and m > 0]
                    took, seen = self.wait_head(node_socket(directory), pid, target, a.limit, marks)
                    out['seconds'] = time.time() - t
                    out['cpu_seconds'] = sum(cpu_seconds(pid) or (0, 0))
                    out['seconds_note'] = 'from starting the node to its head being the producer\'s head as it was at the start'
                    if len(seen) == 2:
                        out['range'] = {'blocks': [a.from_block, a.to_block],
                                        'seconds': seen[a.to_block] - seen[a.from_block - 1]}
                    out['bytes_fetched'] = chain['block_bytes'] - (chain['proof_bytes'] if extra else 0)
                    out['bytes_note'] = 'the packed blocks up to block %d (%s; as the block log has them, before the compression of the peer connection)' % (
                        chain['through'], 'without their proofs: the sum of the proofs is subtracted' if extra else 'with proofs')
                    out['argv'] = argv[1:]
                out['transactions_per_second'] = chain['transactions'] / out['seconds']
                same, block = self.same_state(node_socket(directory))
                out['same_state_as_producer'] = same
                out['compared_at_block'] = block and int(block[:8], 16)
            except Exception as e:
                out['error'] = str(e)[-1500:]
            finally:
                if pid:
                    self.stop_pid(pid)
            out['database'] = du(os.path.join(directory, 'state'))
            out['load_end'] = load_average()
            self.result(out)
            if not a.keep:
                subprocess.run(['rm', '-rf', directory])
        if source_pid:
            self.stop_pid(source_pid)

    def offline(self):
        """psinode-rs-delta-bench on the stopped producer's directory: no
        network, one process."""
        a = self.args
        if self.running():
            raise SystemExit('stop the producer first (the tool reads its database)')
        tool = os.path.join(self.bin, 'psinode-rs-delta-bench')
        modes = {'replay': ['--mode', 'replay'], 'replay-noproofs': ['--mode', 'replay', '--without-proofs'],
                 'replay-run': ['--mode', 'replay-run'], 'replay-run-noproofs': ['--mode', 'replay-run', '--without-proofs'],
                 'deltas': ['--mode', 'deltas', '--batch', '64'], 'set': ['--mode', 'set', '--batch', '64']}
        for way in a.ways.split(','):
            work = os.path.join(self.work, 'offline-' + way)
            argv = [tool, '--source', self.dir, '--work', work, '--artifacts', os.path.join(a.cache, 'rs-artifacts')] + modes[way]
            if way == 'set' and self.state.get('merge'):
                f, l, r = self.state['merge'].split(',')
                argv += ['--fan-out', f, '--lowest-level', l, '--rate', r]
            if a.ranges:
                argv += ['--ranges', a.ranges]
            out = {'command': 'offline', 'way': way, 'argv': argv[1:], 'load_before': load_average()}
            t = time.time()
            r = subprocess.run(argv, capture_output=True, text=True, timeout=a.limit)
            out.update({'seconds_with_reading_the_chain': time.time() - t, 'exit': r.returncode,
                        'output': r.stdout.strip().splitlines(), 'stderr': r.stderr.strip().splitlines()[-5:],
                        'load_end': load_average()})
            self.result(out)
            subprocess.run(['rm', '-rf', work, work + '.merged'])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='share/psibase/packages and rust/release/psibase')
    parser.add_argument('--bin', required=True, help='the directory of psinode-rs and its tools')
    parser.add_argument('--bank', required=True, help='psibase-bank')
    parser.add_argument('--work', required=True)
    parser.add_argument('--cache', default='/tmp/psibase-tps-cache')
    parser.add_argument('--service-threads', type=int, default=4)
    sub = parser.add_subparsers(dest='command', required=True)
    p = sub.add_parser('start')
    p.add_argument('--merge', default='', help='F,L,R of the merge thread (PSINODE_RS_STATE_DELTA_MERGE); default: the node\'s')
    p.add_argument('--node-option', action='append', default=[], help='one more word of the node\'s command line (repeatable)')
    p.add_argument('--producers', type=int, default=1, help='a new chain: this many producers on this machine')
    p.add_argument('--consensus-log', action='store_true',
                   help='a new chain: the nodes also log the debug lines of the consensus channel (BFT: "Signed prepare", "Signed commit"), for the timeline of load --latency')
    p.add_argument('--followers', type=int, default=0, help='a new chain: this many nodes that produce nothing, peers of every producer (load --latency observes one)')
    p.add_argument('--consensus', default='bft', help='with more than one producer: bft or cft')
    p.add_argument('--defer-consensus', action='store_true',
                   help='with more than one producer: the first stays the only producer until the command consensus (the accounts are made by one producer\'s word: with seven, creating an account needs the keys of five)')
    p.add_argument('--congestion-pricing', action='store_true',
                   help='leave the billing service\'s thresholds as the dev chain has them (prices rise while blocks are full)')
    sub.add_parser('stop')
    p = sub.add_parser('setup')
    p.add_argument('--accounts', type=int, default=750000,
                   help='what the treasury of a dev chain\'s producer pays for: about 800,000 at the default fuel; asked for more, the accounts below the first failure are used')
    p.add_argument('--balance', type=int, default=500000000)
    p.add_argument('--fuel', type=int, default=20000, help='units of the billing token each account gets')
    p.add_argument('--hot-fuel', type=int, default=60000000000,
                   help='more fuel, shared out by how often an account sends under zipf (the treasury of a dev chain\'s producer holds about 1e11 units)')
    p.add_argument('--chunk', type=int, default=50)
    p.add_argument('--parallel', type=int, default=16)
    p = sub.add_parser('load')
    p.add_argument('--label', default='')
    p.add_argument('--clients', type=int, default=5)
    p.add_argument('--connections', type=int, default=0,
                   help='of each client. A connection carries one transfer a block (the push is answered when the transfer is in a block, and HTTP/1.1 has one request at a time): 0, the default, is 256 or, with --rate, enough for twice the rate if that is more')
    p.add_argument('--rate', type=float, default=0, help='offered transfers a second, all clients together; 0: closed loop')
    p.add_argument('--seconds', type=int, default=60)
    p.add_argument('--warmup', type=int, default=10)
    p.add_argument('--target', default='all', help='with several producers, the clients push to: all (in turn), leader, others (all but the leader), or names')
    p.add_argument('--outcomes', action='store_true', help='keep what every push was answered and compare it with the blocks, transfer by transfer')
    p.add_argument('--latency', action='store_true',
                   help='the time each transfer was signed goes into its memo, and observers on two nodes (one pushed to, one not) record when the block that holds it is received')
    p.add_argument('--observe', default='', help='--latency: the nodes to observe, by name (default: the first pushed to, and the first not pushed to)')
    p.add_argument('--observe-poll-us', type=int, default=2000, help='--latency: an observer asks its node for the next block this often')
    p.add_argument('--settle', type=int, default=3, help='seconds after the clients ended before the blocks are read')
    p.add_argument('--wait-for', default='block')
    p.add_argument('--dist', default='zipf')
    p.add_argument('--skew', type=float, default=0.861)
    p.add_argument('--seed', type=int, default=1)
    p.add_argument('--signers', type=int, default=2)
    p.add_argument('--expire-seconds', type=int, default=8,
                     help='seconds a transaction lives after the head block it was signed at: 1 to 8 (gofractally/psibase#2512)')
    p.add_argument('--sample', type=int, default=0, help='seconds of `sample` of the node inside the window')
    p.add_argument('--monitor', type=float, default=0, help='watch the head and the merge thread every this many seconds')
    sub.add_parser('sizes')
    p = sub.add_parser('attest', help='what every node logged as attested, compared; the lags')
    p.add_argument('--first', type=int, default=0, help='from this checkpoint on')
    p = sub.add_parser('consensus', help='make every node of the chain a producer (if start stopped before it did)')
    p.add_argument('--consensus', default='bft', help='bft or cft')
    p = sub.add_parser('sets', help='the delta sets of every producer, compared')
    p.add_argument('--also', action='append', default=[], help='one more node directory to compare (repeatable)')
    p = sub.add_parser('sync', help='a fresh node to the head of the running producer')
    p.add_argument('--ways', default='set,deltas,replay-noproofs,replay', help='also: join (the node\'s own --delta-sync-from with --trusted-genesis)')
    p.add_argument('--limit', type=int, default=7200)
    p.add_argument('--from-block', type=int, default=0, help='replay: also time the blocks from this one ...')
    p.add_argument('--to-block', type=int, default=0, help='... to this one')
    p.add_argument('--follow', type=int, default=0, help='set, deltas, join: then follow as a peer for this many seconds')
    p.add_argument('--source', type=int, default=1, help='join: the deltas are taken from this producer (0: the one that booted)')
    p.add_argument('--keep', action='store_true')
    p.add_argument('--from-dir', default='', help='set, deltas: from a node started on this directory instead of the producer')
    p = sub.add_parser('offline', help='psinode-rs-delta-bench on the stopped producer\'s directory')
    p.add_argument('--ways', default='set,deltas,replay-noproofs,replay')
    p.add_argument('--ranges', default='')
    p.add_argument('--limit', type=int, default=14400)
    args = parser.parse_args()
    chain = Chain(args)
    getattr(chain, args.command)()


if __name__ == '__main__':
    main()
