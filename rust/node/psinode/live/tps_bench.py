#!/usr/bin/env python3
"""Token transfers per second of one psibase node: the C++ `psinode` or the
Rust `psinode-rs`, as the single producer of a fresh dev chain.

    python3 rust/node/psinode/live/tps_bench.py --build <C++ build> \\
        --psinode-rs <psinode-rs> --load <psibase-load> --replay <psinode-replay> \\
        --work /tmp/psibase-tps-<name> run --impl cpp|rust [options]

What one `run` does (the same for both nodes; ../PERF.md has the numbers):

  1. starts the node in a new directory: the same config file, the same
     command line (`-p prod --p2p`, a unix socket and no TCP port,
     `--usage-metering off --ui-events off`, which the Rust node has not got),
     each with its own cache of compiled services, kept between runs;
  2. `psibase boot -p prod`: the dev chain (DevDefault), from the packages of
     the C++ build, so both run the same service wasm;
  3. creates --accounts accounts that sign with one secp256k1 key (auth-sig,
     verify-k1), gives each fuel from the producer's treasury (the dev chain
     bills resources), creates a token of the `tokens` service and gives each
     account a balance of it (each accepts the token and takes it at once);
  4. runs psibase-load: signed `tokens::transfer` of 1 unit around the ring of
     accounts, each transaction with a memo of its own, --connections
     transactions in flight, for --warmup + --seconds + 3 s;
  5. counts what the node put in blocks. The blocks are those the node logged
     as produced inside the measurement window; the number of transactions in
     each is read from the node's block log (`psibase create-snapshot
     --blocks` of the stopped node, read and executed by psinode-replay,
     which is also the Rust replay rate). CPU time of the node process (user
     + system, from ps) is read at both ends of the window;
  6. optionally (--followers) has a fresh C++ node and a fresh Rust node sync
     the chain from the producer, one after the other, and times how long
     each takes over the blocks of the load;
  7. optionally (--sample N) takes a `sample` profile of the node for N
     seconds inside the window.

Only the Python standard library. Every child runs under a time limit of its
own (`perl -e 'alarm N; exec @ARGV'`), and only the children this script
started are ever signalled.
"""

import argparse
import functools
import json
import os
import re
import signal
import socket
import statistics
import subprocess
import sys
import time
import http.client

# The token service whose transfers are measured
SERVICE = 'tokens'

# The bench times blocks by their "Produced block" lines. Those are debug
# lines (gofractally/psibase#2401), so the filter asks for the block channel
# beside what a node logs by default; the lines for each transaction and
# request stay out, as on a node with the default filter.
LOG_FILTER = 'Severity >= info or Channel = block'
LOG_FORMAT = '[{TimeStamp}] [{Severity}]{?: [{Channel}]}: {Message}{?: {TransactionId}}{?: {BlockId}}'
CONFIG = '''# psinode config
mount  = $PSIBASE_DATADIR/packages
http-timeout = 4
service-threads = %d
[logger.stderr]
type   = console
filter = %s
format = %s
'''

# A node that listens on a TCP address does not start without an admin
# passkey or a one-time password to enrol one (x-admin,
# gofractally/psibase#2395; an x-admin older than the rule ignores the
# variable). The bench's nodes listen on a loopback port for the load, so
# each gets this password. On such a node only the UNIX socket is an
# administrator by itself: the bench's own requests and the `psibase`
# command go over the node's socket, the load over the port.
ADMIN_ENROLL_VARIABLE = 'PSIBASE_ADMIN_ENROLL_PASSWORD'
ADMIN_ENROLL_PASSWORD = 'rust-node-scripts-one-time-password'

PRODUCED = re.compile(r'^\[(\S+?)Z?\] \[(?:debug|info)\][^\n]*?: Produced block[^0-9A-F\n]*([0-9A-F]{64})\s*$', re.M)
CHILD_LIMIT = 1500


def limited(argv, seconds=CHILD_LIMIT):
    return ['perl', '-e', 'alarm shift; exec @ARGV', str(seconds)] + list(argv)


def free_port():
    with socket.socket() as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]


def parse_time(text):
    whole, _, frac = text.partition('.')
    t = time.mktime(time.strptime(whole, '%Y-%m-%dT%H:%M:%S')) - time.timezone
    return t + (float('0.' + frac) if frac else 0.0)


def cpu_seconds(pid):
    """(user, system) CPU seconds of a process so far."""
    out = subprocess.run(['ps', '-o', 'utime=,stime=', '-p', str(pid)], capture_output=True, text=True).stdout.split()
    if len(out) != 2:
        return None

    def seconds(text):
        total = 0.0
        for part in text.replace('-', ':').split(':'):
            total = total * 60 + float(part)
        return total
    return seconds(out[0]), seconds(out[1])


class Node:
    def __init__(self, bench, kind, name, producer=True, peers=(), block_key=None):
        self.bench = bench
        self.kind = kind
        self.name = name
        self.dir = os.path.join(bench.work, name)
        os.makedirs(self.dir)
        self.socketpath = os.path.join(self.dir, 'socket')
        self.logpath = os.path.join(self.dir, 'log')
        # The node listens on its socket only: nothing is served over plain
        # HTTP on a port (rust/node/psinode/VAULT.md, section 8). The URL
        # names the host; every client goes to the socket.
        self.url = 'http://psibase.localhost/'
        with open(os.path.join(self.dir, 'config'), 'x') as f:
            f.write(CONFIG % (bench.args.service_threads, LOG_FILTER, LOG_FORMAT))
        exe = bench.psinode_rs if kind == 'rust' else os.path.join(bench.build, 'psinode')
        argv = [exe, self.dir, '-l', self.socketpath]
        if kind == 'rust':
            argv.append('--insecure-test-mode')
        if producer:
            argv += ['-p', 'prod']
        if block_key:
            # The key the producer signs blocks and state checkpoints with
            with open(block_key) as f:
                argv += ['--key', f.read().strip()]
        argv += ['--host', 'psibase.localhost', '--p2p', '--usage-metering', 'off', '--ui-events', 'off']
        for peer in peers:
            argv += ['--peer', peer]
        env = dict(os.environ)
        env.setdefault(ADMIN_ENROLL_VARIABLE, ADMIN_ENROLL_PASSWORD)
        if kind == 'rust':
            argv += ['--artifacts', os.path.join(bench.cache, 'rs-artifacts')]
            # More options of psinode-rs (the thread options of plan T32)
            argv += os.environ.get('PSINODE_RS_EXTRA', '').split()
            env['PSINODE_RS_PREFIX'] = bench.build
        else:
            env['PSIBASE_NATIVE_AOT_CACHE'] = os.path.join(bench.cache, 'cpp-aot')
        self.argv = argv
        with open(self.logpath, 'a') as log:
            self.child = subprocess.Popen(limited(argv), stdout=subprocess.DEVNULL, stderr=log, env=env)
        bench.children.append(self.child)
        self.pid = self.child.pid
        deadline = time.time() + 120
        while time.time() < deadline:
            if self.child.poll() is not None:
                raise Exception('%s exited with %s: %s' % (name, self.child.returncode, self.log()[-600:]))
            try:
                self.request('GET', '/', service='x-admin', timeout=2)
                return
            except Exception:
                time.sleep(0.2)
        raise Exception('%s did not start' % name)

    def log(self):
        with open(self.logpath, errors='replace') as f:
            return f.read()

    def request(self, method, path, service=None, body=None, content_type=None, timeout=10):
        host = ('%s.' % service if service else '') + 'psibase.localhost'
        # Over the node's UNIX socket: the administrator on a node with an
        # admin passkey rule, where a loopback address is not.
        connection = http.client.HTTPConnection('localhost', timeout=timeout)
        connection.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        connection.sock.settimeout(timeout)
        try:
            connection.sock.connect(self.socketpath)
            headers = {'Host': host, 'Connection': 'close'}
            if content_type:
                headers['Content-Type'] = content_type
            connection.request(method, path, body=body, headers=headers)
            reply = connection.getresponse()
            data = reply.read()
        finally:
            connection.close()
        if reply.status >= 400:
            raise Exception('%s %s%s: %d %s' % (method, host, path, reply.status, data[:200]))
        return data

    def graphql(self, service, query, timeout=10):
        result = json.loads(self.request('POST', '/graphql', service=service, body=query.encode(),
                                         content_type='application/graphql', timeout=timeout))
        if result.get('errors'):
            raise Exception(str(result['errors'])[:300])
        return result['data']

    def head(self):
        try:
            edges = self.graphql('explorer', '{ blocks(last:1) { edges { node { header { blockNum time } } } } }',
                                 timeout=5)['blocks']['edges']
            return edges[0]['node']['header']['blockNum'] if edges else None
        except Exception:
            return None

    def psibase(self, args, timeout=300, check=True):
        if '-a' in args:
            # To the node's socket, whatever the URL (booting is the
            # administrator's)
            args = args + ['--proxy', 'unix:' + self.socketpath]
        r = subprocess.run(limited([self.bench.psibase] + args, timeout), capture_output=True, text=True)
        if check and r.returncode != 0:
            raise Exception('psibase %s: exit %d: %s' % (' '.join(args[:3]), r.returncode, (r.stdout + r.stderr)[-800:]))
        return r

    def push(self, actions, sign=None, name='actions'):
        path = os.path.join(self.dir, name + '.json')
        with open(path, 'w') as f:
            json.dump(actions, f)
        return self.psibase(['push', '-a', self.url] + (['-s', sign] if sign else []) + [path], timeout=120)

    def produced(self):
        """[(log time, block number)] of every "Produced block" line."""
        return [(parse_time(m.group(1)), int(m.group(2)[:8], 16)) for m in PRODUCED.finditer(self.log())]

    def stop(self):
        if self.child.poll() is None:
            if self.kind == 'cpp':
                # What the C++ test harness does; a C++ node that is killed
                # leaves a database that must be recovered.
                try:
                    self.request('POST', '/shutdown', service='x-admin', body=b'{"force":false}',
                                 content_type='application/json', timeout=10)
                except Exception:
                    pass
            else:
                self.child.send_signal(signal.SIGTERM)
            try:
                self.child.wait(timeout=60)
            except subprocess.TimeoutExpired:
                self.child.terminate()
                try:
                    self.child.wait(timeout=20)
                except subprocess.TimeoutExpired:
                    self.child.kill()
                    self.child.wait()
        return self.child.returncode


class Bench:
    def __init__(self, args):
        self.args = args
        self.build = os.path.abspath(args.build)
        self.psibase = os.path.join(self.build, 'rust', 'release', 'psibase')
        self.psinode_rs = os.path.abspath(args.psinode_rs)
        self.load_tool = os.path.abspath(args.load)
        self.replay_tool = os.path.abspath(args.replay) if args.replay else None
        self.work = os.path.abspath(args.work)
        self.cache = os.path.abspath(args.cache)
        os.makedirs(self.work, exist_ok=True)
        os.makedirs(self.cache, exist_ok=True)
        self.children = []
        self.notes = []

    def note(self, text):
        self.notes.append(text)
        print('# ' + text, file=sys.stderr, flush=True)

    def cleanup(self):
        for child in self.children:
            if child.poll() is None:
                child.terminate()
        for child in self.children:
            if child.poll() is None:
                try:
                    child.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()

    # ---- the chain ----------------------------------------------------------

    def boot(self, node):
        t = time.time()
        node.psibase(['boot', '-a', node.url, '-p', 'prod', '--block-key', node.block_key], timeout=900)
        # `psibase boot` returns when the node has taken the boot
        # transactions; a C++ node is still applying them then.
        count, since = -1, time.time()
        deadline = time.time() + 300
        while time.time() < deadline:
            try:
                n = len(node.graphql('packages', '{ installed(first: 200) { edges { node { name } } } }')['installed']['edges'])
            except Exception:
                n = 0
            if n != count:
                count, since = n, time.time()
            elif n > 0 and time.time() - since > 4:
                break
            time.sleep(1)
        self.note('%s: booted, %d packages, %.0f s' % (node.name, count, time.time() - t))
        return count, time.time() - t

    def accounts(self, node):
        """Accounts tps1..N with one key, fuel, and a balance of a new token
        of the token service. Returns (names, token id, PEM key file)."""
        a = self.args
        wif = os.path.join(node.dir, 'key.wif')
        pem = os.path.join(node.dir, 'key.pem')
        r = subprocess.run(limited([self.psibase, 'key', 'generate'], 30), capture_output=True, text=True, check=True)
        with open(wif, 'w') as f:
            f.write(r.stdout.split()[0] + '\n')
        r = subprocess.run(limited([self.psibase, 'key', 'show', '--private', '--pem', wif], 30),
                           capture_output=True, text=True, check=True)
        with open(pem, 'w') as f:
            f.write(r.stdout)
        os.chmod(wif, 0o600)
        os.chmod(pem, 0o600)
        names = ['tps%s' % ''.join('abcdefghijklmnopqrstuvwxyz'[int(d)] for d in '%02d' % i) for i in range(a.accounts)]
        for name in names:
            for attempt in range(8):
                # With a block signing key on the chain, what the producers
                # authorize (here: approving the account's name) is signed
                # with it.
                r = node.psibase(['create', '-a', node.url, '-s', node.block_key, '-k', wif, name], timeout=120, check=False)
                if r.returncode == 0:
                    break
                time.sleep(2)
            else:
                raise Exception('create %s: %s' % (name, (r.stdout + r.stderr)[-500:]))

        def address(trustee, beneficiary, kind):
            return {'trustee': trustee, 'beneficiary': beneficiary, 'kind': kind, 'tag': '0'}
        # Fuel: a tokens transfer of the billing token (psi, token 1 of
        # tokens on a booted chain) to vserver.<account>.31 (the billing service's fuel kind).
        fuel = int(a.fuel * 10000)
        node.push([{'sender': 'prod', 'service': SERVICE, 'method': 'transfer',
                    'data': {'token_id': 1, 'from': address('prod', 'prod', 0), 'to': address('vserver', name, 31),
                             'amount': {'value': fuel}, 'memo': 'fuel', 'data': '', 'flags': 0, 'terms': 0}}
                   for name in names + ['transact']], name='fuel')
        first = names[0]
        node.push([{'sender': first, 'service': SERVICE, 'method': 'create',
                    'data': {'precision': 4, 'max_issued': {'value': 10 ** 15}}}], sign=wif, name='create')
        # The new token is the last one whose issuer is the first account.
        token = None
        for tid in range(1, 1000):
            try:
                t = node.graphql(SERVICE, '{ token(tokenId: %d) { id issuer } }' % tid)['token']
            except Exception:
                break
            if t is None:
                break
            if t['issuer'] == first:
                token = t
        if token is None:
            raise Exception('no token of the token service after create')
        share = 10 ** 12
        # The issuer accepted its token by creating it; it takes what the
        # ring sends it at once, like the others.
        node.push([{'sender': first, 'service': SERVICE, 'method': 'mint',
                    'data': {'token_id': token['id'], 'amount': {'value': share * len(names)}, 'memo': 'm'}},
                   {'sender': first, 'service': SERVICE, 'method': 'setState',
                    'data': {'token_id': token['id'], 'state': 1}}],
                  sign=wif, name='mint')
        actions = []
        for name in names[1:]:
            actions.append({'sender': name, 'service': SERVICE, 'method': 'accept', 'data': {'token_id': token['id']}})
            actions.append({'sender': name, 'service': SERVICE, 'method': 'setState',
                            'data': {'token_id': token['id'], 'state': 1}})
            actions.append({'sender': first, 'service': SERVICE, 'method': 'transfer',
                            'data': {'token_id': token['id'], 'from': address(first, first, 0), 'to': address(name, name, 0),
                                     'amount': {'value': share}, 'memo': 'm', 'data': '', 'flags': 0, 'terms': 0}})
        for i in range(0, len(actions), 15):
            node.push(actions[i:i + 15], sign=wif, name='fund%d' % i)
        self.note('%s: %d accounts, token %d of `%s`' % (node.name, len(names), token['id'], SERVICE))
        return names, token['id'], pem

    # ---- the load -----------------------------------------------------------

    def load_argv(self, node, extra):
        return [self.load_tool, '-a', node.url, '--unix', node.socketpath] + extra

    def run_load(self, node, extra, seconds):
        """Runs psibase-load; returns (its JSON, its CPU seconds user+system, wall)."""
        before = os.times()
        t = time.time()
        r = subprocess.run(limited(self.load_argv(node, extra), int(seconds) + 120), capture_output=True, text=True,
                           preexec_fn=raise_files)
        after = os.times()
        if r.returncode != 0 or not r.stdout.strip():
            raise Exception('psibase-load: exit %d: %s' % (r.returncode, r.stderr[-600:]))
        cpu = (after.children_user - before.children_user) + (after.children_system - before.children_system)
        return json.loads(r.stdout.strip().splitlines()[-1]), cpu, time.time() - t

    def setup(self, tag):
        """A producer with a booted chain and funded accounts: (node, the
        arguments of psibase-load for transfers between them)."""
        a = self.args
        block_key = os.path.join(self.work, '%s-block.wif' % tag)
        r = subprocess.run(limited([self.psibase, 'key', 'generate'], 30), capture_output=True, text=True, check=True)
        with open(os.open(block_key, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
            f.write(r.stdout.split()[0] + '\n')
        node = Node(self, a.impl, tag, block_key=block_key)
        node.block_key = block_key
        node.shown_argv = [x if not (i and node.argv[i - 1] == '--key') else '<block key>' for i, x in enumerate(node.argv)]
        node.packages, node.boot_seconds = self.boot(node)
        names, token, pem = self.accounts(node)
        push = ['--mode', 'push', '--sign', pem, '--token-id', str(token), '--ring',
                '--signers', str(a.signers), '--queue', str(a.queue), '--expire-seconds', str(a.expire_seconds)]
        for name in names:
            push += ['--from', name]
        return node, push

    def measure(self, node, push, connections, tag, sample=0):
        """One load: --warmup + --seconds + 3 s of pushes over `connections`
        connections. What the client saw, the node's CPU time inside the
        window, and the blocks the node logged as produced in it."""
        a = self.args
        result = {'connections': connections, 'seconds': a.seconds, 'warmup': a.warmup, 'load_before': os.getloadavg()}
        total = a.warmup + a.seconds + 3
        argv = self.load_argv(node, push + ['-c', str(connections), '--duration', str(total)])
        start = time.time()
        os_before = os.times()
        with open(os.path.join(node.dir, 'load.err'), 'w') as err:
            load = subprocess.Popen(limited(argv, int(total) + 180), stdout=subprocess.PIPE, stderr=err, text=True,
                                    preexec_fn=raise_files)
        self.children.append(load)
        window = (start + a.warmup + 1.0, start + a.warmup + 1.0 + a.seconds)
        time.sleep(max(0, window[0] - time.time()))
        cpu0, wall0 = cpu_seconds(node.pid), time.time()
        result['load_start'] = os.getloadavg()
        sampler = None
        if sample:
            time.sleep(min(10, a.seconds / 4))
            sample_path = os.path.join(self.work, '%s.sample.txt' % tag)
            sampler = subprocess.Popen(limited(['sample', str(node.pid), str(sample), '-file', sample_path], sample + 120),
                                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            self.children.append(sampler)
            result['sample'] = sample_path
        time.sleep(max(0, window[1] - time.time()))
        cpu1, wall1 = cpu_seconds(node.pid), time.time()
        out, _ = load.communicate(timeout=total + 200)
        os_after = os.times()
        if sampler:
            sampler.wait(timeout=120)
        if load.returncode != 0 or not out.strip():
            raise Exception('psibase-load: exit %s: %s' % (load.returncode, open(os.path.join(node.dir, 'load.err')).read()[-600:]))
        client = json.loads(out.strip().splitlines()[-1])
        client_cpu = (os_after.children_user - os_before.children_user) + (os_after.children_system - os_before.children_system)
        result['load_end'] = os.getloadavg()
        series = client['sustained']['accepted_per_second_series']
        in_window = series[a.warmup + 1:a.warmup + 1 + a.seconds]
        result['client'] = {
            'accepted': client['accepted'], 'failed': client['failed'], 'failures': client['failures'],
            'sent': client['sustained']['sent'], 'prepared': client['sustained']['prepared'],
            'seconds': client['seconds'], 'latency_ms': client['latency_ms'],
            'queue_wait_fraction': client['sustained']['queue_wait_fraction'],
            'replies_per_second_in_window': sum(in_window) / max(1, len(in_window)),
            'cpu_seconds': client_cpu, 'cpu_cores_used': client_cpu / client['seconds'],
        }
        user, system = cpu1[0] - cpu0[0], cpu1[1] - cpu0[1]
        result['node_cpu'] = {'user': user, 'system': system, 'wall': wall1 - wall0,
                              'cores_used': (user + system) / (wall1 - wall0)}
        time.sleep(3)
        produced = node.produced()
        result['start'], result['window'] = start, window
        result['load_blocks'] = [n for (t, n) in produced if start <= t]
        intervals = [b - a_ for (a_, _), (b, _) in zip(produced, produced[1:]) if window[0] < b <= window[1]]
        if intervals:
            result['block_interval_seconds'] = {'min': min(intervals), 'median': statistics.median(intervals),
                                                'max': max(intervals), 'mean': statistics.mean(intervals),
                                                'blocks': len(intervals)}
        return result

    def included(self, node, result, counts):
        """What the blocks produced inside the window hold, given
        {block number: transactions} read from the blocks."""
        produced = node.produced()
        window = result['window']
        # Every block holds one transaction that is not a transfer (an idle
        # block is logged with "1 transactions"); it is not counted. The
        # check: over all blocks of the load, what is left equals the
        # replies the client counted (`transfers_in_all_load_blocks`).
        counts = {n: max(0, c - 1) for n, c in counts.items()}
        in_blocks = [(t, n, counts[n]) for (t, n) in produced if window[0] < t <= window[1] and n in counts]
        missing = [n for (t, n) in produced if window[0] < t <= window[1] and n not in counts]
        if not in_blocks:
            return None
        previous = max(t for (t, n) in produced if t <= window[0])
        transfers = sum(c for (_, _, c) in in_blocks)
        span = in_blocks[-1][0] - previous
        per_block = [c for (_, _, c) in in_blocks]
        cpu = result['node_cpu']
        scale = span / cpu['wall']
        return {
            'transfers': transfers, 'blocks': len(in_blocks), 'blocks_not_counted': len(missing), 'span_seconds': span,
            'per_second': transfers / span,
            'per_block': {'min': min(per_block), 'median': statistics.median(per_block), 'max': max(per_block)},
            'node_cpu_ms_per_transfer': 1000 * (cpu['user'] + cpu['system']) * scale / max(1, transfers),
            'node_cpu_user_ms_per_transfer': 1000 * cpu['user'] * scale / max(1, transfers),
            'node_cpu_system_ms_per_transfer': 1000 * cpu['system'] * scale / max(1, transfers),
            'transfers_in_all_load_blocks': sum(counts.get(n, 0) for n in result['load_blocks']),
            'client_accepted': result['client']['accepted'],
        }

    def log_summary(self, node):
        log = node.log()
        # (The first four are debug lines since gofractally/psibase#2401:
        # with LOG_FILTER they count 0 unless a 5xx was answered.)
        return {
            'transaction_succeeded_lines': len(re.findall(r'Transaction succeeded', log)),
            'transaction_failed_lines': len(re.findall(r'Transaction failed', log)),
            'serve_succeeded_lines': len(re.findall(r'x-http::serve succeeded', log)),
            'handled_http_request_lines': len(re.findall(r'Handled HTTP request', log)),
            'lines': log.count('\n'),
            'warnings': len(re.findall(r'\] \[warning\]', log)),
            'errors': len(re.findall(r'\] \[(?:error|critical)\]', log)),
        }

    def run(self):
        a = self.args
        tag = '%s-%s' % (a.impl, a.label) if a.label else a.impl
        node, push = self.setup(tag)
        result = {'impl': a.impl, 'label': a.label, 'accounts': a.accounts, 'argv': node.shown_argv,
                  'packages': node.packages, 'boot_seconds': node.boot_seconds}
        result.update(self.measure(node, push, a.connections, tag, a.sample))

        # HTTP alone: a cheap query, as fast as the node answers
        if a.gets:
            get, get_cpu, _ = self.run_load(node, ['--mode', 'get', '-n', str(a.gets), '-c', '64'], 60)
            result['get'] = {'requests_per_second': get['accepted_per_second'], 'failed': get['failed'],
                             'latency_ms': get['latency_ms'], 'client_cpu_cores_used': get_cpu / max(get['seconds'], 1e-9)}
            self.note('%s: GET /common/tapos/head: %.0f/s' % (tag, get['accepted_per_second']))

        first, last = result['load_blocks'][0], result['load_blocks'][-1]
        counts = {}
        result['followers'] = {}
        for kind in [k for k in a.followers.split(',') if k]:
            report, seen = self.follow(node, kind, tag, first, last)
            result['followers'][kind] = report
            if counts and any(counts.get(n) != c for n, c in seen.items() if n in counts):
                self.note('the followers disagree about the transactions in a block')
            counts.update(seen)

        result['log'] = self.log_summary(node)
        if a.snapshot_replay:
            # A snapshot file is of a state the producers signed; they sign
            # one when the chain asks for checkpoints. Asked for only now,
            # after everything that is measured.
            try:
                node.push([{'sender': 'transact', 'service': 'transact', 'method': 'setSnapTime', 'data': {'seconds': 1}}],
                          sign=node.block_key, name='snap')
                time.sleep(5)
            except Exception as e:
                self.note('setSnapTime: %s' % str(e)[-300:])
        result['stop_status'] = node.stop()
        if a.snapshot_replay:
            snapshot = os.path.join(self.work, '%s.snapshot' % tag)
            r = node.psibase(['create-snapshot', '--blocks', node.dir, snapshot], timeout=300, check=False)
            if r.returncode != 0 or not os.path.exists(snapshot):
                self.note('create-snapshot failed: %s' % (r.stdout + r.stderr)[-300:])
            else:
                replay_counts, result['replay'] = self.replay(snapshot, tag, first, last)
                if counts and any(counts.get(n) != c for n, c in replay_counts.items() if n in counts):
                    self.note('psinode-replay and the followers disagree about the transactions in a block')
                counts.update(replay_counts)
                if not a.keep:
                    os.remove(snapshot)
        if counts:
            result['included'] = self.included(node, result, counts)
        del result['load_blocks']
        result['load_blocks'] = [first, last]
        with open(os.path.join(self.work, '%s.json' % tag), 'w') as f:
            json.dump(result, f, indent=1)
        print(json.dumps(result), flush=True)
        if not a.keep:
            subprocess.run(['rm', '-rf', node.dir, node.block_key])
        return result

    def sweep(self):
        """Several short loads on one chain, one per number of connections:
        where the node stops including more."""
        a = self.args
        tag = '%s-sweep%s' % (a.impl, a.label)
        node, push = self.setup(tag)
        rows = []
        for connections in [int(c) for c in a.connections_list.split(',')]:
            r = self.measure(node, push, connections, tag)
            row = {'impl': a.impl, 'connections': connections,
                   'replies_per_second': r['client']['replies_per_second_in_window'],
                   'failed': r['client']['failed'], 'failures': r['client']['failures'],
                   'latency_p50_ms': r['client']['latency_ms']['p50'],
                   'node_cores_used': r['node_cpu']['cores_used'], 'client_cores_used': r['client']['cpu_cores_used'],
                   'queue_wait_fraction': r['client']['queue_wait_fraction'],
                   'block_interval_seconds': r.get('block_interval_seconds'), 'load': r['load_start'][0]}
            rows.append(row)
            print(json.dumps(row), flush=True)
            time.sleep(a.pause)
        node.stop()
        with open(os.path.join(self.work, '%s.json' % tag), 'w') as f:
            json.dump(rows, f, indent=1)
        if not a.keep:
            subprocess.run(['rm', '-rf', node.dir, node.block_key])

    # ---- replay -------------------------------------------------------------

    def replay(self, snapshot, tag, first, last):
        """psinode-replay over the block log: {block: transactions}, and how
        long the Rust engine took over the blocks of the load."""
        database = os.path.join(self.work, '%s-replay-db' % tag)
        argv = [self.replay_tool, '--database', database, '--artifacts', os.path.join(self.cache, 'rs-artifacts'), snapshot]
        t = time.time()
        child = subprocess.Popen(limited(argv, 1200), stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.children.append(child)
        counts, ms, cpu_at = {}, {}, {}
        # A line per block as it is executed
        for line in child.stderr:
            m = re.match(r'block (\d+): (\d+) transactions, (\d+) ms', line)
            if m:
                n = int(m.group(1))
                counts[n], ms[n] = int(m.group(2)), int(m.group(3))
                if n in (first - 1, last):
                    cpu_at[n] = (cpu_seconds(child.pid), time.time())
        out = child.stdout.read()
        child.wait()
        subprocess.run(['rm', '-rf', database])
        report = {'exit': child.returncode, 'seconds_total': time.time() - t, 'last_lines': out.strip().splitlines()[-4:]}
        if first - 1 in cpu_at and last in cpu_at:
            (c0, w0), (c1, w1) = cpu_at[first - 1], cpu_at[last]
            transfers = sum(max(0, counts.get(n, 0) - 1) for n in range(first, last + 1))
            report.update({'transfers': transfers, 'wall_seconds': w1 - w0,
                           'cpu_seconds': (c1[0] + c1[1]) - (c0[0] + c0[1]) if c0 and c1 else None,
                           'transfers_per_second': transfers / max(w1 - w0, 1e-9),
                           'block_ms_sum': sum(ms.get(n, 0) for n in range(first, last + 1))})
            self.note('%s: psinode-replay: %d transfers in %.1f s: %.0f/s' % (tag, transfers, w1 - w0, report['transfers_per_second']))
        return counts, report

    def follow(self, producer, kind, tag, first, last):
        """A fresh node of `kind` syncs the chain from the producer. Read
        from its log: the transactions in each block (`Validated block: N
        transactions`), and the time from accepting block first-1 to
        accepting block `last`, the blocks of the load. Returns (report,
        {block: transactions})."""
        node = Node(self, kind, '%s-f-%s' % (tag, kind), producer=False, peers=[producer.socketpath])
        t = time.time()
        accepted = re.compile(r'^\[(\S+?)Z?\] \[info\][^\n]*?: Accepted block ([0-9A-F]{8})[0-9A-F]{56}\s*$', re.M)
        validated = re.compile(r'^\[(\S+?)Z?\] \[info\][^\n]*?: Validated block: (\d+) transactions, ([^\n]*?) ([0-9A-F]{8})[0-9A-F]{56}\s*$', re.M)
        at_first = at_last = None
        deadline = time.time() + self.args.follow_limit
        head = 0
        try:
            while time.time() < deadline:
                if node.child.poll() is not None:
                    raise Exception('follower exited with %s' % node.child.returncode)
                cpu = cpu_seconds(node.pid)
                size = os.path.getsize(node.logpath)
                with open(node.logpath, errors='replace') as f:
                    f.seek(max(0, size - 4000))
                    for m in accepted.finditer(f.read()):
                        head = max(head, int(m.group(2), 16))
                if at_first is None and head >= first - 1:
                    at_first = cpu
                if head >= last:
                    at_last = cpu
                    break
                time.sleep(0.1)
        finally:
            status = node.stop()
            log = node.log()
            if not self.args.keep:
                subprocess.run(['rm', '-rf', node.dir])
        times = {int(m.group(2), 16): parse_time(m.group(1)) for m in accepted.finditer(log)}
        counts, cost = {}, {}
        for m in validated.finditer(log):
            n = int(m.group(4), 16)
            counts[n] = int(m.group(2))
            cost[n] = m.group(3)
        report = {'head': head, 'stop_status': status, 'seconds_to_first': times.get(first - 1) and times[first - 1] - t,
                  'warnings': len(re.findall(r'\] \[warning\]', log)), 'errors': len(re.findall(r'\] \[(?:error|critical)\]', log))}
        if first - 1 in times and last in times:
            transfers = sum(max(0, counts.get(n, 0) - 1) for n in range(first, last + 1))
            wall = times[last] - times[first - 1]
            report.update({'transfers': transfers, 'blocks': last - first + 1, 'wall_seconds': wall,
                           'transfers_per_second': transfers / max(wall, 1e-9)})
            if at_first and at_last:
                # CPU read when the log was looked at, every 0.1 s: a little
                # more than the blocks of the load
                report['cpu_seconds'] = (at_last[0] + at_last[1]) - (at_first[0] + at_first[1])
                report['cpu_ms_per_transfer'] = 1000 * report['cpu_seconds'] / max(1, transfers)
            # The node's own account of each block, summed
            sums = {}
            for n in range(first, last + 1):
                text = cost.get(n, '')
                parts = re.findall(r'(?:(block signature|transaction signatures|execution|commit) )?([0-9.]+) ms', text)
                for name, value in parts:
                    sums[name or 'total'] = sums.get(name or 'total', 0.0) + float(value)
            report['validated_ms'] = sums
            busy = sum(sums.values())
            if busy:
                report['transfers_per_second_of_validation'] = transfers / (busy / 1000)
            self.note('%s follower of %s: %d transfers in %.2f s: %.0f/s (validation alone: %.0f/s)'
                      % (kind, tag, transfers, wall, report['transfers_per_second'],
                         report.get('transfers_per_second_of_validation', 0)))
        else:
            self.note('%s follower of %s: did not reach block %d in %d s (head %s)' % (kind, tag, last, self.args.follow_limit, head))
        return report, counts


def raise_files():
    import resource
    soft, hard = resource.getrlimit(resource.RLIMIT_NOFILE)
    want = 65536 if hard == resource.RLIM_INFINITY else min(65536, hard)
    if soft < want:
        resource.setrlimit(resource.RLIMIT_NOFILE, (want, hard))


# ---- profiles ----------------------------------------------------------------

def demangle(symbol):
    """A readable form of a Rust v0 symbol: its path, without hashes and
    generic arguments. Other symbols are returned as they are."""
    if not symbol.startswith('_R'):
        return symbol
    text = re.sub(r'Cs[0-9a-zA-Z]+_', 'C', symbol)
    parts, i = [], 2
    while i < len(text):
        m = re.compile(r'(\d+)').match(text, i)
        if m and m.end() < len(text) and (text[m.end()].isalpha() or text[m.end()] == '_'):
            n = int(m.group(1))
            name = text[m.end():m.end() + n]
            if len(name) == n and re.match(r'^\w+$', name):
                parts.append(name)
                i = m.end() + n
                continue
        i += 1
    return '::'.join(parts[:8]) if parts else symbol


@functools.lru_cache(maxsize=None)
def function_name(symbol):
    """The function a frame is in, without its parameter types: classes are
    told by names, and a C++ signature names the types of everything."""
    return demangle(symbol) if symbol.startswith('_R') else symbol.split('(')[0]


# What a sample is charged to: the nearest frame, from the leaf up, whose
# function name matches one of these; and if none does, what the leaf is.
# (Both nodes run the same wasmtime, so the same names appear in both.)
STRUCTURAL = [
    ('instance creation: pool slot mprotect, data segments copied in (Instance::new_started)',
     r'new_started|pzwt_instantiate|vm::cow::\S*instantiate|pooling::\S*allocate_|ExecutionContextImpl::init$'),
    ('instance end: pool slot reset by mmap of fresh anonymous memory, store dropped',
     r'reset_with_anon_memory|clear_and_remain_ready|pooling::\S*deallocate|decommit|pzwt_store_delete|pzwt_instance_delete|'
     r'store::Store::\S*Drop::drop|~ExecutionContextImpl|drop_in_place::\S*execution_context'),
    ('signature verification in native code', r'k256::|secp256k1|p256::|ecdsa::|Botan::|psinode_prover|prover::\S*prove|Prover::prove|verifySignature'),
    ('sha256 / merkle / state checksum', r'sha2::|[Ss]ha256|SHA256|[Mm]erkle|state_checksum|StateChecksum'),
    ('database (psitri): reads, writes, commit, compactor',
     r'sal_art_ref|sal::|psitri|radix_|Database(Impl)?::|storage::|psinode_storage|shared_database|bucket_set|compactor|write_session|read_session'),
    ('http, json and sockets',
     r'beast::http|basic_parser|simdjson|rapidjson|serde_json|httparse|hyper::|__sendmsg|__recvfrom|__sendto|__write_nocancel|__read_nocancel|'
     r'writev|from_json|to_json|psinode_http::server|http_session_base::(on_write|do_read|send)|kevent'),
    ('logging', r'boost::log|loggers::|logging::emit_record|psinode_config::\S*log|log::__private_api'),
    ('transaction traces freed or copied', r'~(Action|Transaction|Inner)Trace|drop_(in_place|glue)::psibase::trace|trace::\S*clone'),
]
LEAF = [
    ('wasm code of the services (cranelift output)', r'^\?\?\?|unknown binary'),
    ('malloc / free', r'malloc|free|xzm|operator new|operator delete|__rdl_|realloc|szone|nanov2|mfm_'),
    ('memmove / memset / memcmp elsewhere', r'memmove|memcpy|memset|memcmp|bzero'),
    ('mmap / mprotect / madvise elsewhere', r'__mmap|__mprotect|__madvise|__munmap|mach_vm'),
    ('wasmtime runtime (calls, trampolines, lookups)', r'wasmtime|pzwt_|psm|cranelift|psinode_vm|psizam'),
    ('clock', r'clock_gettime|mach_absolute_time|mach_continuous|gettimeofday|steady_clock'),
    ('locks and wakeups', r'pthread_mutex|__psynch_mutexdrop|os_unfair|_pthread_|once_region|__ulock_wake|__psynch_cvsignal|__psynch_cvbroad|\bwrite$'),
]
WAITING = re.compile(r'__psynch_cvwait|__semwait_signal|__ulock_wait|\bkevent\b|kevent64|mach_msg2_trap|__psynch_mutexwait|__select|'
                     r'__workq_kernreturn|__sigsuspend|__accept|semaphore_wait_trap|__psynch_rw_|swtch_pri|\bpoll$|__sigwait')


def read_sample(path):
    """The threads of a macOS `sample` report: [{name, total, frames}], a
    frame being (own samples, symbol, [ancestor symbols, root first])."""
    with open(path, errors='replace') as f:
        lines = f.read().split('\n')
    try:
        begin = next(i for i, l in enumerate(lines) if l.startswith('Call graph:'))
        end = next(i for i, l in enumerate(lines) if l.startswith('Total number in stack'))
    except StopIteration:
        raise SystemExit('not a sample report: ' + path)
    row = re.compile(r'^([ +!:|]*)(\d+) (.*)$')
    threads, current, stack = [], None, []
    for line in lines[begin + 1:end]:
        m = row.match(line)
        if not m:
            continue
        depth, count, rest = len(m.group(1)), int(m.group(2)), m.group(3)
        if rest.startswith('Thread_'):
            current = {'name': rest.split('  (')[0][:60], 'total': count, 'frames': []}
            threads.append(current)
            stack = []
            continue
        while stack and stack[-1][0] >= depth:
            stack.pop()
        symbol = rest.split('  (in ')[0] if not rest.startswith('???') else '??? (unknown binary)'
        frame = [count, symbol, [f[1] for (_, f) in stack], 0]   # [3]: the children's samples
        if stack:
            stack[-1][1][3] += count
        stack.append((depth, frame))
        current['frames'].append(frame)
    for thread in threads:
        thread['frames'] = [(f[0] - f[3], f[1], f[2]) for f in thread['frames'] if f[0] - f[3] > 0]
    return threads


def classify(symbol, ancestors):
    for frame in [symbol] + ancestors[::-1]:
        name = function_name(frame)
        for label, pattern in STRUCTURAL:
            if re.search(pattern, name):
                return label
    name = function_name(symbol)
    for label, pattern in LEAF:
        if re.search(pattern, name):
            return label
    return 'other native code of the node'


def profile_command(args):
    patterns = []
    for item in args.pattern:
        label, _, pattern = item.partition('=')
        patterns.append((label, re.compile(pattern or label)))
    threads = read_sample(args.file)
    rows = []
    for t in threads:
        idle = sum(own for (own, symbol, _) in t['frames'] if WAITING.search(symbol))
        rows.append((t, t['total'] - idle))
    total = sum(busy for (_, busy) in rows) or 1
    longest = max(t['total'] for t in threads)
    print('%s: %d threads, %d samples each; on CPU: %d samples = %.2f cores' % (args.file, len(threads), longest, total, total / longest))
    whole = {}
    for t, busy in sorted(rows, key=lambda r: -r[1]):
        classes, selfs, inclusive = {}, {}, {}
        for own, symbol, ancestors in t['frames']:
            if WAITING.search(symbol):
                continue
            label = classify(symbol, ancestors)
            classes[label] = classes.get(label, 0) + own
            whole[label] = whole.get(label, 0) + own
            selfs[symbol] = selfs.get(symbol, 0) + own
            for name, rx in patterns:
                if rx.search(function_name(symbol)) or any(rx.search(function_name(s)) for s in ancestors):
                    inclusive[name] = inclusive.get(name, 0) + own
        if busy < total * args.min_share:
            continue
        print('\n%s: on CPU %d of %d samples (%.0f%% of its time; %.1f%% of the process)'
              % (t['name'], busy, t['total'], 100.0 * busy / t['total'], 100.0 * busy / total))
        for label, count in sorted(classes.items(), key=lambda kv: -kv[1]):
            print('  %6d %5.1f%%  %s' % (count, 100.0 * count / max(1, busy), label))
        for name, count in sorted(inclusive.items(), key=lambda kv: -kv[1]):
            print('  %6d %5.1f%%  under [%s]' % (count, 100.0 * count / max(1, busy), name))
        for symbol, count in sorted(selfs.items(), key=lambda kv: -kv[1])[:args.top]:
            print('  %6d %5.1f%%  self  %s' % (count, 100.0 * count / max(1, busy), demangle(symbol)[:140]))
    print('\nthe process:')
    for label, count in sorted(whole.items(), key=lambda kv: -kv[1]):
        print('  %6d %5.1f%%  %s' % (count, 100.0 * count / total, label))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', default=os.environ.get('PSINODE_CPP_BUILD'),
                        help='the C++ build: psinode, rust/release/psibase, share/psibase/packages (default: $PSINODE_CPP_BUILD; there is no other default)')
    parser.add_argument('--psinode-rs', default='rust/node/target/release/psinode-rs')
    parser.add_argument('--load', default='rust/target/release/psibase-load')
    parser.add_argument('--replay', default='rust/node/target/release/psinode-replay',
                        help="psinode-replay: reads the block log (transactions per block) and replays it; '' to skip")
    parser.add_argument('--work', required=True, help='scratch directory')
    parser.add_argument('--service-threads', type=int, default=4,
                        help='service-threads of the config file (4 in the installed config.in; the C++ default without '
                             'a config file is 1; the Rust node has one thread whatever it says)')
    parser.add_argument('--cache', default='/tmp/psibase-tps-cache', help='compiled services of each node, kept between runs')
    sub = parser.add_subparsers(dest='command', required=True)
    run = sub.add_parser('run')
    run.add_argument('--impl', choices=['cpp', 'rust'], required=True)
    run.add_argument('--label', default='')
    run.add_argument('--seconds', type=int, default=60)
    run.add_argument('--warmup', type=int, default=15)
    run.add_argument('--connections', type=int, default=512)
    run.add_argument('--accounts', type=int, default=16)
    run.add_argument('--fuel', type=float, default=500000, help='psi of fuel per account')
    run.add_argument('--signers', type=int, default=4)
    run.add_argument('--queue', type=int, default=4096)
    run.add_argument('--expire-seconds', type=int, default=8,
                     help='seconds a transaction lives after the head block it was signed at: 1 to 8 (gofractally/psibase#2512)')
    run.add_argument('--gets', type=int, default=20000, help='requests of the GET-only run after the load; 0: none')
    run.add_argument('--followers', default='cpp,rust',
                     help='nodes that sync the chain from the producer afterwards, one after the other; the '
                          'transactions in each block are read from their logs')
    run.add_argument('--follow-limit', type=int, default=600)
    run.add_argument('--sample', type=int, default=0, help='seconds of `sample` of the node inside the window')
    run.add_argument('--snapshot-replay', action='store_true',
                     help='also: psibase create-snapshot --blocks of the stopped producer, replayed by psinode-replay')
    run.add_argument('--keep', action='store_true', help='keep the node directories and the snapshot')
    sweep = sub.add_parser('sweep', help='short loads on one chain, one per number of connections')
    sweep.add_argument('--impl', choices=['cpp', 'rust'], required=True)
    sweep.add_argument('--label', default='')
    sweep.add_argument('--connections-list', default='64,256,1024')
    sweep.add_argument('--seconds', type=int, default=15)
    sweep.add_argument('--warmup', type=int, default=6)
    sweep.add_argument('--pause', type=float, default=5)
    sweep.add_argument('--accounts', type=int, default=16)
    sweep.add_argument('--fuel', type=float, default=500000)
    sweep.add_argument('--signers', type=int, default=4)
    sweep.add_argument('--queue', type=int, default=4096)
    sweep.add_argument('--expire-seconds', type=int, default=8,
                     help='seconds a transaction lives after the head block it was signed at: 1 to 8 (gofractally/psibase#2512)')
    sweep.add_argument('--keep', action='store_true')
    prof = sub.add_parser('profile', help='summarize a `sample` report')
    prof.add_argument('file')
    prof.add_argument('--pattern', action='append', default=[], help='label=regex: inclusive samples under frames that match')
    prof.add_argument('--top', type=int, default=8)
    prof.add_argument('--min-share', type=float, default=0.03)
    args = parser.parse_args()
    if args.command == 'profile':
        return profile_command(args)
    if not args.build:
        parser.error('the C++ build directory is not named: pass --build <dir> or set PSINODE_CPP_BUILD (the CMake build directory: psinode, psitest, share/psibase/packages, rust/release/psibase)')
    bench = Bench(args)

    def bail(signum, frame):
        raise KeyboardInterrupt()
    signal.signal(signal.SIGTERM, bail)
    signal.signal(signal.SIGALRM, bail)
    try:
        if args.command == 'sweep':
            bench.sweep()
        else:
            bench.run()
    finally:
        bench.cleanup()


if __name__ == '__main__':
    main()
