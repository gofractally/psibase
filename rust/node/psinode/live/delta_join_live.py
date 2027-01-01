#!/usr/bin/env python3
"""A node that joins by state deltas itself, on real nodes
(doc/consensus/state-deltas.md, section 12, "In the node";
rust/node/psinode/src/delta_join.rs).

A node started with `--delta-sync-from <a node's socket> --trusted-head
<block id>` brings its own database to the block before the trusted one
by deltas, then starts, connects to its peers and runs blocks.

Every node runs with a fan-out of 4 and a lowest level of 1
(PSINODE_RS_STATE_DELTA_MERGE), so a checkpoint comes every 4 blocks.
Tokens are transferred all the time while a chain is up.

Phases (each prints its checks; `--phases a,c` runs some of them; a to d
are on one chain with one producer, e and f boot chains of their own):

  a  one producer with transfers running and its merge thread making
     sets; a new node joins by itself, reaches the head, follows by p2p;
     its state is the producer's at a common block; it merges on to the
     producer's sets; a second node joins from the first joiner
  b  joiners killed (SIGKILL) while a chunk of the base is written, while
     a chunk of a later delta of the set is written, when the set is
     whole and not applied, when it is applied, and inside the block
     deltas after it; each started again with the same options ends with
     the producer's state
  c  a node that ran every block is stopped and left behind: started
     near the head it catches up by blocks; started far behind it takes
     the block deltas after its head, also when it is killed part way,
     and then follows
  d  a wrong trusted block is refused before anything is written; a peer
     that serves a base with one byte changed, and one that serves a
     block delta with one byte changed, are refused, and the database is
     not past the last good delta; with the files put right the same
     node joins
  e  three producers (CFT), one of which was never started: it joins by
     deltas on an empty database, takes part (the chain goes on when
     another producer is stopped), and as the only producer makes blocks
     the others accept
  f  three producers (BFT) under load: a node joins by deltas and
     follows; then seven producers (BFT): an eighth node joins by deltas
     under load and follows; every node has the same set at every
     checkpoint it has made
  s  a node whose store fails stops (psinode-native/INDEX-THREADS.md, "A
     node's own failure: the closed list"). One producer and a node that
     follows, on a chain of their own. The store is made to fail once,
     not for lack of room, by PSINODE_RS_STORE_FAULT (a node built with
     `crash-points`): under the node that follows while it executes a
     received block, while it checks the signature of a block that
     arrives, and while it checks those of blocks it took on their hash
     links after being left behind; under the producer while it finishes
     a block and while it starts one. Each time: one critical line that
     names the block and the error, the final line, exit status 1; the
     node started again on the same directory follows or produces, and
     the two have one state

  delta_join_live.py --build <cmake build dir> --psinoder <binary> --work <empty dir> [--phases a,b,c,d,e,f,s]

The build directory gives `rust/release/psibase` and
`share/psibase/packages`. Nothing listens on TCP: every node is reached
through the unix socket in its directory. The interpreter needs the
modules of programs/psinode/tests/requirements.txt.
"""
import argparse
import os
import re
import signal
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
sys.path.insert(0, HERE)
import socket_paths  # noqa: E402
from state_deltas_live import Node as PlainNode, same_state, unix_get, wait  # noqa: E402
from state_delta_merge_live import deltas_dir, sets_of, the_set  # noqa: E402

FAN_OUT, LOWEST_LEVEL = 4, 1
SPAN = FAN_OUT ** LOWEST_LEVEL


class Node(PlainNode):
    """A psinoder in its directory; `extra` are more arguments of every
    start."""

    def __init__(self, live, name, producer=False, peers=(), extra=()):
        super().__init__(live.chain_args, name, producer=producer, peers=peers)
        self.live = live
        self.extra = list(extra)
        self.env = dict(live.env)
        self.log_path = os.path.join(self.dir, 'psinoder.log')
        self._api = None

    def spawn(self, extra=(), env=None, peers=None):
        """Starts the process and does not wait for it."""
        argv = [self.args.psinoder, self.dir, '--insecure-test-mode', '-l', self.socket, '--host', 'psibase.localhost', '--p2p',
                '--reconnect-seconds', '1', '--artifacts', os.path.join(self.live.args.work, 'artifacts')]
        if self.producer:
            argv += ['-p', self.name]
            # A producer of a name the test has just invented, on a
            # directory with no database: it has signed nothing before.
            if not os.path.exists(os.path.join(self.dir, 'state')) and not os.path.exists(os.path.join(self.dir, 'consensus-record')):
                argv += ['--skip-consensus-record-wait']
        for peer in (self.peers if peers is None else peers):
            argv += ['--peer', peer]
        argv += self.extra + list(extra)
        environment = dict(os.environ, PSINODE_RS_PREFIX=self.args.build, **self.env)
        environment.update(env or {})
        log = open(self.log_path, 'a')
        self.log_from = log.tell()
        self.child = subprocess.Popen(argv, stdout=log, stderr=log, env=environment)
        return self

    def start(self, extra=(), env=None, peers=None, limit=240):
        self.spawn(extra, env, peers)
        deadline = time.time() + limit
        while time.time() < deadline:
            if self.child.poll() is not None:
                raise Exception('%s stopped with status %s: %s' % (self.name, self.child.returncode, self.log_tail()))
            try:
                if self.status() is not None:
                    return self
            except Exception:
                pass
            time.sleep(0.1)
        raise Exception('%s did not answer in %d s' % (self.name, limit))

    def kill(self):
        if self.child is not None and self.child.poll() is None:
            self.child.send_signal(signal.SIGKILL)
            self.child.wait()
        self.child = None

    def log_text(self, this_start=True):
        with open(self.log_path, errors='replace') as f:
            if this_start:
                f.seek(getattr(self, 'log_from', 0))
            return f.read()

    def log_tail(self, lines=6):
        return ' | '.join(self.log_text().strip().splitlines()[-lines:])

    def api(self):
        if self._api is None:
            import requests
            import psinode
            session = requests.Session()
            session.mount('http://', psinode._LocalAdapter(self.socket))
            self._api = psinode.API('http://psibase.localhost/', session)
        return self._api

    def running(self):
        return self.child is not None and self.child.poll() is None


class Live:
    def __init__(self, args):
        self.args = args
        self.failures = []
        self.nodes = []
        # (the slowest supported rate, 1 bit a second: a set an attested
        # one has replaced is kept for the length of any run. These
        # phases compare the sets of every checkpoint between nodes;
        # removing is delta_attest_live.py's phases `prune` and `prune7`)
        self.env = {'PSINODE_RS_STATE_DELTA_MERGE': '%d,%d,%d' % (FAN_OUT, LOWEST_LEVEL, args.rate),
                    'PSINODE_RS_STATE_DELTA_SLOWEST_RATE': '1'}
        self.psibase = os.path.join(args.build, 'rust', 'release', 'psibase')
        self.chain_args = None
        self.stop_load = threading.Event()
        self.loaders = []
        self.transfers = [0]
        self.load_target = None
        self.times = []
        # PHASE A WAITS FOR A BASE THAT MOVED, AND WHETHER IT MOVES IN TIME DEPENDS ON
        # WHAT THIS LIST INSTALLS. Booted with an Explorer that named only the four
        # packages its page needs, a's base stayed at block 3 and the wait ended at
        # its limit; with a billing package named here beside the three it passed
        # (gofractally/psibase#3646; three boots on one build). The base has no
        # billing package, and Explorer's list names all it named but that one:
        # this phase is not yet run on such a chain
        # (tools/basesdk/untested-in-the-base.txt). The rule that moves a base is
        # step 3 of psinode-native/src/state_delta_set.rs: the merged deltas beside
        # it hold at least half its bytes. So what the packages store after block 3,
        # against what is stored by then, is where to look first; no run has shown
        # that this is the cause.
        self.packages = ['Minimal', 'Explorer', 'TestUsers']
        # phase s: the places of PSINODE_RS_STORE_FAULT that were reached
        self.reached = []

    # ---- reporting ----
    def check(self, ok, text):
        print(('ok    ' if ok else 'FAIL  ') + text, flush=True)
        if not ok:
            self.failures.append(text)
        return ok

    def note(self, text):
        print('      ' + text, flush=True)

    # ---- a chain ----
    def chain(self, name):
        """A new directory for the nodes of a chain."""
        work = os.path.join(self.args.work, name)
        os.makedirs(work)
        self.chain_args = argparse.Namespace(work=work, psinoder=self.args.psinoder, build=self.args.build)

    def node(self, name, **kw):
        node = Node(self, name, **kw)
        self.nodes.append(node)
        return node

    def boot(self, a):
        source = '--package-source=' + os.path.join(self.args.build, 'share', 'psibase', 'packages')
        started = time.time()
        r = subprocess.run([self.psibase, 'boot'] + a.node_args() + ['-p', a.name, source] + self.packages,
                           capture_output=True, text=True, timeout=900)
        self.check(r.returncode == 0, 'boot in %.0f s%s' % (time.time() - started, '' if r.returncode == 0 else ': ' + (r.stdout + r.stderr)[-400:]))
        wait('the chain is booted', lambda: a.head()[0] >= 3)
        # alice has a token to move, and bob takes it
        import psinode
        own = lambda account: {"trustee": account, "beneficiary": account, "kind": 0, "tag": "0"}
        self.transfer = lambda: psinode.Action('alice', 'tokens', 'transfer', {
            "token_id": 1, "from": own('alice'), "to": own('bob'), "amount": {"value": 1}, "memo": "", "data": "", "flags": 0, "terms": 0})
        actions = [psinode.Action(sender, 'tokens', method, data) for sender, method, data in [
            ('alice', 'create', {"precision": 4, "max_issued": {"value": 1000000000000000}}),
            ('alice', 'mint', {"token_id": 1, "amount": {"value": 2000000000}, "memo": ""}),
            ('alice', 'setState', {"token_id": 1, "state": 1}),
            ('bob', 'accept', {"token_id": 1}),
            ('bob', 'setState', {"token_id": 1, "state": 1}),
        ]]

        def fund():
            api = a.api()
            api.push_transaction(psinode.Transaction(api.get_tapos(), actions=actions, claims=[]))
            return True
        # (`psibase boot` returns before the last boot block is the head)
        wait('alice has tokens', fund, limit=120)
        self.check(True, 'alice has a token to transfer')

    def load(self, target, threads=3):
        """Transfers, all the time, pushed to `target` (or to whatever
        self.load_target is set to later)."""
        import psinode
        self.load_target = target
        self.stop_load.clear()

        def run():
            while not self.stop_load.is_set():
                node = self.load_target
                try:
                    import requests
                    session = requests.Session()
                    session.mount('http://', psinode._LocalAdapter(node.socket))
                    api = psinode.API('http://psibase.localhost/', session)
                    while not self.stop_load.is_set() and self.load_target is node:
                        api.push_transaction(psinode.Transaction(api.get_tapos(), actions=[self.transfer()], claims=[]))
                        self.transfers[0] += 1
                except Exception:
                    time.sleep(0.5)
        for _ in range(threads):
            t = threading.Thread(target=run, daemon=True)
            t.start()
            self.loaders.append(t)

    def end_load(self):
        self.stop_load.set()
        for t in self.loaders:
            t.join(60)
        self.loaders = []

    def stop_all(self):
        self.end_load()
        for n in self.nodes:
            try:
                n.stop()
            except Exception:
                pass
        self.nodes = []

    # ---- joining ----
    def trusted_of(self, node, where=None, back=0):
        """A block of `node`'s chain to name as trusted: its head (when
        `where` holds for the head's number), or the block `back` blocks
        before it. (number, id)"""
        deadline = time.time() + 60
        while True:
            num, block_id = node.head()
            if where is None or where(num) or time.time() > deadline:
                break
            time.sleep(0.05)
        if back:
            header = node.api().get_block_header(num - back + 1)
            return header['blockNum'] - 1, header['previous']
        return num, block_id

    def join_options(self, source, trusted, threshold=None):
        options = ['--delta-sync-from', source.socket, '--trusted-head', trusted[1]]
        if threshold is not None:
            options += ['--delta-sync-threshold', str(threshold)]
        return options

    def trusted_after_change(self, node, changed_at, back):
        """A block of `node`'s chain to name as trusted, such that the
        newest set below it is one whose checkpoint is after the change of
        producers seen at `changed_at`: a set whose checkpoint is within a
        change is refused (not built), and the joiner asks for the newest
        set below the trusted block, not for an older one."""
        wait('a set after the change', lambda: the_set(node)['checkpoint'] is not None and the_set(node)['checkpoint'] >= changed_at + SPAN, limit=300)
        checkpoint = the_set(node)['checkpoint']
        wait('blocks after that set', lambda: node.head()[0] >= checkpoint + back + 1, limit=120)
        return self.trusted_of(node, back=back)

    def joined_line(self, node):
        found = re.findall(r'Delta join: at block (\d+) in ([0-9.]+) s(?:; the delta set at block (\d+) \((\d+) deltas, (\d+) bytes\))?; (\d+) block deltas, (\d+) bytes', node.log_text())
        return found[-1] if found else None

    def follows(self, node, producer, what, blocks=6):
        """`node` reaches `producer`'s head, goes on with it, and has its state."""
        wait('%s reaches the head' % node.name, lambda: node.head()[0] >= producer.head()[0] - 1, limit=240)
        at = producer.head()[0]
        wait('%s follows' % node.name, lambda: node.head()[0] >= at + blocks, limit=240)
        return self.check(same_state(producer, node), '%s: %s follows %s by p2p (block %d) and has its state at a common block'
                          % (what, node.name, producer.name, node.head()[0]))

    def same_sets(self, nodes, what, least=3, since=0):
        """Every checkpoint two or more of `nodes` have made: the same set."""
        sets = {n.name: sets_of(n) for n in nodes}
        checkpoints = sorted(set(c for s in sets.values() for c in s if c >= since))
        shared, differ = 0, []
        for c in checkpoints:
            have = [(name, s[c]) for name, s in sets.items() if c in s]
            if len(have) >= 2:
                shared += 1
                if len(set(block for _, block in have)) != 1:
                    differ.append(c)
        everyone = [c for c in checkpoints if all(c in s for s in sets.values())]
        self.check(not differ and len(everyone) >= least,
                   '%s: %d checkpoints that two or more of %s made, %d that all made (%s to %s)%s'
                   % (what, shared, '/'.join(sets), len(everyone), everyone[0] if everyone else '-', everyone[-1] if everyone else '-',
                      ', differing at %s' % differ[:6] if differ else ', the same set at each'))
        return everyone

    def head_of_database(self, node):
        """The head of a stopped node's database: it is started with no
        peer and no option, asked, and stopped."""
        node.start(peers=[])
        try:
            return node.head()[0]
        finally:
            node.stop()

    def refused(self, node, options, words, env=None, limit=120):
        """A start that must end by itself with status 1 and these words."""
        node.spawn(extra=options, env=env)
        try:
            status = node.child.wait(limit)
        except subprocess.TimeoutExpired:
            node.kill()
            status = 'none in %d s' % limit
        node.child = None
        text = node.log_text()
        found = [w for w in words if w in text]
        errors = [line for line in text.splitlines() if 'error' in line.lower() or 'Delta join' in line]
        self.check(status == 1 and len(found) == len(words), '%s is refused (exit status %s): %s' % (node.name, status, ' | '.join(errors[-2:])[-420:]))

    # ---- phases a to d: one producer ----
    def single(self, phases):
        self.chain('single')
        a = self.node('a', producer=True).start()
        self.boot(a)
        self.load(a)
        b = self.node('b', peers=[a.socket]).start()
        wait('a has sets with a base that moved', lambda: the_set(a)['checkpoint'] is not None and the_set(a)['checkpoint'] >= 40
             and the_set(a)['deltas'][0]['kind'] == 'base' and the_set(a)['deltas'][0]['last'] > 3 and len(the_set(a)['deltas']) >= 2, limit=600)
        status = the_set(a)
        self.note('a\'s set at block %d: %s' % (status['checkpoint'], ' '.join(
            '%d-%d:%s:%d' % (d['first'], d['last'], d['kind'], d['size']) for d in status['deltas'])))
        if 'a' in phases:
            self.phase_a(a, b)
        if 'b' in phases:
            self.phase_b(a)
        if 'c' in phases:
            self.phase_c(a, b)
        if 'd' in phases:
            self.phase_d(a, b)
        self.end_load()
        self.note('%d transfers were pushed on this chain' % self.transfers[0])
        self.stop_all()

    def phase_a(self, a, b):
        print('--- a: a new node joins by itself', flush=True)
        j = self.node('j', peers=[a.socket])
        trusted = self.trusted_of(a)
        started = time.time()
        j.start(extra=self.join_options(a, trusted))
        up = time.time() - started
        line = self.joined_line(j)
        self.check(line is not None and line[2] != '' and int(line[0]) == trusted[0] - 1,
                   'j, started on an empty database with --delta-sync-from a --trusted-head <block %d>, joined by itself: %s'
                   % (trusted[0], 'at block %s in %s s, the set at block %s (%s deltas, %s bytes), then %s block deltas (%s bytes)' % line if line else j.log_tail()))
        if line:
            self.times.append(('a: empty database, one producer', float(line[1]), up, int(line[4]) + int(line[6])))
            self.check(int(line[2]) < trusted[0] and trusted[0] - int(line[2]) <= SPAN + 1 and int(line[5]) <= SPAN,
                       'the set is the newest below the trusted block (block %s), and %s block deltas follow it' % (line[2], line[5]))
            self.note('from the start of the process to its first answer: %.1f s' % up)
        self.follows(j, a, 'a')
        self.check(same_state(a, b), 'and b, which ran every block, has it too')
        joined_at = int(line[2]) if line else 0
        wait('j merges on', lambda: max(sets_of(j), default=0) >= joined_at + 6 * SPAN and max(sets_of(a), default=0) >= joined_at + 6 * SPAN, limit=240)
        self.same_sets([a, b, j], 'j, merging on from the schedule it was given, agrees with a and b', least=6, since=joined_at)
        # a node that joined by deltas serves a joiner
        j2 = self.node('j2', peers=[a.socket, j.socket])
        trusted = self.trusted_of(j)
        j2.start(extra=self.join_options(j, trusted))
        line = self.joined_line(j2)
        self.check(line is not None and line[2] != '' and int(line[2]) > joined_at,
                   'j2 joins from j (which itself joined by deltas), from a set j made: %s' % ('the set at block %s, %s block deltas' % (line[2], line[5]) if line else j2.log_tail()))
        self.follows(j2, a, 'a')
        # run again with the same options: nothing to take
        j.stop()
        j.start(extra=self.join_options(a, trusted))
        self.check('nothing to take' in j.log_text(), 'j started again with a trusted block it is past takes nothing: %s'
                   % ' | '.join(l.split('Delta join: ')[1] for l in j.log_text().splitlines() if 'Delta join' in l)[:200])
        self.follows(j, a, 'a (after a restart)')

    def kill_at(self, node, stage, options, env=None, limit=180):
        env = dict(env or {}, PSINODE_RS_TEST_DELTA_JOIN_PAUSE='%s:60000' % stage)
        node.spawn(extra=options, env=env)
        deadline = time.time() + limit
        seen = False
        while time.time() < deadline and node.child.poll() is None:
            if 'Delta join: at %s' % stage in node.log_text():
                seen = True
                break
            time.sleep(0.02)
        alive = node.child.poll() is None
        node.kill()
        return seen and alive

    def phase_b(self, a):
        print('--- b: joiners killed part way', flush=True)
        merged = os.path.join('state', 'state-deltas', 'merged')
        for stage, what in [('base', 'while a chunk of the base is written'), ('merged', 'while a chunk of a later delta of the set is written'),
                            ('set', 'with the set whole and not applied'), ('applied', 'with the set applied and no block delta after it'),
                            ('tail', 'inside the block deltas after the set'),
                            ('unmark', 'with the join ended at its block and its mark not yet removed')]:
            k = self.node('k' + stage, peers=[a.socket])
            # (a trusted block three blocks after a checkpoint: three block deltas follow the set)
            trusted = self.trusted_of(a, where=lambda n: n % SPAN == SPAN - 1)
            # (a threshold of 0: started again with a state, it takes
            # deltas however near it is; by the default it would run the
            # few blocks that are left)
            options = self.join_options(a, trusted, threshold=0)
            env = {'PSINODE_RS_TEST_DELTA_JOIN_BATCH': '1'}
            killed = self.kill_at(k, stage, options, env=env)
            files = os.listdir(os.path.join(k.dir, merged)) if os.path.isdir(os.path.join(k.dir, merged)) else []
            self.check(killed, 'k%s killed (SIGKILL) %s; its merged directory: %d files, %d partial'
                       % (stage, what, len(files), len([f for f in files if f.endswith('.partial')])))
            # The mark of a join that did not finish: there once something
            # was applied, and then only the join opens the database.
            mark = os.path.join(k.dir, 'join-unfinished')
            if stage in ('applied', 'tail', 'unmark'):
                line = open(mark).read() if os.path.exists(mark) else None
                self.check(line == trusted[1].upper() + '\n', 'its database has the mark of a join that did not finish, with the trusted head: %s' % mark)
                self.refused(k, [], [JOIN_UNFINISHED])
            else:
                self.check(not os.path.exists(mark), 'nothing was applied: its database has no mark')
            k.start(extra=options, env=env)
            self.check(not os.path.exists(mark), 'started again with the options the join ends and the mark is gone')
            text = k.log_text()
            line = self.joined_line(k)
            again = 'an empty database' in text
            resumed = re.search(r'Delta join: from block (\d+) to block (\d+)', text)
            if stage in ('base', 'merged', 'set'):
                self.check(again and line is not None, 'started again with the same options it has no state and takes the set again: %s'
                           % ('the set at block %s, %s block deltas' % (line[2], line[5]) if line else k.log_tail()))
            elif stage == 'unmark':
                # (the join had ended: started again it finds itself at its
                # block, takes nothing and removes the mark that was left)
                self.check('nothing to take' in text and 'the mark of a join that did not finish is removed' in text and line is None,
                           'started again with the options it takes nothing and removes the mark a finished join left: %s'
                           % ' | '.join(l.split('Delta join: ')[1][:130] for l in text.splitlines() if 'Delta join' in l)[-420:])
            elif stage == 'applied':
                self.check(resumed is not None and int(resumed.group(1)) == trusted[0] - SPAN and line is not None and line[2] == '',
                           'started again it goes on from the set\'s checkpoint by block deltas: %s' % (resumed.group(0) if resumed else k.log_tail()))
            else:
                self.check(resumed is not None and trusted[0] - SPAN < int(resumed.group(1)) < trusted[0] - 1 and line is not None and line[2] == '',
                           'started again it goes on from the block it had reached: %s, %s block deltas' % (resumed.group(0) if resumed else k.log_tail(), line[5] if line else '?'))
            self.follows(k, a, 'b, ' + stage, blocks=3)
            k.stop()
            self.nodes.remove(k)

    def phase_c(self, a, b):
        print('--- c: a node that is behind', flush=True)
        self.same_sets([a, b], 'before: b, which ran every block, agrees with a', least=10)
        b.stop()
        stopped_at = self.head_of_database_quiet(b)
        wait('a goes on', lambda: a.head()[0] >= stopped_at + 30, limit=120)
        # near (by the default threshold of 256): by blocks
        trusted = self.trusted_of(a)
        b.start(extra=self.join_options(a, trusted))
        self.check('within delta-sync-threshold' in b.log_text() and self.joined_line(b) is None,
                   'b, %d blocks behind and started with the default threshold, takes no delta: %s'
                   % (trusted[0] - 1 - stopped_at, ' | '.join(l.split('Delta join: ')[1] for l in b.log_text().splitlines() if 'Delta join' in l)[:160]))
        self.follows(b, a, 'c, near', blocks=3)
        # far: the block deltas after its head
        b.stop()
        stopped_at = self.head_of_database_quiet(b)
        wait('a goes on', lambda: a.head()[0] >= stopped_at + 45, limit=120)
        trusted = self.trusted_of(a)
        options = self.join_options(a, trusted, threshold=20)
        started = time.time()
        b.start(extra=options)
        up = time.time() - started
        line = self.joined_line(b)
        resumed = re.search(r'Delta join: from block (\d+) to block (\d+)', b.log_text())
        self.check(resumed is not None and int(resumed.group(1)) == stopped_at and line is not None and line[2] == '' and int(line[5]) == trusted[0] - 1 - stopped_at,
                   'b, stopped at block %d and started %d blocks behind with --delta-sync-threshold 20, takes the block deltas after its head: %s'
                   % (stopped_at, trusted[0] - 1 - stopped_at, 'at block %s in %s s; %s block deltas, %s bytes' % (line[0], line[1], line[5], line[6]) if line else b.log_tail()))
        if line:
            self.times.append(('c: %d blocks behind, block deltas' % int(line[5]), float(line[1]), up, int(line[6])))
        self.follows(b, a, 'c, far')
        # far, and killed part way
        b.stop()
        stopped_at = self.head_of_database_quiet(b)
        wait('a goes on', lambda: a.head()[0] >= stopped_at + 45, limit=120)
        trusted = self.trusted_of(a)
        options = self.join_options(a, trusted, threshold=20)
        env = {'PSINODE_RS_TEST_DELTA_JOIN_BATCH': '8'}
        self.check(self.kill_at(b, 'tail', options, env=env), 'b, far behind again, is killed (SIGKILL) after the first group of 8 block deltas')
        b.start(extra=options, env=env)
        resumed = re.search(r'Delta join: from block (\d+) to block (\d+)', b.log_text())
        self.check(resumed is not None and int(resumed.group(1)) == stopped_at + 8,
                   'started again with the same options it goes on from block %d: %s' % (stopped_at + 8, resumed.group(0) if resumed else b.log_tail()))
        self.follows(b, a, 'c, far and killed')
        wait('b merges on', lambda: max(sets_of(b), default=0) >= trusted[0] + 5 * SPAN, limit=240)
        self.same_sets([a, b], 'b merged on over the blocks it never ran', least=20)

    def head_of_database_quiet(self, node):
        """The block a node that was just stopped was at: the last its log names."""
        return self.head_of_database(node)

    def flip(self, path):
        with open(path, 'r+b') as f:
            data = f.read()
            at = len(data) // 2
            f.seek(at)
            f.write(bytes([data[at] ^ 0x20]))
        return at

    def phase_d(self, a, b):
        print('--- d: a wrong trusted block, a corrupted delta', flush=True)
        # a wrong trusted block
        trusted = self.trusted_of(a)
        wrong = trusted[1][:30] + ('0' if trusted[1][30] != '0' else '1') + trusted[1][31:]
        w = self.node('w', peers=[a.socket])
        self.refused(w, self.join_options(a, (trusted[0], wrong)), ['not the trusted block', 'Nothing was applied'])
        self.check(not os.path.isdir(os.path.join(deltas_dir(w), 'merged')) and self.head_of_database(w) <= 1,
                   'and w\'s database has no state and no file of a delta')
        # a trusted block the peer does not have (yet)
        ahead = '%08X' % (trusted[0] + 100000) + trusted[1][8:]
        self.refused(w, self.join_options(a, (trusted[0], ahead)), ['does not have block', 'Nothing was applied'])
        # no trusted block at all
        self.refused(w, ['--delta-sync-from', a.socket], ['delta-sync-from needs trusted-genesis or trusted-head'])
        self.nodes.remove(w)

        # b serves; a trusted block that is a checkpoint, 12 blocks or more back
        wait('b is at a\'s head', lambda: b.head()[0] >= a.head()[0] - 1, limit=120)
        num, _ = self.trusted_of(b, where=lambda n: n % SPAN == SPAN - 1)
        header = b.api().get_block_header(num - 4 * SPAN + 1)
        trusted = (header['blockNum'] - 1, header['previous'])
        checkpoint = trusted[0] - SPAN
        sets = os.path.join(deltas_dir(b), 'sets')
        with open(os.path.join(sets, '%08x.state' % checkpoint)) as f:
            entries = [line.split() for line in f.read().splitlines() if line.startswith('entry ')]
        base = os.path.join(deltas_dir(b), 'merged', entries[0][4] + '.delta')
        x = self.node('x', peers=[a.socket])
        # (a threshold of 0: taken up with a state, x takes deltas again
        # and does not run the two blocks that are left)
        options = self.join_options(b, trusted, threshold=0)
        env = {'PSINODE_RS_TEST_DELTA_JOIN_BATCH': '1'}
        at = self.flip(base)
        try:
            self.refused(x, options, ['is not the one the set names'], env=env)
        finally:
            self.flip(base)
        self.note('(byte %d of b\'s file of the base, blocks %s to %s, was changed and put back)' % (at, entries[0][1], entries[0][2]))
        self.check(self.head_of_database(x) <= 1, 'and x\'s database has no state')
        # a block delta of the tail: the one of the second block after the checkpoint
        bad = checkpoint + 2
        names = [f for f in os.listdir(deltas_dir(b)) if f.startswith('%08X' % bad) and f.endswith('.delta')]
        self.check(len(names) == 1, 'b has one file of the delta of block %d' % bad)
        if names:
            path = os.path.join(deltas_dir(b), names[0])
            self.flip(path)
            try:
                self.refused(x, options, ['not the bytes the header of the next block names'], env=env)
            finally:
                self.flip(path)
            # (x's database holds a join that did not finish: only the join
            # opens it, so its head is read from the join that goes on)
            self.refused(x, [], [JOIN_UNFINISHED])
            x.start(extra=options, env=env)
            resumed = re.search(r'Delta join: from block (\d+) to block (\d+)', x.log_text())
            self.check(resumed is not None and int(resumed.group(1)) == bad - 1,
                       'x\'s database is at block %d, the block before the delta that was changed (block %d), and with b\'s file put right x goes on from there: %s'
                       % (bad - 1, bad, resumed.group(0) if resumed else x.log_tail()))
            self.follows(x, a, 'd')

    # ---- phase e: a producer that joins ----
    def producers_are(self, node, names):
        try:
            return node.api().get_producers() == (names, [])
        except Exception:
            return False

    def produced_by(self, node, first, last):
        return [node.api().get_block_header(n)['producer'] for n in range(first, last + 1)]

    def phase_e(self):
        print('--- e: a producer that joins by deltas', flush=True)
        self.chain('cft')
        a = self.node('a', producer=True).start()
        self.boot(a)
        b = self.node('b', producer=True, peers=[a.socket]).start()
        wait('b is at a\'s head', lambda: b.head()[0] >= a.head()[0] - 1, limit=120)
        self.load(a)
        a.api().set_producers(['a', 'b', 'c'], 'cft')
        wait('a, b and c are the producers', lambda: self.producers_are(a, ['a', 'b', 'c']), limit=180)
        changed_at = a.head()[0]
        self.check(True, 'the producers are a, b and c (CFT) from block %d or before; c has never run' % changed_at)
        # (a set whose checkpoint is after the change of producers)
        c = self.node('c', producer=True, peers=[a.socket, b.socket])
        trusted = self.trusted_after_change(a, changed_at, 2)
        started = time.time()
        c.start(extra=self.join_options(a, trusted))
        line = self.joined_line(c)
        self.check(line is not None and line[2] != '', 'c, a scheduled producer on an empty database, joins by deltas: %s'
                   % ('at block %s in %s s, the set at block %s, %s block deltas' % (line[0], line[1], line[2], line[5]) if line else c.log_tail()))
        if line:
            self.times.append(('e: empty database, a producer of three (CFT)', float(line[1]), time.time() - started, int(line[4]) + int(line[6])))
        self.follows(c, a, 'e')
        # a stops: the chain goes on only with c
        self.load_target = b
        at = b.head()[0]
        a.stop()
        ok = True
        try:
            wait('the chain goes on without a', lambda: b.head()[0] >= at + 12 and c.head()[0] >= at + 10, limit=180)
        except Exception:
            ok = False
        head = b.head()[0]
        made = self.produced_by(b, at + 3, head) if ok else []
        self.check(ok, 'with a stopped the chain goes on (b and c are two of three): blocks %d to %d were produced by %s'
                   % (at + 3, head, {p: made.count(p) for p in sorted(set(made))}))
        irreversible = b.api().get_block_header()['commitNum']
        self.check(irreversible >= at + 3, 'and blocks become irreversible with c\'s part in it: block %d is' % irreversible)
        # c alone
        a.start()
        wait('a is back', lambda: a.head()[0] >= b.head()[0] - 2, limit=180)
        b.api().set_producers(['c'], 'cft')
        wait('c is the only producer', lambda: self.producers_are(b, ['c']), limit=240)
        at = b.head()[0]
        wait('c produces', lambda: a.head()[0] >= at + 10 and b.head()[0] >= at + 10, limit=180)
        made = self.produced_by(b, at + 1, at + 10)
        self.check(set(made) == {'c'}, 'c, as the only producer, produced blocks %d to %d, and a and b took them' % (at + 1, at + 10))
        self.check(same_state(c, a) and same_state(c, b), 'a and b have c\'s state at a common block')
        wait('sets after it', lambda: min(max(sets_of(n), default=0) for n in (a, b, c)) >= at + 3 * SPAN, limit=240)
        self.same_sets([a, b, c], 'a, b and c', least=3, since=trusted[0])
        self.end_load()
        self.note('%d transfers were pushed so far' % self.transfers[0])
        self.stop_all()

    # ---- phase g: a set whose checkpoint is within a change of the producers ----
    def phase_g(self):
        print('--- g: the newest set below the trusted block is within a change of the producers', flush=True)
        self.chain('within')
        a = self.node('a', producer=True).start()
        self.boot(a)
        b = self.node('b', producer=True, peers=[a.socket]).start()
        wait('b is at a\'s head', lambda: b.head()[0] >= a.head()[0] - 1, limit=120)
        self.load(a)
        wait('a has sets', lambda: len(sets_of(a)) >= 3, limit=300)
        # The change begins one or two blocks before a checkpoint, so that
        # the checkpoint's state has it pending (the case of the C++
        # tests: a set at block 35 after a change begun at block 34).
        step = sorted(sets_of(a))[-1] - sorted(sets_of(a))[-2]
        wait('two blocks before a checkpoint', lambda: a.head()[0] % step == (sorted(sets_of(a))[-1] - 2) % step, limit=120)
        asked_at = a.head()[0]
        a.api().set_producers(['a', 'b'], 'cft')
        wait('a and b are the producers', lambda: self.producers_are(a, ['a', 'b']), limit=180)
        changed_at = a.head()[0]
        def begins_a_change(number):
            # (the packed header: `newConsensus` is its first place after
            # the fixed members, and holds something)
            packed = unix_get(a.socket, '/native/admin/rs/state-delta/%d/next-header' % (number - 1), timeout=10, raw=True)
            body = packed[4:]
            at = lambda i: int.from_bytes(body[i:i + 4], 'little')
            return int.from_bytes(packed[:4], 'little') >= 164 and at(160) > at(156)
        began = [n for n in range(asked_at, changed_at + 1) if begins_a_change(n)]
        wait('a set at or after the block that began the change', lambda: began and max(sets_of(a), default=0) >= began[0], limit=300)
        within = min(c for c in sets_of(a) if c >= began[0])
        older = max(c for c in sets_of(a) if c < within)
        wait('blocks after that set', lambda: a.head()[0] >= within + 4, limit=120)
        header = a.api().get_block_header(within + 3)
        trusted = (within + 2, header['previous'])
        self.check(True, 'the change of the producers began at block %d and was over by block %d; a has a set at block %d and the one before it at block %d; the trusted block is %d'
                   % (began[0], changed_at, within, older, trusted[0]))
        w = self.node('w', peers=[a.socket, b.socket])
        w.start(extra=self.join_options(a, trusted))
        text = w.log_text()
        line = self.joined_line(w)
        fell_back = ('the delta set at block %d is within a change of the producers and cannot be joined from: nothing of it was applied. The newest set before it is asked for' % within) in text
        self.check(fell_back and line is not None and line[2] == str(older) and not os.path.exists(os.path.join(w.dir, 'join-unfinished')),
                   'w, whose newest set below the trusted block is within the change, falls back by itself to the set before it and joins: %s'
                   % (' | '.join(l.split('Delta join: ')[1][:150] for l in text.splitlines() if 'Delta join' in l)[-700:] if text else w.log_tail()))
        sets = os.path.join(w.dir, 'state', 'state-deltas', 'sets')
        held = sorted(int(name.split('.')[0], 16) for name in os.listdir(sets)) if os.path.isdir(sets) else None
        self.check(held is not None and held and within not in held,
                   'w holds nothing of the set it refused (block %d): the files of its sets are of blocks %s' % (within, sorted(set(held or []))))
        self.follows(w, a, 'g')
        # The proof of an attested set from before a block (what a joiner
        # by --trusted-genesis asks for when it falls back).
        def proof(which):
            try:
                return unix_get(a.socket, '/native/admin/rs/delta-set-proof/' + which, timeout=10, raw=True)
            except Exception:
                return None
        wait('a can prove an attested set', lambda: proof('newest') is not None, limit=300)
        newest = proof('newest')
        self.check(proof('before/4294967295') is not None and proof('before/2') is None and proof('before/x') is None and proof('before/007') is None,
                   'a gives the proof of the newest attested set before a block (%d bytes for the newest of all); none before block 2; a malformed number is no target' % len(newest))
        self.end_load()
        self.stop_all()

    # ---- phase s: the store fails under a node ----
    def store_fails(self, node, place, n, words, limit=180, optional=False):
        """Starts `node` (stopped) with the store failing at the `n`th
        time `place` is reached, and checks the stop. Leaves the node
        stopped. Whether the place was reached."""
        what = 's (%s, %s): %s' % (node.name, place, words)
        node.spawn(env={'PSINODE_RS_STORE_FAULT': '%s:%d' % (place, n)})
        try:
            status = node.child.wait(limit)
        except subprocess.TimeoutExpired:
            node.stop()
            if optional:
                self.note('%s: the place was not reached in %d s' % (what, limit))
            else:
                self.check(False, '%s: the node did not stop in %d s: %s' % (what, limit, node.log_tail()))
            return False
        node.child = None
        text = node.log_text()
        line = re.findall(r'^.*The store failed \(test fault: the store fails at %s\); (block \d+[ 0-9A-Fa-f]*: %s)\. Stopping: a node whose store fails does not go on\.$'
                          % (re.escape(place), re.escape(words)), text, re.M)
        critical = [l for l in text.splitlines() if 'The store failed (' in l]
        self.check(len(line) == 1 and len(critical) == 1 and re.search(r'critical', critical[0], re.I) is not None,
                   '%s: one line at severity critical names the block and the error: %s' % (what, line[0] if line else critical or node.log_tail()))
        # (after it the log has only what the stop itself reports)
        final = [l for l in text.splitlines() if 'critical' in l.lower()][-1:]
        self.check(bool(final) and 'Stopped because the store failed; see the error above' in final[0] and final[0] in text.strip().splitlines()[-3:],
                   '%s: the last critical line, at the end of the log, says why it stopped: %s' % (what, final[0][-120:] if final else node.log_tail(2)))
        self.check(status == 1, '%s: exit status 1 (it was %s)' % (what, status))
        self.check('panicked' not in text, '%s: nothing panicked' % what)
        return True

    def phase_s(self):
        print('--- s: a node whose store fails stops, and starts again on its directory', flush=True)
        self.chain('store')
        a = self.node('a', producer=True).start()
        self.boot(a)
        b = self.node('b', peers=[a.socket]).start()
        self.follows(b, a, 's: before any failure')

        def again(node, what):
            node.start()
            at = a.head()[0]
            wait('a produces', lambda: a.head()[0] >= at + 3, limit=120)
            self.follows(b, a, 's (%s): started again on its directory' % what)
            self.check(not self.logged_any(node, 'The store failed ('), 's (%s): the start after it has no such line' % what)

        # the node that follows
        for place, n, words, behind in [('execute', 3, 'not executed', 0),
                                        ('signature-arrival', 3, 'its signature was not checked', 0),
                                        ('signature-path', 1, 'its signature was not checked', 25),
                                        ('signature-settle', 1, 'its signature was not checked', 25)]:
            b.stop()
            if behind:
                # (blocks older than 10 s are taken on their hash links)
                time.sleep(behind)
            # (a node left behind may settle all it took in one of the
            # two places only: the other is then not reached, and said)
            if self.store_fails(b, place, n, words, limit=60 if behind else 180, optional=bool(behind)):
                self.reached.append(place)
            again(b, place)
        self.check('signature-path' in self.reached or 'signature-settle' in self.reached,
                   's: the store failed under a signature check of blocks taken on their hash links (reached: %s)' % self.reached)
        # the producer
        for place, n, words in [('produce', 3, 'not produced'), ('start', 3, 'not started')]:
            a.stop()
            self.store_fails(a, place, n, words)
            again(a, place)

    def logged_any(self, node, words):
        return words in node.log_text()

    # ---- phase f: BFT ----
    def phase_f(self):
        print('--- f: three, then seven producers (BFT)', flush=True)
        self.chain('bft')
        a = self.node('a', producer=True).start()
        self.boot(a)
        producers = [a]
        for name in ['b', 'c']:
            producers.append(self.node(name, producer=True, peers=[p.socket for p in producers]).start())
        wait('b and c are at a\'s head', lambda: min(p.head()[0] for p in producers) >= a.head()[0] - 1, limit=180)
        self.load(a)
        a.api().set_producers(['a', 'b', 'c'], 'bft')
        wait('a, b and c are the producers', lambda: self.producers_are(a, ['a', 'b', 'c']), limit=240)
        changed_at = a.head()[0]
        self.check(True, 'the producers are a, b and c (BFT) from block %d or before' % changed_at)
        b = producers[1]
        j = self.node('j', peers=[p.socket for p in producers])
        trusted = self.trusted_after_change(b, changed_at, 3)
        started = time.time()
        j.start(extra=self.join_options(b, trusted))
        line = self.joined_line(j)
        self.check(line is not None and line[2] != '', 'j joins the three-producer network by deltas from b, under load: %s'
                   % ('at block %s in %s s, the set at block %s, %s block deltas' % (line[0], line[1], line[2], line[5]) if line else j.log_tail()))
        if line:
            self.times.append(('f: empty database, three producers (BFT)', float(line[1]), time.time() - started, int(line[4]) + int(line[6])))
        self.follows(j, a, 'f, three producers')
        wait('sets of all four', lambda: min(max(sets_of(n), default=0) for n in producers + [j]) >= trusted[0] + 4 * SPAN, limit=240)
        self.same_sets(producers + [j], 'a, b, c and j', least=4, since=trusted[0])

        # seven producers
        for name in ['d', 'e', 'f', 'g']:
            producers.append(self.node(name, producer=True, peers=[p.socket for p in producers]).start())
        wait('d to g are at a\'s head', lambda: min(p.head()[0] for p in producers) >= a.head()[0] - 2, limit=300)
        names = [p.name for p in producers]
        a.api().set_producers(names, 'bft')
        wait('seven producers', lambda: self.producers_are(a, names), limit=300)
        changed_at = a.head()[0]
        self.check(True, 'the producers are a to g (BFT) from block %d or before' % changed_at)
        source = producers[4]
        made = self.produced_by(a, changed_at, a.head()[0])
        self.note('blocks %d to %d were produced by %s' % (changed_at, changed_at + len(made) - 1, {p: made.count(p) for p in sorted(set(made))}))
        before = self.transfers[0]
        h = self.node('h', peers=[p.socket for p in producers])
        trusted = self.trusted_after_change(source, changed_at, 3)
        started = time.time()
        h.start(extra=self.join_options(source, trusted))
        line = self.joined_line(h)
        self.check(line is not None and line[2] != '', 'h, the eighth node, joins the seven-producer network by deltas from e, under load: %s'
                   % ('at block %s in %s s, the set at block %s, %s block deltas' % (line[0], line[1], line[2], line[5]) if line else h.log_tail()))
        if line:
            self.times.append(('f: empty database, seven producers (BFT)', float(line[1]), time.time() - started, int(line[4]) + int(line[6])))
        self.follows(h, a, 'f, seven producers', blocks=10)
        self.check(same_state(producers[6], h), 'and g\'s')
        wait('sets of all', lambda: min(max(sets_of(n), default=0) for n in producers + [j, h]) >= trusted[0] + 5 * SPAN, limit=300)
        self.check(self.transfers[0] > before, '%d transfers were applied while h joined and followed' % (self.transfers[0] - before))
        self.same_sets(producers, 'the seven producers, from the first checkpoint each made', least=10)
        self.same_sets(producers + [j, h], 'the seven producers, j and h, since h joined', least=5, since=trusted[0])
        self.end_load()
        self.stop_all()


JOIN_UNFINISHED = 'this database holds a join by deltas that did not finish: start with --delta-sync-from to continue it'


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True)
    parser.add_argument('--psinoder', required=True)
    parser.add_argument('--work', required=True)
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--phases', default='a,b,c,d,e,f,s')
    parser.add_argument('--pythonpath', default=os.path.join(ROOT, 'external', 'psio', 'python', 'src'),
                        help="where PSIO's Python package is")
    # bytes a block: small, so that merges take their place some
    # checkpoints after they are decided
    parser.add_argument('--rate', type=int, default=3000000)
    args = parser.parse_args()
    args.build = os.path.abspath(args.build)
    args.psinoder = os.path.abspath(args.psinoder)
    args.work = os.path.abspath(args.work)
    os.makedirs(args.work, exist_ok=True)
    if os.listdir(args.work):
        sys.exit('--work must be empty')
    sys.path.insert(0, args.pythonpath)
    sys.path.insert(0, os.path.join(ROOT, 'programs', 'psinode', 'tests'))
    phases = [p for p in args.phases.split(',') if p]
    live = Live(args)

    def bail(signum, frame):
        raise KeyboardInterrupt()
    signal.signal(signal.SIGTERM, bail)
    try:
        for group, run in [('abcd', lambda: live.single(phases)), ('e', live.phase_e), ('f', live.phase_f), ('g', live.phase_g), ('s', live.phase_s)]:
            if not any(p in group for p in phases):
                continue
            try:
                run()
            except Exception as e:
                live.check(False, 'the run (%s): %r' % (group, e))
            finally:
                live.stop_all()
    finally:
        live.stop_all()
    if live.times:
        print('join times (what; the join itself; from the start of the process to its first answer; bytes of deltas taken):')
        for what, join, up, size in live.times:
            print('      %-48s %6.2f s %6.1f s %12d' % (what, join, up, size))
    socket_paths.finish(args.work, not live.failures, args.keep)
    print('FAILED: %d' % len(live.failures) if live.failures else 'PASSED')
    sys.exit(1 if live.failures else 0)


if __name__ == '__main__':
    main()
