#!/usr/bin/env python3
"""Captures test material from the C++ psinode (plan section 6, task T00).

It boots local development chains with existing C++ binaries, runs
transactions against them, and records

  * the blocks and the state: snapshot files written by
    `psibase create-snapshot --blocks` (fixture F1);
  * the peer messages: recordings made by `p2p-tap` (a peer that only
    listens) and `ws-relay` (which sits between two C++ nodes) (fixture F2);
  * what the C++ node reported: its logs, and the block ids it logged.

Nothing is built and nothing is written beside the binaries: every node gets
a new database directory under the work directory, and listens only on a unix
socket inside it (no TCP port is opened).

  capture_chain.py --build <build tree> --out <directory>
                   [--scenario single,cluster] [--reduce <directory>]

Scenarios:

  single   One producer `a` with a signing key, a non-producing node that
           syncs from it through a relay, and a tap that receives the chain
           from genesis. Workload: accounts, a signed transaction, a package
           install, token actions, a producer key rotation (joint consensus).
  cluster  Four producers in a line, every link through a relay: CFT with
           three producers, a change to BFT with four, a leader stop and
           view change, a change back to CFT; then a node loaded from a
           snapshot file serves a new node over p2p (block headers, snapshot
           parts, snapshot verify).

Every child process is killed by PID when the script ends, however it ends.
Run it under a time limit as well:

  perl -e 'alarm 900; exec @ARGV' python3 capture_chain.py ...
"""
import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..'))
sys.path.insert(0, os.path.join(REPO, 'programs', 'psinode', 'tests'))
# The harness packs transactions with PSIO's Python package, from the checkout
# the build pins (external/psio).
sys.path.insert(0, os.path.join(REPO, 'external', 'psio', 'python', 'src'))

import psinode      # noqa: E402
import predicates   # noqa: E402

LOG_FILTER = 'Severity >= debug'


class Capture:
    def __init__(self, args):
        self.args = args
        self.build = os.path.abspath(args.build)
        self.psinode = os.path.join(self.build, 'psinode')
        self.psibase = os.path.join(self.build, 'rust', 'release', 'psibase')
        self.tools = os.path.abspath(args.tools)
        self.out = os.path.abspath(args.out)
        self.work = args.work
        self.children = []   # Popen of taps and relays
        self.clusters = []
        self.steps = []

    # ---- processes -------------------------------------------------------

    def tool(self, name):
        path = os.path.join(self.tools, name)
        if not os.path.exists(path):
            raise SystemExit('%s not found: run `cargo build -p psinode-difftest` in rust/' % path)
        return path

    def spawn(self, argv, log):
        with open(log, 'a') as f:
            child = subprocess.Popen(argv, stdout=f, stderr=f)
        self.children.append(child)
        return child

    def stop(self, child, timeout=10):
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()

    def cleanup(self):
        for cluster in self.clusters:
            for node in cluster.nodes.values():
                child = getattr(node, 'child', None)
                if child is not None and child.poll() is None:
                    child.kill()
                    child.wait()
        for child in self.children:
            if child.poll() is None:
                child.kill()
                child.wait()

    def leftovers(self):
        '''Processes whose command line names the work directory.'''
        out = subprocess.run(['ps', '-axo', 'pid=,command='], capture_output=True, text=True).stdout
        mine = str(os.getpid())
        return [line.strip() for line in out.splitlines()
                if self.work in line and line.split(None, 1)[0] != mine]

    # ---- helpers ---------------------------------------------------------

    def cluster(self, name):
        cluster = psinode.Cluster(dir=os.path.join(self.work, name), executable=self.psinode,
                                  log_filter=LOG_FILTER)
        self.clusters.append(cluster)
        return cluster

    def node(self, cluster, name=None, **kw):
        node = cluster.make_node(name, **kw)
        node.psibase = self.psibase
        return node

    def step(self, name, fn, required=False):
        '''Runs one workload step. A step that fails is recorded; the capture goes on unless it is required.'''
        t = time.time()
        try:
            result = fn()
            self.steps.append({'step': name, 'ok': True, 'seconds': round(time.time() - t, 3)})
            print('  ok    %s' % name, flush=True)
            return result
        except Exception as e:
            text = str(e)
            if isinstance(e, psinode.TransactionError):
                text = str(e.args[0])[:400] if e.args else text
            self.steps.append({'step': name, 'ok': False, 'error': text[:600]})
            print('  FAIL  %s: %s' % (name, text[:300]), flush=True)
            if required:
                raise
            return None

    def new_key(self, node):
        with node.post('/native/admin/keys', service='x-admin',
                       json={'service': psinode.verifier_for_key_type('secp256k1')}) as reply:
            reply.raise_for_status()
            return reply.json()[0]

    def relay(self, scenario, listener, target, name):
        '''Starts a relay in front of `target`; returns the socket path to connect to.'''
        path = os.path.join(self.work, scenario, name + '.sock')
        out = os.path.join(self.out, scenario, name + '.p2pcap')
        self.spawn([self.tool('ws-relay'), '--listen', path, '--target', target.socketpath,
                    '--out', out, '--seconds', str(self.args.time_limit)],
                   os.path.join(self.out, scenario, 'logs', name + '.log'))
        for _ in range(100):
            if os.path.exists(path):
                break
            time.sleep(0.05)
        return path

    def connect_via(self, node, path):
        with node.post('/connect', service='x-peers', json={'url': path}) as result:
            result.raise_for_status()

    def head(self, node):
        try:
            return node.get_block_header()
        except Exception:
            return None

    def wait_head(self, node, num, timeout=120):
        deadline = time.time() + timeout
        while time.time() < deadline:
            h = self.head(node)
            if h is not None and h['blockNum'] >= num:
                return h
            time.sleep(0.5)
        raise TimeoutError('%s did not reach block %d' % (node.hostname, num))

    def wait_blocks(self, node, n, timeout=60):
        return self.wait_head(node, self.head(node)['blockNum'] + n, timeout)

    def snapshot(self, node, path, blocks=True):
        args = ['create-snapshot'] + (['--blocks'] if blocks else []) + [node.dir, path]
        r = node.run_psibase(args, check=False)
        if r.returncode != 0 or not os.path.exists(path):
            # A failed run leaves a partial file behind.
            if os.path.exists(path):
                os.remove(path)
            raise Exception('create-snapshot failed for %s' % node.dir)
        return True

    def statedump(self, node, path):
        """The native databases of a stopped node, read by a wasm tool under the C++ psitest."""
        tool = self.args.state_dump
        if not os.path.exists(tool):
            raise Exception('%s not built (see state-dump/Cargo.toml)' % tool)
        subprocess.run([os.path.join(self.build, 'psitest'), tool, node.dir, path],
                       check=True, timeout=120)

    def save_logs(self, scenario, cluster):
        logs = os.path.join(self.out, scenario, 'logs')
        os.makedirs(logs, exist_ok=True)
        reported = {}
        messages = set()
        for name, node in cluster.nodes.items():
            if not os.path.exists(node.logpath):
                continue
            shutil.copyfile(node.logpath, os.path.join(logs, 'node-%s.log' % name))
            # The ids the C++ node reports: "Produced block <id>", "Accepted block <id>" ...
            with open(node.logpath, errors='replace') as f:
                for line in f:
                    m = re.search(r'\]: (Produced block|New head block|Validated block|Accepted block)[^0-9A-F]*([0-9A-F]{64})\s*$', line)
                    if m:
                        ident = m.group(2)
                        reported.setdefault(ident, set()).add(name + ':' + m.group(1))
                    # The p2p channel's transcript: every message in the
                    # form the C++ node prints it.
                    m = re.search(r'\]: (?:Sending|Received) message: (.*\S)\s*$', line)
                    if m and not re.fullmatch(r'\d+ bytes', m.group(1)):
                        messages.add(m.group(1))
        with open(os.path.join(self.out, scenario, 'messages-logged.txt'), 'w') as f:
            f.write('# peer messages as the C++ nodes logged them (Sending message: / Received message:), each once\n')
            for text in sorted(messages):
                f.write(text + '\n')
        with open(os.path.join(self.out, scenario, 'block-ids.txt'), 'w') as f:
            f.write('# block ids as the C++ nodes logged them: number, id, where\n')
            for ident in sorted(reported):
                f.write('%d %s %s\n' % (int(ident[:8], 16), ident, ','.join(sorted(reported[ident]))))

    def version(self):
        r = subprocess.run([self.psinode, '--version'], capture_output=True, text=True, timeout=30)
        return (r.stdout + r.stderr).strip()

    def write_meta(self, scenario, extra):
        meta = {
            'scenario': scenario,
            'build': self.build,
            'psinode_version': self.version(),
            'captured_at': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
            'steps': self.steps,
        }
        meta.update(extra)
        with open(os.path.join(self.out, scenario, 'meta.json'), 'w') as f:
            json.dump(meta, f, indent=1, sort_keys=True)
        self.steps = []

    # ---- scenario: single --------------------------------------------------

    def single(self):
        scenario = 'single'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        a = self.node(cluster, 'a')
        print('single: booting', flush=True)
        self.step('boot %s' % self.args.packages, lambda: a.boot(packages=self.args.packages), required=True)

        # The tap receives the whole chain from genesis and then every block
        # and state checksum the producer sends while the workload runs.
        tap = self.spawn([self.tool('p2p-tap'), '--socket', a.socketpath,
                          '--out', os.path.join(out, 'tap-a.p2pcap'),
                          '--seconds', str(self.args.time_limit)],
                         os.path.join(out, 'logs', 'tap-a.log'))

        # Unsigned transactions for the workload; a signing key for the
        # producer; a signed state checkpoint about every second.
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        key1 = self.new_key(a)
        self.step('producer a gets a key (cft)',
                  lambda: a.set_producers([{'name': 'a', 'auth': key1}], algorithm='cft'), required=True)
        self.step('setSnapTime 1',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1}), required=True)

        # A second C++ node syncs through the relay and follows.
        b = self.node(cluster)
        path = self.relay(scenario, b, a, 'relay-b-a')
        self.step('b connects to a through the relay', lambda: self.connect_via(b, path), required=True)
        self.step('b syncs', lambda: self.wait_head(b, self.head(a)['blockNum']), required=True)

        self.workload(a)

        # Producer key rotation: a new consensus in a header, joint consensus
        # until it is irreversible.
        key2 = self.new_key(a)

        def rotate():
            # The first consensus change has to be irreversible before the
            # producers service takes another.
            last = None
            for _ in range(10):
                try:
                    return a.set_producers([{'name': 'a', 'auth': key2}], algorithm='cft')
                except psinode.TransactionError as e:
                    last = e
                    time.sleep(2)
            raise last
        self.step('producer a changes its key', rotate)
        self.step('blocks after the key change', lambda: self.wait_blocks(a, 4))
        self.workload(a, suffix='b')
        self.follow(a, self.args.follow_seconds)

        self.finish_two_nodes(scenario, cluster, a, b, [tap])

    def workload(self, a, suffix='a'):
        """System activity (plan W1, in small): accounts, a signed transaction, a package, tokens."""
        work = os.path.dirname(a.dir)
        # Account names are at least 8 characters on this chain.
        for name in ('alicecap', 'bobbycap', 'carolcap'):
            self.step('new account %s%s' % (name, suffix),
                      lambda name=name: a.push_action('root', 'accounts', 'newAccount',
                                                      {'name': name + suffix, 'authService': 'auth-any', 'mode': 2}))
        # An account with a key, and a transaction it signs (plan W3, in small).
        dave = 'davidcap' + suffix
        keyfile = os.path.join(work, dave + '.key')

        def keyed():
            r = subprocess.run([self.psibase, 'key', 'generate'], capture_output=True, text=True, timeout=30, check=True)
            with open(keyfile, 'w') as f:
                f.write(r.stdout.strip().split()[-1] + '\n')
            a.run_psibase(['create'] + a.node_args() + ['-k', keyfile, dave])
        self.step('account %s with a key' % dave, keyed)
        self.step('%s signs a transaction' % dave,
                  lambda: a.run_psibase(['create'] + a.node_args() + ['-S', dave, '-s', keyfile, '-i', 'erinncap' + suffix]))
        if suffix == 'a':
            # A package install on the running chain: setCode (admission on
            # chain), sites data. The first of the candidates that the chain
            # does not have yet.
            def install():
                source = os.path.join(self.build, 'share', 'psibase', 'packages')
                for package in self.args.install:
                    r = a.run_psibase(['install', '-y'] + a.node_args() + ['--package-source=' + source, package],
                                      capture_output=True, text=True)
                    if 'Nothing to install' not in r.stdout + r.stderr:
                        return package
                raise Exception('every candidate is installed already: %s' % self.args.install)
            installed = self.step('install a package', install)
            if installed:
                self.steps[-1]['package'] = installed
            # A push returns when the transaction has run on the node's
            # head state, which can be a block before it is in the chain: a
            # step that needs the one before it is retried.
            def retry(fn, tries=5):
                last = None
                for _ in range(tries):
                    try:
                        return fn()
                    except psinode.TransactionError as e:
                        last = e
                        time.sleep(1.2)
                raise last
            # TokenUsers gave alice and bob a claim on the faucet's tokens
            # (token 1): each takes it.
            for account in ('alice', 'bob'):
                self.step('%s takes faucet tokens' % account,
                          lambda account=account: a.push_action(account, 'tokens', 'debit',
                                                                {'token_id': 1, 'creditor': 'faucet-tok',
                                                                 'amount': {'value': 1000000000}, 'memo': ''}))
            # A token of alice's.
            self.step('alice creates a token',
                      lambda: a.push_action('alice', 'tokens', 'create',
                                            {'precision': 4, 'max_issued_supply': {'value': 1000000000000}}))

            self.step('first transfer', lambda: retry(lambda: a.push_action(
                'alice', 'tokens', 'credit',
                {'token_id': 1, 'debitor': 'bob', 'amount': {'value': 10000}, 'memo': 'first'})))
            self.step('bob can send', lambda: retry(lambda: a.push_action(
                'bob', 'tokens', 'credit',
                {'token_id': 1, 'debitor': 'alice', 'amount': {'value': 10000}, 'memo': 'first back'})))
        self.transfers(a, self.args.transfers, suffix)

    def transfers(self, a, count, tag):
        for i in range(count):
            sender, receiver = ('alice', 'bob') if i % 2 == 0 else ('bob', 'alice')
            self.step('transfer %s %d' % (tag, i),
                      lambda: a.push_action(sender, 'tokens', 'credit',
                                            {'token_id': 1, 'debitor': receiver,
                                             'amount': {'value': 10000 + i}, 'memo': 'transfer %s %d' % (tag, i)}))

    def follow(self, a, seconds):
        """Keeps the chain busy for a while: a transfer about every second, so most blocks hold one."""
        deadline = time.time() + seconds
        i = 0
        while time.time() < deadline:
            self.transfers(a, 1, 'follow %d' % i)
            i += 1
            time.sleep(0.7)

    def finish_two_nodes(self, scenario, cluster, a, b, taps):
        out = os.path.join(self.out, scenario)
        # A snapshot file is of the newest *signed* checkpoint. Stop making
        # checkpoints and let a few blocks pass, so that the newest one is
        # the same on both nodes; then stop the producer first.
        self.step('setSnapTime off',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}), required=True)
        settle = self.head(a)['blockNum'] + 5
        self.step('b follows', lambda: self.wait_head(b, settle), required=True)
        heads = {'a': self.head(a)}
        a.shutdown()
        final = None
        for _ in range(30):
            h = self.head(b)
            if h is not None:
                if final is not None and h['blockNum'] == final:
                    break
                final = h['blockNum']
            time.sleep(1)
        heads['b'] = self.head(b)
        b.shutdown()
        time.sleep(1)
        for child in taps + self.children:
            self.stop(child)
        self.step('create-snapshot --blocks a', lambda: self.snapshot(a, os.path.join(out, 'a.snapshot')), required=True)
        self.step('create-snapshot --blocks b', lambda: self.snapshot(b, os.path.join(out, 'b.snapshot')))
        self.step('create-snapshot a (no block log)',
                  lambda: self.snapshot(a, os.path.join(out, 'a.light.snapshot'), blocks=False))
        self.step('state-dump a', lambda: self.statedump(a, os.path.join(out, 'a.statedump')))
        self.step('state-dump b', lambda: self.statedump(b, os.path.join(out, 'b.statedump')))
        self.save_logs(scenario, cluster)
        self.write_meta(scenario, {'heads': heads, 'packages': self.args.packages})

    # ---- scenario: cluster -------------------------------------------------

    def cluster_scenario(self):
        scenario = 'cluster'
        out = os.path.join(self.out, scenario)
        os.makedirs(os.path.join(out, 'logs'), exist_ok=True)
        cluster = self.cluster(scenario)
        names = ['a', 'b', 'c', 'd']
        nodes = [self.node(cluster, n) for n in names]
        a, b, c, d = nodes
        print('cluster: booting', flush=True)
        self.step('boot', lambda: a.boot(packages=['Minimal', 'Explorer', 'AuthSig']), required=True)
        self.step('root uses auth-any',
                  lambda: a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'}), required=True)
        # A line a - b - c - d, every link through a relay: messages between
        # producers that are not neighbours travel in routing envelopes.
        for lower, upper in ((a, b), (b, c), (c, d)):
            name = 'relay-%s-%s' % (upper.hostname, lower.hostname)
            path = self.relay(scenario, upper, lower, name)
            self.step('%s connects to %s' % (upper.hostname, lower.hostname),
                      lambda upper=upper, path=path: self.connect_via(upper, path), required=True)
        for n in (b, c, d):
            self.step('%s syncs' % n.hostname, lambda n=n: self.wait_head(n, self.head(a)['blockNum']), required=True)
        auth = [{'name': n.producer, 'auth': self.new_key(n)} for n in nodes]

        def producers(which, algorithm, on=a, timeout=60):
            on.set_producers(which, algorithm=algorithm)
            on.wait(predicates.producers_are([p['name'] for p in which]), timeout=timeout)
        self.step('cft with a, b, c', lambda: producers(auth[0:3], 'cft'), required=True)
        self.step('blocks', lambda: self.wait_blocks(a, 3))
        self.step('bft with a, b, c, d', lambda: producers(auth, 'bft'), required=True)
        self.step('setSnapTime 2',
                  lambda: a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 2}))
        self.step('blocks', lambda: self.wait_blocks(a, 4))
        for name in ('alicecap', 'bobbycap'):
            self.step('new account %s' % name,
                      lambda name=name: a.push_action('root', 'accounts', 'newAccount',
                                                      {'name': name, 'authService': 'auth-any', 'mode': 2}))
        # Stop one producer: the others time out and change view. Then bring
        # it back: it reconnects (through the same relay) and catches up.
        self.step('stop d', lambda: d.shutdown())
        self.step('blocks without d', lambda: self.wait_blocks(a, 4, timeout=120))
        head_before = self.head(a)

        def restart():
            d.start()
            self.connect_via(d, os.path.join(self.work, scenario, 'relay-d-c.sock'))
            self.wait_head(d, head_before['blockNum'], timeout=120)
        self.step('restart d', restart)
        self.step('new account carolcap',
                  lambda: a.push_action('root', 'accounts', 'newAccount',
                                        {'name': 'carolcap', 'authService': 'auth-any', 'mode': 2}))
        self.step('cft with a, b, c again', lambda: producers(auth[0:3], 'cft', timeout=120))
        self.step('blocks', lambda: self.wait_blocks(a, 4, timeout=120))
        # A CFT election: stop whoever leads, the other two elect a leader.
        # In a line, stopping the middle node would separate the other two:
        # close the triangle first.
        path = self.relay(scenario, c, a, 'relay-c-a')
        self.step('c connects to a', lambda: self.connect_via(c, path))
        self.step('blocks', lambda: self.wait_blocks(a, 3, timeout=60))
        leader_name = (self.head(b) or {}).get('producer')
        leader = cluster.nodes.get(leader_name)
        survivors = [n for n in (a, b, c) if n is not leader]
        if leader is not None:
            self.step('stop the cft leader %s' % leader_name, lambda: leader.shutdown())
            self.step('blocks after the election', lambda: self.wait_blocks(survivors[0], 4, timeout=120))
        front = survivors[0]
        self.step('setSnapTime off',
                  lambda: front.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1000000}))
        self.step('blocks', lambda: self.wait_blocks(front, 6, timeout=120))
        heads = {n.hostname: self.head(n) for n in nodes if getattr(n, 'child', None) is not None and n.child.poll() is None}

        # Snapshot transfer over p2p: a node loaded from a snapshot file has
        # no block log before the snapshot, so a new node that connects to it
        # is sent block headers, the state in parts, and the signatures.
        source = survivors[1]
        source.shutdown()
        snap = os.path.join(out, source.hostname + '.light.snapshot')
        self.step('create-snapshot %s (no block log)' % source.hostname,
                  lambda: self.snapshot(source, snap, blocks=False), required=True)
        self.step('create-snapshot --blocks %s' % source.hostname,
                  lambda: self.snapshot(source, os.path.join(out, source.hostname + '.snapshot')))
        e = self.node(cluster, 'e', start=False)
        self.step('load-snapshot into e', lambda: e.run_psibase(['load-snapshot', e.dir, snap]), required=True)
        self.step('start e', lambda: e.start(), required=True)
        g = self.node(cluster)
        path = self.relay(scenario, g, e, 'relay-g-e')
        self.step('g connects to e through a relay', lambda: self.connect_via(g, path), required=True)

        def g_has_state():
            for _ in range(120):
                h = self.head(g)
                if h is not None:
                    return h
                time.sleep(0.5)
            raise TimeoutError('g did not load the snapshot')
        heads['g'] = self.step('g receives the snapshot', g_has_state)
        heads['e'] = self.head(e)
        time.sleep(2)
        for n in cluster.nodes.values():
            if getattr(n, 'child', None) is not None and n.child.poll() is None:
                try:
                    n.shutdown()
                except Exception:
                    pass
        time.sleep(1)
        for child in self.children:
            self.stop(child)
        self.step('create-snapshot --blocks %s' % front.hostname,
                  lambda: self.snapshot(front, os.path.join(out, front.hostname + '.snapshot')))
        self.step('create-snapshot g', lambda: self.snapshot(g, os.path.join(out, 'g.light.snapshot'), blocks=False))
        for n in (front, e, g):
            self.step('state-dump %s' % n.hostname,
                      lambda n=n: self.statedump(n, os.path.join(out, 'node-%s.statedump' % n.hostname)))
        self.save_logs(scenario, cluster)
        self.write_meta(scenario, {'heads': heads})

    # ---- reduce ------------------------------------------------------------

    def reduce(self, dest):
        '''Writes the small fixtures that are stored in the repository.'''
        dest = os.path.abspath(dest)
        for root, _, files in os.walk(self.out):
            rel = os.path.relpath(root, self.out)
            if rel.split(os.sep)[-1] == 'logs':
                continue
            for name in sorted(files):
                src = os.path.join(root, name)
                os.makedirs(os.path.join(dest, rel), exist_ok=True)
                if name.endswith('.snapshot'):
                    target = os.path.join(dest, rel, name[:-len('.snapshot')] + '.reduced.snapshot.gz')
                    subprocess.run([self.tool('snapshot-file'), 'reduce', src, target,
                                    '--max-row', str(self.args.reduce_max)], check=True)
                elif name.endswith('.statedump'):
                    target = os.path.join(dest, rel, name[:-len('.statedump')] + '.reduced.statedump.gz')
                    subprocess.run([self.tool('snapshot-file'), 'reduce', src, target,
                                    '--max-row', str(self.args.reduce_max)], check=True)
                elif name.endswith('.p2pcap'):
                    target = os.path.join(dest, rel, name + '.gz')
                    subprocess.run([self.tool('p2p-dump'), 'reduce', src, target,
                                    '--max', str(self.args.reduce_max)], check=True)
                elif name in ('meta.json', 'block-ids.txt', 'messages-logged.txt'):
                    shutil.copyfile(src, os.path.join(dest, rel, name))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='the C++ build tree (psinode, rust/release/psibase, share/)')
    parser.add_argument('--out', required=True, help='directory for the capture')
    parser.add_argument('--scenario', default='single,cluster')
    parser.add_argument('--work', help='directory for node databases (default: a new /tmp/psinode-rs-fixtures-*)')
    parser.add_argument('--keep', action='store_true', help='keep the work directory')
    parser.add_argument('--tools', default=os.path.join(REPO, 'rust', 'target', 'debug'),
                        help='where p2p-tap, ws-relay, snapshot-file and p2p-dump are')
    parser.add_argument('--packages', nargs='*', default=['Minimal', 'Explorer', 'AuthSig', 'TokenUsers'],
                        help='what the single scenario boots (DevDefault for the full system)')
    parser.add_argument('--transfers', type=int, default=10)
    parser.add_argument('--follow-seconds', type=int, default=30,
                        help='how long the single scenario keeps running at the end (about a block a second)')
    parser.add_argument('--install', nargs='*', default=['Nop', 'Kvtests', 'Chainmail', 'Docs'],
                        help='packages the single scenario tries to install on the running chain, in order, until one is new')
    parser.add_argument('--time-limit', type=int, default=840, help='seconds before everything is stopped')
    parser.add_argument('--aot-cache', default='/tmp/psinode-rs-fixtures-cache/native-aot',
                        help='compiled-service cache shared by the nodes of every run')
    parser.add_argument('--state-dump',
                        default=os.path.join(HERE, '..', 'state-dump', 'target', 'wasm32-wasip1', 'release', 'state-dump.wasm'),
                        help='the state-dump wasm tool, run under <build>/psitest')
    parser.add_argument('--reduce', help='also write reduced fixtures to this directory')
    parser.add_argument('--reduce-max', type=int, default=65536)
    parser.add_argument('--reduce-only', action='store_true', help='only reduce an existing capture in --out')
    args = parser.parse_args()

    if args.work is None:
        args.work = tempfile.mkdtemp(prefix='psinode-rs-fixtures-', dir='/tmp')
    args.work = os.path.realpath(args.work)
    os.makedirs(args.aot_cache, exist_ok=True)
    os.environ['PSIBASE_NATIVE_AOT_CACHE'] = args.aot_cache
    capture = Capture(args)

    def bail(signum, frame):
        raise SystemExit('stopped by signal %d' % signum)
    for s in (signal.SIGALRM, signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(s, bail)
    signal.alarm(args.time_limit)

    status = 0
    try:
        if not args.reduce_only:
            os.makedirs(capture.out, exist_ok=True)
            for scenario in args.scenario.split(','):
                if scenario == 'single':
                    capture.single()
                elif scenario == 'cluster':
                    capture.cluster_scenario()
                else:
                    raise SystemExit('unknown scenario %s' % scenario)
                # One scenario's children are done before the next starts.
                capture.cleanup()
        if args.reduce:
            capture.reduce(args.reduce)
    except BaseException as e:
        status = 1
        print('capture failed: %r' % (e,), flush=True)
        import traceback
        traceback.print_exc()
        for cluster in capture.clusters:
            try:
                capture.save_logs(os.path.basename(cluster.dir), cluster)
            except Exception:
                pass
    finally:
        signal.alarm(0)
        capture.cleanup()
        left = capture.leftovers()
        if left:
            print('processes still running:\n  ' + '\n  '.join(left), flush=True)
            status = 1
        else:
            print('no process of this capture is running', flush=True)
        if not args.keep and status == 0:
            shutil.rmtree(args.work, ignore_errors=True)
        else:
            print('work directory kept: %s' % args.work, flush=True)
    sys.exit(status)


if __name__ == '__main__':
    main()
