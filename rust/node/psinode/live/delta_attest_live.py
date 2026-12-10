#!/usr/bin/env python3
"""Live proof of attesting delta sets
(doc/consensus/delta-set-attestation.md, section 3): real psinode-rs
nodes whose merge threads make a delta set at every checkpoint, whose
producers commit to it and whose leaders reveal it.

Every node runs with a fan-out of 4 and a lowest level of 1
(PSINODE_RS_STATE_DELTA_MERGE), so a checkpoint comes every 4 blocks.
Tokens are transferred all the time while a chain is up.

Phases (each boots a chain of its own):

  one    one producer: every checkpoint it makes is attested, with the
         id of the set it made; a node that follows has the same attested
         set in its state and never made a commit. A node with an empty
         database joins by the attested set, trusting the id of the
         chain's first block and nothing else (--trusted-genesis): once
         from the producer, once from the node that follows it; a wrong
         id of the first block is refused
  seven  three, then seven producers (BFT) under load: every checkpoint
         made after the seven took over is attested, on every node, with
         the id every node's own set has; an eighth node joins by the
         attested set from one of them, trusting the chain's first block
         alone, and follows; one producer is stopped (six of seven: still
         attested) and started again

  keys   seven BFT producers that sign with secp256k1 keys of their own
         (verify-sig): every checkpoint is attested; an eighth node joins
         by the attested set from one of them with the id of block 2
         alone, and a ninth from the eighth alone. Refused: a proof of
         finality with a changed signature and one for another set id,
         given by a node that forges them; the commits of a producer that
         signs with the key it had before its key was changed; the
         commits of one that signs wrongly, and the block in which it
         includes one itself

  delta_attest_live.py --build <cmake build dir> --psinode-rs <binary> --work <empty dir> [--phases one,seven,keys]

Nothing listens on TCP. The interpreter needs the modules of
programs/psinode/tests/requirements.txt.
"""
import argparse
import hashlib
import os
import re
import signal
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
sys.path.insert(0, HERE)
from state_deltas_live import same_state, unix_get, wait  # noqa: E402
from state_delta_merge_live import sets_of  # noqa: E402
import delta_join_live  # noqa: E402
from delta_join_live import SPAN  # noqa: E402

ATTESTED = '/native/admin/rs/delta-set-attested'
LINE = re.compile(r'Delta set attested: the set at block (\d+) is ([0-9A-Fa-f]{64}) \(revealed by block (\d+)')


def attested_of(node):
    """What the node's state says: (through, id, revealedBy) or None."""
    a = unix_get(node.socket, ATTESTED, timeout=10)['attested']
    return (a['through'], a['id'], a['revealedBy']) if a else None


def attested_lines(node):
    """through -> (id, revealing block), from the node's log, every start."""
    return {int(c): (i.lower(), int(b)) for c, i, b in LINE.findall(node.log_text(this_start=False))}


def set_ids(node):
    return {c: hashlib.sha256(block).hexdigest() for c, block in sets_of(node).items()}


class Live(delta_join_live.Live):
    def every_checkpoint_attested(self, nodes, first, last, what):
        """Each checkpoint from `first` to `last` was attested, as every
        node's log says, with the id of every node's own set."""
        wanted = list(range(first, last + 1, SPAN))
        for node in nodes:
            # (the state names a set as attested one block before the
            # node's log does: the log line comes when the node itself
            # has the revealing block irreversible)
            try:
                wait('the log line', lambda: last in attested_lines(node), limit=30)
            except Exception:
                pass
            lines = attested_lines(node)
            ids = set_ids(node)
            missing = [c for c in wanted if c not in lines]
            wrong = [c for c in wanted if c in lines and c in ids and lines[c][0] != ids[c]]
            late = max((lines[c][1] - c for c in wanted if c in lines), default=0)
            self.check(not missing and not wrong and len(wanted) >= 3,
                       '%s: %s saw each of the %d checkpoints from %d to %d attested, with the id of its own set (revealed at most %d blocks after the checkpoint)%s%s'
                       % (what, node.name, len(wanted), first, last, late,
                          ', missing %s' % missing[:8] if missing else '', ', another id at %s' % wrong[:8] if wrong else ''))

    def same_attested(self, nodes, what):
        def agree():
            seen = [attested_of(n) for n in nodes]
            return seen[0] is not None and all(s == seen[0] for s in seen) and seen[0]
        try:
            a = wait('the same attested set', agree, limit=60)
            self.check(True, '%s: the state of %s names the same attested set: block %d, %s, revealed by block %d'
                       % (what, '/'.join(n.name for n in nodes), a[0], a[1][:16], a[2]))
        except Exception as e:
            self.check(False, '%s: %r: %s' % (what, e, [attested_of(n) for n in nodes]))

    def attested_join(self, name, source, peers, follow, what, at_once=None):
        """A node with an empty database joins from `source` with the id
        of the chain's first block and nothing else."""
        # (from a node that has the chain's first blocks: one that joined has not)
        genesis = follow.api().get_block_header(3)['previous']
        node = self.node(name, peers=[p.socket for p in peers])
        started = time.time()
        node.start(extra=['--delta-sync-from', source.socket, '--trusted-genesis', genesis])
        up = time.time() - started
        text = node.log_text()
        proof = re.search(r'Delta join: ATTESTED: the delta set at block (\d+) is ([0-9a-f]{64}); block (\d+) \S+ names it and is irreversible \(proven at block (\d+), (\d+) changes', text)
        line = self.joined_line(node)
        ok = bool(proof and line and line[2] == proof.group(1) and 'UNATTESTED' not in text)
        self.check(ok, '%s: %s, with an empty database and the id of block 2 alone, joins from %s by the attested set: %s'
                   % (what, name, source.name,
                      'the set at block %s (%s), named by block %s, proven irreversible at block %s through %s changes of the producers; at block %s in %s s, %s block deltas'
                      % (proof.group(1), proof.group(2)[:16], proof.group(3), proof.group(4), proof.group(5), line[0], line[1], line[5])
                      if ok else node.log_tail()))
        if ok:
            mine = set_ids(source).get(int(proof.group(1)))
            self.check(mine == proof.group(2), '%s: that set is the one %s made at that checkpoint' % (what, source.name))
            self.times.append(('%s: %s from %s' % (what, name, source.name), float(line[1]), up, int(line[4]) + int(line[6])))
        if at_once:
            at_once(node)
        self.follows(node, follow, what, blocks=8)
        return node

    def new_key(self, node):
        """A secp256k1 key the node makes and keeps: its claim. The key
        itself is read from the node's config file, where the node wrote
        it: the transactions that change the producers are signed with
        the producers' keys (`self.signers`)."""
        import psinode
        with node.api().post('/native/admin/keys', service='x-admin',
                             json={'service': psinode.verifier_for_key_type('secp256k1')}) as reply:
            reply.raise_for_status()
            claim = reply.json()[0]
        with open(os.path.join(node.dir, 'config')) as f:
            raws = re.findall(r'^key\s*=.*?rawData[\\"]+:[\\"]+([0-9A-Fa-f]+)', f.read(), re.M)
        key = psinode.PrivateKey(bytes.fromhex(raws[-1]))
        key.claim = lambda: {'service': claim['service'], 'rawData': bytes.fromhex(claim['rawData'])}
        self.signers[claim['rawData']] = key
        return claim

    def set_keyed(self, node, producers, signed_by):
        """setConsensus (BFT) signed with the keys of the claims `signed_by`."""
        return node.api().push_action('producers', 'producers', 'setConsensus',
                                      {'consensus': {'BftConsensus': {'producers': producers}}},
                                      keys=[self.signers[c['rawData']] for c in signed_by])

    def logged(self, nodes, pattern):
        """The lines of the nodes' logs that match."""
        found = []
        for node in nodes:
            found += ['%s: %s' % (node.name, line.strip()[-300:]) for line in node.log_text(this_start=False).splitlines() if re.search(pattern, line)]
        return found

    def phase_keys(self):
        print('--- keys: seven producers (BFT) with keys', flush=True)
        self.chain('keys')
        self.packages = ['Minimal', 'Explorer', 'TestUsers', 'AuthSig']
        a = self.node('a', producer=True)
        with open(os.path.join(a.dir, 'misbehave'), 'w') as out:
            out.write('')
        a.env['PSINODE_RS_TEST_DELTA_COMMIT'] = 'file:' + os.path.join(a.dir, 'misbehave')
        a.start()
        self.boot(a)
        producers = [a]
        for name in ['b', 'c', 'd', 'e', 'f', 'g']:
            node = self.node(name, producer=True, peers=[p.socket for p in producers])
            # How the node is to misbehave is read from a file each time
            # (nothing in it: it does not). g: it signs with the key of
            # its first commit, which until its key is changed is what
            # any producer does.
            word = os.path.join(node.dir, 'misbehave')
            with open(word, 'w') as out:
                out.write('old-key' if name == 'g' else '')
            node.env['PSINODE_RS_TEST_DELTA_COMMIT'] = 'file:' + word
            producers.append(node.start())
        f, g = producers[5], producers[6]
        wait('all at a\'s head', lambda: min(p.head()[0] for p in producers) >= a.head()[0] - 2, limit=300)
        self.load(a)
        self.signers = {}
        keys = {p.name: self.new_key(p) for p in producers}
        self.check(all(k['service'] == 'verify-k1' and len(k['rawData']) > 60 for k in keys.values()),
                   'each of the seven nodes made a secp256k1 key; the claims name verify-k1')
        auth = lambda names: [{'name': n, 'auth': keys[n]} for n in names]
        names = [p.name for p in producers]
        self.set_keyed(a, auth(['a', 'b', 'c']), [])
        wait('three producers', lambda: self.producers_are(a, ['a', 'b', 'c']), limit=240)
        self.set_keyed(a, auth(names), [keys[n] for n in ['a', 'b', 'c']])
        wait('seven producers', lambda: self.producers_are(a, names), limit=300)
        changed_at = a.head()[0]
        first = (changed_at + 2 * SPAN) // SPAN * SPAN + SPAN - 1
        wait('attested under seven', lambda: min((attested_of(p) or (0,))[0] for p in producers) >= first + 6 * SPAN, limit=400)
        last = min(attested_of(p)[0] for p in producers)
        self.every_checkpoint_attested(producers, first, last, 'seven producers with keys')
        self.same_attested(producers, 'seven producers with keys')
        committed = [p.name for p in producers if 'Delta commit: %s commits' % p.name in p.log_text()]
        self.check(committed == names, 'every producer committed: %s' % committed)
        dropped = self.logged(producers, r'A delta commit of .* is dropped')
        self.check(not dropped, 'no commit was dropped while every producer signed with its key%s' % (': ' + dropped[0] if dropped else ''))

        # the eighth node: the proof is checked against the keys
        # (right after it joined it has nothing to give: it has not the
        # blocks after the set it took)
        genesis = a.api().get_block_header(3)['previous']

        def early(h):
            self.refused(self.node('x-early', peers=[h.socket]), ['--delta-sync-from', h.socket, '--trusted-genesis', genesis],
                         ['has no attested delta set it can prove', 'Nothing was applied'])
        h = self.attested_join('h', producers[4], producers, a, 'keys', at_once=early)
        # and one that joins from the eighth alone
        self.can_give(h, attested_of(h)[0])
        i = self.attested_join('i', h, [h], a, 'keys, from the node that joined')

        # forged proofs, from a node that is no producer
        for how, words in [('bad-signature', ['the proof of the attested delta set is refused', 'Nothing was applied']),
                           ('other-set', ['the proof of the attested delta set is refused', 'Nothing was applied'])]:
            h.stop()
            h.start(env={'PSINODE_RS_TEST_DELTA_PROOF': how})
            wait('h has a head', lambda: h.head()[0] > 0, limit=60)
            x = self.node('x-' + how, peers=[h.socket])
            genesis = a.api().get_block_header(3)['previous']
            self.refused(x, ['--delta-sync-from', h.socket, '--trusted-genesis', genesis], words)
            merged = os.path.join(x.dir, 'state', 'state-deltas', 'merged')
            self.check(not os.path.exists(merged) or not os.listdir(merged), 'keys: the joiner given a forged proof (%s) took no delta' % how)
        h.stop()
        h.start()

        # g's key is changed; g goes on signing its commits with the old one
        old = keys['g']
        before = dict(keys)
        keys['g'] = self.new_key(g)
        at = a.head()[0]
        self.set_keyed(a, auth(names), [before[n] for n in names])
        try:
            lines = wait('a commit of g is dropped', lambda: self.logged(producers[:6], r'A delta commit of g for block \d+ is dropped'), limit=400)
            self.check('does not verify' in lines[-1], 'keys: after g\'s key was changed (block %d on), a commit g signed with the key it had before is dropped by a leader: %s'
                       % (at, lines[-1]))
        except Exception as e:
            self.check(False, 'keys: no commit of g with its old key was dropped: %r' % e)
        at = attested_of(a)[0]
        wait('attested without g\'s commits', lambda: min((attested_of(p) or (0,))[0] for p in producers[:6]) >= at + 4 * SPAN, limit=400)
        open_commits = unix_get(a.socket, ATTESTED, timeout=10)['commits']
        self.check(True, 'keys: attesting goes on by the other six: the set at block %d; g is in none of the %d open commits: %s'
                   % (attested_of(a)[0], len(open_commits), not any(c['producer'] == 'g' for c in open_commits)))
        self.check(not any(c['producer'] == 'g' for c in open_commits), 'keys: no commit of g with its old key is in the state')
        self.check(old != keys['g'], 'keys: (the two keys of g differ)')

        # The leader signs its commits wrongly and includes them in the
        # blocks it makes, unchecked. (Under BFT one producer makes the
        # blocks until the view changes, so it must be that one.)
        leader_name = a.api().get_block_header(a.head()[0])['producer']
        leader = [p for p in producers if p.name == leader_name]
        self.check(bool(leader), 'keys: the leader is %s' % leader_name)
        bad = leader[0] if leader else None
        if bad is not None:
            others = [p for p in producers if p is not bad]
            # (the block is refused for the first wrongly signed commit
            # in it: the leader's own, or one of g that it held unchecked)
            pattern = r'delta commit of \w+ for block \d+: its signature does not verify'
            refused = lambda: [line for line in self.logged(others, pattern) if 'is dropped' not in line]
            had = len(refused())
            with open(os.path.join(bad.dir, 'misbehave'), 'w') as out:
                out.write('bad-signature-in-block')
            try:
                lines = wait('a block of the leader is refused', lambda: refused()[had:], limit=120)
                self.check(True, 'keys: a block that %s, the leader, made with wrongly signed commits in it, unchecked, is refused by the others (%d lines): %s'
                           % (bad.name, len(lines), lines[0]))
            except Exception as e:
                self.check(False, 'keys: no block of %s with a wrongly signed commit was refused: %r' % (bad.name, e))
            with open(os.path.join(bad.dir, 'misbehave'), 'w') as out:
                out.write('')
            at = max((attested_of(p) or (0,))[0] for p in others)
            wait('attested after it', lambda: min((attested_of(p) or (0,))[0] for p in others) >= at + 3 * SPAN, limit=400)
            seen = others[0]
            self.check(True, 'keys: after it attesting goes on: the set at block %d; the producer of the head is %s'
                       % (attested_of(seen)[0], seen.api().get_block_header(seen.head()[0])['producer']))
            wait('%s is with the others again' % bad.name, lambda: bad.head()[0] >= seen.head()[0] - 2, limit=300)
            self.check(same_state(seen, bad), 'keys: %s, signing rightly again, has the state of the others' % bad.name)
        self.follows(i, a, 'keys, at the end', blocks=4)
        self.end_load()
        self.stop_all()

    def can_give(self, node, joined_at):
        """Waits until `node`, which joined at the set of `joined_at`, has
        a proven set of its own to give: one after the block it began to
        run at."""
        # (what counts is the node's own record with its proof: a node that
        # does not vote learns what is irreversible later than the state says)
        def has():
            try:
                return unix_get(node.socket, '/native/admin/rs/delta-set-proof/newest', timeout=10, raw=True) is not None
            except Exception:
                return False
        wait('%s has a set of its own to give' % node.name, has, limit=300)

    def wrong_genesis(self, name, source, what):
        node = self.node(name, peers=[source.socket])
        self.refused(node, ['--delta-sync-from', source.socket, '--trusted-genesis', 'ab' * 32],
                     ['the proof of the attested delta set is refused', "not at the chain's first block", 'Nothing was applied'])
        merged = os.path.join(node.dir, 'state', 'state-deltas', 'merged')
        self.check(not os.path.exists(merged) or not os.listdir(merged), '%s: %s took no delta' % (what, name))

    def phase_one(self):
        print('--- one: one producer', flush=True)
        self.chain('one')
        a = self.node('a', producer=True).start()
        self.boot(a)
        b = self.node('b', peers=[a.socket]).start()
        self.load(a)
        first = wait('a first attested set', lambda: attested_of(a), limit=240)[0]
        wait('ten more', lambda: attested_of(a)[0] >= first + 10 * SPAN, limit=240)
        last = attested_of(a)[0]
        wait('b has it', lambda: (attested_of(b) or (0,))[0] >= last, limit=120)
        self.every_checkpoint_attested([a, b], first, last, 'one producer')
        self.same_attested([a, b], 'one producer')
        self.check('Delta commit: a commits' in a.log_text() and 'Delta commit:' not in b.log_text(),
                   'a committed and b, which is not a producer, did not')
        self.check(same_state(a, b), 'a and b have the same state')
        j = self.attested_join('j', a, [a], a, 'one producer')
        k = self.attested_join('k', b, [a, b], a, 'one producer, from the node that follows')
        self.wrong_genesis('w', a, 'one producer')
        # a chain of joins: m from k alone, which joined from b
        self.can_give(k, attested_of(k)[0])
        m = self.attested_join('m', k, [k], a, 'one producer, from the node that joined')
        # the fallback: u joined by --trusted-head and has no proof to give
        u = self.node('u', peers=[a.socket])
        u.start(extra=self.join_options(a, self.trusted_of(a, back=3)))
        self.follows(u, a, 'u, by --trusted-head', blocks=4)
        genesis = a.api().get_block_header(3)['previous']
        x = self.node('x', peers=[u.socket])
        self.refused(x, ['--delta-sync-from', u.socket, '--trusted-genesis', genesis],
                     ['has no attested delta set it can prove', 'Nothing was applied'])
        v = self.node('v', peers=[a.socket, u.socket])
        v.start(extra=['--delta-sync-from', u.socket, '--trusted-genesis', genesis, '--trusted-head', self.trusted_of(u, back=3)[1]])
        text = v.log_text()
        line = self.joined_line(v)
        self.check('has no attested delta set it can prove: trusted-head is used' in text and 'UNATTESTED' in text and line is not None and line[2] != '',
                   'the fallback: v, given --trusted-genesis and --trusted-head, joins from u, which has no proof, by --trusted-head and says so: %s'
                   % ('the set at block %s, at block %s' % (line[2], line[0]) if line else v.log_tail()))
        self.follows(v, a, 'the fallback', blocks=4)
        at = attested_of(a)[0]
        wait('attested after the joins', lambda: min((attested_of(n) or (0,))[0] for n in [a, b, j, k, m]) >= at + 3 * SPAN, limit=240)
        self.same_attested([a, b, j, k, m], 'after the joins')
        self.end_load()
        self.stop_all()

    def phase_seven(self):
        print('--- seven: three, then seven producers (BFT)', flush=True)
        self.chain('seven')
        a = self.node('a', producer=True).start()
        self.boot(a)
        producers = [a]
        for name in ['b', 'c', 'd', 'e', 'f', 'g']:
            producers.append(self.node(name, producer=True, peers=[p.socket for p in producers]).start())
        wait('all at a\'s head', lambda: min(p.head()[0] for p in producers) >= a.head()[0] - 2, limit=300)
        self.load(a)
        a.api().set_producers(['a', 'b', 'c'], 'bft')
        wait('three producers', lambda: self.producers_are(a, ['a', 'b', 'c']), limit=240)
        three_at = a.head()[0]
        wait('attested under three', lambda: (attested_of(a) or (0,))[0] >= three_at + 3 * SPAN, limit=240)
        self.check(True, 'three producers (BFT) from block %d or before: the set at block %d is attested' % (three_at, attested_of(a)[0]))
        names = [p.name for p in producers]
        a.api().set_producers(names, 'bft')
        wait('seven producers', lambda: self.producers_are(a, names), limit=300)
        changed_at = a.head()[0]
        self.check(True, 'the producers are a to g (BFT) from block %d or before' % changed_at)
        # (the first checkpoint that is surely after the change)
        first = (changed_at + 2 * SPAN) // SPAN * SPAN + SPAN - 1
        before = self.transfers[0]
        wait('attested under seven', lambda: min((attested_of(p) or (0,))[0] for p in producers) >= first + 10 * SPAN, limit=400)
        last = min(attested_of(p)[0] for p in producers)
        self.every_checkpoint_attested(producers, first, last, 'seven producers')
        self.same_attested(producers, 'seven producers')
        self.check(self.transfers[0] > before, '%d transfers were applied meanwhile' % (self.transfers[0] - before))
        self.same_sets(producers, 'the seven producers', least=10)
        committed = [p.name for p in producers if 'Delta commit: %s commits' % p.name in p.log_text()]
        self.check(committed == names, 'every producer committed: %s' % committed)

        # an eighth node, which trusts the chain's first block alone
        before = self.transfers[0]
        h = self.attested_join('h', producers[4], producers, a, 'seven producers')
        self.check(same_state(producers[6], h), 'and h has g\'s state')
        self.wrong_genesis('w', producers[2], 'seven producers')
        at = attested_of(a)[0]
        wait('attested after the join', lambda: min((attested_of(n) or (0,))[0] for n in producers + [h]) >= at + 3 * SPAN, limit=300)
        self.same_attested(producers + [h], 'after h joined')
        self.same_sets(producers + [h], 'the seven producers and h, since h joined', least=3, since=at)
        self.check(self.transfers[0] > before, '%d transfers were applied while h joined and followed' % (self.transfers[0] - before))

        # six of seven
        producers[6].stop()
        at = attested_of(a)[0]
        wait('attested with six', lambda: min((attested_of(p) or (0,))[0] for p in producers[:6]) >= at + 4 * SPAN, limit=300)
        self.check(True, 'with g stopped (six of seven) attesting goes on: the set at block %d' % attested_of(a)[0])
        # all seven again
        producers[6].start()
        at = attested_of(a)[0]
        wait('g attests again', lambda: (attested_of(producers[6]) or (0,))[0] >= at + 3 * SPAN, limit=300)
        self.same_attested(producers, 'with g back')
        self.check(same_state(a, producers[6]), 'a and g have the same state')
        self.end_load()
        self.stop_all()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True)
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--work', required=True)
    parser.add_argument('--phases', default='one,seven,keys')
    parser.add_argument('--pythonpath', default=os.path.join(ROOT, 'external', 'psio', 'python', 'src'),
                        help="where PSIO's Python package is")
    parser.add_argument('--rate', type=int, default=3000000)
    args = parser.parse_args()
    args.build = os.path.abspath(args.build)
    args.psinode_rs = os.path.abspath(args.psinode_rs)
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
        for name, run in [('one', live.phase_one), ('seven', live.phase_seven), ('keys', live.phase_keys)]:
            if name not in phases:
                continue
            try:
                run()
            except Exception as e:
                live.check(False, 'the run (%s): %r' % (name, e))
            finally:
                live.stop_all()
    finally:
        live.stop_all()
    if live.times:
        print('join times (what; the join itself; from the start of the process to its first answer; bytes of deltas taken):')
        for what, join, up, size in live.times:
            print('      %-60s %6.2f s %6.1f s %12d' % (what, join, up, size))
    print('FAILED: %d' % len(live.failures) if live.failures else 'PASSED')
    sys.exit(1 if live.failures else 0)


if __name__ == '__main__':
    main()
