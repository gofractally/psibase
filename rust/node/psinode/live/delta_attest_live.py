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

  delta_attest_live.py --build <cmake build dir> --psinode-rs <binary> --work <empty dir> [--phases one,seven]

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

    def attested_join(self, name, source, peers, follow, what):
        """A node with an empty database joins from `source` with the id
        of the chain's first block and nothing else."""
        genesis = source.api().get_block_header(3)['previous']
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
        self.follows(node, follow, what, blocks=8)
        return node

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
        at = attested_of(a)[0]
        wait('attested after the joins', lambda: min((attested_of(n) or (0,))[0] for n in [a, b, j, k]) >= at + 3 * SPAN, limit=240)
        self.same_attested([a, b, j, k], 'after the joins')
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
    parser.add_argument('--phases', default='one,seven')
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
        for name, run in [('one', live.phase_one), ('seven', live.phase_seven)]:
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
