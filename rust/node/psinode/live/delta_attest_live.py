#!/usr/bin/env python3
"""Live proof of attesting delta sets
(doc/consensus/delta-set-attestation.md, section 3): real psinoder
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

  rotate three CFT producers (--rotate-producers, --rotate-algorithm)
         that sign with keys of their own, and one of them takes
         another key (its own takeKey: a producer takes one at most
         once a day, and no action changes every key at once any more,
         as gofractally/psibase#2496 ran it): every checkpoint around
         the change is attested on every node, but those whose own
         block is within the change (C9), which the leaders' logs name.
         A producer whose commit was not in the chain when its key
         changed signs it again

  stopall seven BFT producers are stopped cleanly, the leader second to
         last, and started again (gofractally/psibase#2479,
         doc/consensus/leaving.md section 3): the leader's leave moves no
         producer by itself, all seven come back in one term and none is
         ahead of the network

  delta_attest_live.py --build <cmake build dir> --psinoder <binary> --work <empty dir> [--phases one,seven,keys,prune,prune7,rotate,stopall]

Nothing listens on TCP. The interpreter needs the modules of
programs/psinode/tests/requirements.txt.
"""
import argparse
import hashlib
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
from state_deltas_live import same_state, unix_get, wait  # noqa: E402
from state_delta_merge_live import deltas_dir, sets_of, the_set  # noqa: E402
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

    def unfinished_attested_join(self, name, source, follow, what):
        """A join from the attested set that is killed inside the block
        deltas after the set: the database is refused without the option,
        refused with the id of another chain's first block, and continued
        with the options it began with."""
        genesis = follow.api().get_block_header(3)['previous']
        node = self.node(name, peers=[source.socket])
        options = ['--delta-sync-from', source.socket, '--trusted-genesis', genesis]
        env = {'PSINODE_RS_TEST_DELTA_JOIN_BATCH': '1'}
        killed = self.kill_at(node, 'tail', options, env=env)
        mark = os.path.join(node.dir, 'join-unfinished')
        self.check(killed and os.path.exists(mark), '%s: %s is killed (SIGKILL) inside the block deltas after the attested set; its database has the mark %s'
                   % (what, name, mark))
        self.refused(node, [], [delta_join_live.JOIN_UNFINISHED])
        other = genesis[:-2] + ('00' if genesis[-2:] != '00' else '01')
        self.refused(node, ['--delta-sync-from', source.socket, '--trusted-genesis', other],
                     ['this database holds a join by deltas that did not finish, and it is not of the chain the options name'])
        self.check(os.path.exists(mark), '%s: the mark is still there after the two refusals' % what)
        node.start(extra=options, env=env)
        text = node.log_text()
        self.check('this database holds a join that did not finish: it is continued. ATTESTED' in text and not os.path.exists(mark),
                   '%s: started again with the options it began with, the join is continued from the proof it kept and the mark is gone: %s'
                   % (what, ' | '.join(l.split('Delta join: ')[1][:110] for l in text.splitlines() if 'Delta join' in l)[-460:]))
        self.follows(node, follow, what, blocks=6)
        return node

    def new_key(self, node):
        """A secp256k1 key the node makes and keeps, as the node answers
        it: the word of the key's type (the name of the type's checker
        account) and the key's bytes. No claim: a claim is formed of it
        with the hash of the code that account holds on the chain
        (psinode.producer_claim). The key itself is read from the node's
        config file, where the node wrote it: the transactions that
        change the producers are signed with the producers' keys
        (`self.signers`)."""
        import psinode
        with node.api().post('/native/admin/keys', service='x-admin',
                             json={'service': psinode.verifier_for_key_type('secp256k1')}) as reply:
            reply.raise_for_status()
            held = reply.json()[0]
        with open(os.path.join(node.dir, 'config')) as f:
            raws = re.findall(r'^key\s*=.*?rawData[\\"]+:[\\"]+([0-9A-Fa-f]+)', f.read(), re.M)
        key = psinode.PrivateKey(bytes.fromhex(raws[-1]))
        # A transaction signed with this key claims the key's bytes AS THE
        # NODE GAVE THEM, checked by the code of the account the node named.
        # (The signer asks a key for exactly these two, and reads the hash
        # of that account's code from the node when it signs:
        # psinode.key_claim.)
        public = bytes.fromhex(held['rawData'])
        key.spki_der = lambda: public
        key.verifier = held['service']
        self.signers[held['rawData']] = key
        return held

    def proof_of_possession(self, a, b, keys):
        """POST /native/admin/keys/prove: a node proves that it holds the
        key of a claim, for an account
        (doc/consensus/vectors/candidate-key.json has the digest's form;
        that the verify service takes such a proof is the test
        consensus_sim/candidate_key.rs)."""
        import psibase
        import psinode
        def ask(node, account, claim):
            with node.api().post('/native/admin/keys/prove', service='x-admin',
                                 json={'account': account, 'claim': claim}) as reply:
                return reply.status_code, (reply.json() if reply.status_code == 200 else reply.text)
        # The claims of the two keys: each names the code that checks the
        # key by the hash the chain's node gives for it now, all 32 bytes
        checkers = a.api().checkers()
        claim = psinode.producer_claim(checkers, keys['a'])
        of_b = psinode.producer_claim(checkers, keys['b'])
        status, first = ask(a, 'alice', claim)
        raw = bytes.fromhex(claim['rawData'])
        code_hash = bytes.fromhex(claim['verifier'])
        # PSSZ of {verifier, rawData}: the size of the fixed part, the 32
        # bytes of the hash, the place of the bytes, the bytes
        packed = (36).to_bytes(4, 'little') + code_hash + (36).to_bytes(4, 'little') + raw
        digest = hashlib.sha256(b'psibase:candidate-key:v1'
                                + psibase.AccountNumber.parse('alice').value.to_bytes(8, 'little') + packed).hexdigest()
        # The claim in the answer is compared as bytes: the node writes the
        # hash and the key in its own hex, which is in capitals, and the
        # claim asked with has the hash in small letters
        answered = first['claim'] if status == 200 else {}
        same_claim = (set(answered) == {'verifier', 'rawData'}
                      and bytes.fromhex(answered['verifier']) == code_hash
                      and bytes.fromhex(answered['rawData']) == raw)
        self.check(status == 200 and first['digest'].lower() == digest and len(first['proof']) == 128
                   and first['account'] == 'alice' and same_claim,
                   'keys: a proves that it holds its key, for alice: the digest is of the tag, the account and the claim: %s %s'
                   % (status, str(first)[:200]))
        again = ask(a, 'alice', claim)[1]
        other = ask(a, 'bob', claim)[1]
        self.check(again == first and other['digest'] != first['digest'] and other['proof'] != first['proof'],
                   'keys: asked again the proof is the same; for another account it is another')
        status, text = ask(a, 'alice', of_b)
        self.check(status == 404 and 'this node holds no key for that claim' in text,
                   'keys: a is asked to prove the key of b: %s %s' % (status, text[:100]))
        status, text = ask(b, 'alice', of_b)
        self.check(status == 200, 'keys: b proves its own: %s' % status)

    def set_keyed(self, node, producers, signed_by, algorithm='BftConsensus'):
        """The producers `producers`, each with its key, by the producers'
        own acts (psinode.py, set_producers), signed with the producers'
        keys `signed_by`. Each producer registers its key as a
        candidate, with the proof of the node that holds it; a producer
        in force takes a new key itself, alone (takeKey: one producer at
        a time, and each at most once a day); the set is the decision of
        the producers in force."""
        return node.api().set_producers(producers, 'bft' if algorithm == 'BftConsensus' else 'cft',
                                        provers=[n.api() for n in self.nodes if n.running()],
                                        keys=[self.signers[held['rawData']] for held in signed_by])

    def phase_rotate(self):
        algorithm = self.args.rotate_algorithm
        names = ['a', 'b', 'c', 'd', 'e', 'f', 'g'][:self.args.rotate_producers]
        if len(names) < 2:
            # (a took its one key of the day where the set got its keys)
            raise ValueError('rotate needs two producers or more: the key that changes is another producer\'s than a\'s')
        what = 'rotate (%d, %s)' % (len(names), algorithm)
        self.chain('rotate')
        self.packages = ['Minimal', 'Explorer', 'TestUsers', 'AuthSig']
        a = self.node('a', producer=True)
        a.start()
        self.boot(a)
        producers = [a]
        for name in names[1:]:
            producers.append(self.node(name, producer=True, peers=[q.socket for q in producers]).start())
        wait("all at a's head", lambda: min(q.head()[0] for q in producers) >= a.head()[0] - 2, limit=300)
        self.load(a)
        self.signers = {}
        keys = {q.name: self.new_key(q) for q in producers}
        self.set_keyed(a, [{'name': n, 'auth': keys[n]} for n in names], [], algorithm)
        wait('the producers', lambda: self.producers_are(a, names), limit=300)
        keyed_at = a.head()[0]
        wait('attested under the first keys',
             lambda: min((attested_of(q) or (0,))[0] for q in producers) >= keyed_at + 5 * SPAN, limit=400)
        # ONE KEY CHANGES, the second producer's. A producer takes a key
        # of its own at most once a day (takeKey) and nothing else gives
        # a seated producer another key: a took its first above, and the
        # others were seated with theirs by the set, which is no taking.
        # So the change here is one producer's own takeKey, which is one
        # change of consensus, as the checks below expect. (What this no
        # longer runs: every producer's key changed in one change,
        # gofractally/psibase#2496. No action makes that change any more.)
        new = dict(keys)
        new[names[1]] = self.new_key(producers[1])
        asked = a.head()[0]
        producers_new = [{'name': n, 'auth': new[n]} for n in names]
        signed = [self.signers[keys[n]['rawData']] for n in names]
        if self.args.rotate_push_at is not None:
            # (to place the change against the checkpoints: the block
            # that announces it is the next one or the one after)
            wait('the head to push at', lambda: a.head()[0] % SPAN == self.args.rotate_push_at % SPAN, limit=30)
        pushed_at = a.head()[0]
        a.api().set_producers(producers_new, 'bft' if algorithm == 'BftConsensus' else 'cft',
                              provers=[q.api() for q in producers], keys=signed)
        pushed = a.head()[0]
        wait('blocks after the change', lambda: a.head()[0] >= pushed + 12 * SPAN, limit=400)
        first = (asked - 3 * SPAN) // SPAN * SPAN + SPAN - 1
        last = (pushed + 8 * SPAN) // SPAN * SPAN + SPAN - 1
        wanted = list(range(first, last + 1, SPAN))
        try:
            wait('the last checkpoint', lambda: all(last in attested_lines(q) for q in producers), limit=120)
        except Exception:
            pass
        left_out = re.compile(r'Delta commits for block (\d+) are left out of this node\'s blocks .* a change of the producers that began at block (\d+)')
        within = {}
        for line in self.logged(producers, left_out.pattern):
            found = left_out.search(line)
            if int(found.group(1)) >= first:
                within[int(found.group(1))] = int(found.group(2))
        for q in producers:
            lines = attested_lines(q)
            missing = [c for c in wanted if c not in lines]
            self.check(missing == sorted(c for c in within if first <= c <= last) and len(missing) <= 2,
                       '%s: %s saw each of the %d checkpoints from %d to %d attested but those within the change of the keys (%s); not attested: %s'
                       % (what, q.name, len(wanted), first, last,
                          ', '.join('%d, in the change begun at block %d' % (c, within[c]) for c in sorted(within)) or 'none',
                          missing or 'none'))
        self.check(all(pushed_at < begun <= c < begun + SPAN for c, begun in within.items()) and len(within) <= 1,
                   '%s: the key was taken at head %d; the checkpoints within the change, whose commits the leaders left out and said so (checkpoint, the block that announced the change): %s'
                   % (what, pushed_at, sorted(within.items()) or 'none: no checkpoint was within it'))
        again = self.logged(producers, r'signs its commit to its set at block \d+ again')
        replaced = self.logged(producers, r'held under the key it had is replaced')
        dropped = self.logged(producers, r'A delta commit of \S+ for block \d+ is dropped')
        print('      %s: commits signed again: %d line(s); held commits replaced: %d; commits dropped on arrival: %d'
              % (what, len(again), len(replaced), len(dropped)))
        for line in again + dropped[:6]:
            print('        ' + line)
        self.same_attested(producers, what)

    def phase_stopall(self):
        print('--- stopall: seven BFT producers stopped one by one, the leader second to last', flush=True)
        self.chain('stopall')
        a = self.node('a', producer=True).start()
        self.boot(a)
        producers = [a]
        for name in ['b', 'c', 'd', 'e', 'f', 'g']:
            producers.append(self.node(name, producer=True, peers=[p.socket for p in producers]).start())
        wait("all at a's head", lambda: min(p.head()[0] for p in producers) >= a.head()[0] - 2, limit=300)
        a.api().set_producers(['a', 'b', 'c'], 'bft')
        wait('three producers', lambda: self.producers_are(a, ['a', 'b', 'c']), limit=240)
        names = [p.name for p in producers]
        a.api().set_producers(names, 'bft')
        wait('seven producers', lambda: self.producers_are(a, names), limit=300)
        at = a.head()[0]
        wait('blocks under seven', lambda: min(p.status()['irreversible']['blockNum'] for p in producers) >= at + 8, limit=120)
        for round in range(self.args.stopall_rounds):
            what = 'stopall, round %d' % (round + 1)
            up = [p for p in producers if p.running()]
            terms = {p.name: p.status()['term'] for p in up}
            head = up[0].head()[0]
            leader_name = up[0].api().get_block_header(head)['producer']
            leader = [p for p in producers if p.name == leader_name][0]
            last = [p for p in producers if p is not leader][-1]
            first = [p for p in producers if p is not leader and p is not last]
            self.check(len(set(terms.values())) == 1 and len(up) == 7,
                       '%s: before the stop all seven are in term %s; the leader is %s' % (what, sorted(set(terms.values())), leader_name))
            # (quickly: within the 10 s of the view timer, as an operator's
            # script stops a network)
            for p in first:
                p.child.terminate()
            for p in first:
                p.stop()
            leader.stop()
            time.sleep(0.5)
            still = last.status()
            last.stop()
            said = self.logged([leader], r'are not told that term') + self.logged([last], r'is leaving: not acted on')
            self.check(still['term'] == terms[last.name] and bool(said),
                       '%s: %s stopped with %s alone up; %s stayed in term %d. %s'
                       % (what, leader_name, last.name, last.name, still['term'], said[-1] if said else 'NO LINE'))
            for i, p in enumerate(producers):
                p.spawn(peers=[q.socket for q in producers[:i]] if i else [q.socket for q in producers[1:]])
            for p in producers:
                wait('%s answers' % p.name, lambda: p.status() is not None, limit=240)
            before = max(p.head()[0] for p in producers)
            wait('blocks after the start', lambda: min(p.status()['irreversible']['blockNum'] for p in producers) >= before + 10, limit=240)
            now = {p.name: (p.status()['term'], p.status()['termAhead']) for p in producers}
            self.check(len(set(t for t, _ in now.values())) == 1 and all(ahead is None for _, ahead in now.values()),
                       '%s: after the start all seven are in one term and none is ahead of the network (term, termAhead): %s; irreversible %d'
                       % (what, now, min(p.status()['irreversible']['blockNum'] for p in producers)))
            warned = self.logged(producers, r'can prepare and commit nothing')
            self.check(not warned, '%s: no producer said it signs nothing%s' % (what, ': ' + warned[0] if warned else ''))

    def logged(self, nodes, pattern):
        """The lines of the nodes' logs that match."""
        found = []
        for node in nodes:
            found += ['%s: %s' % (node.name, line.strip()[-300:]) for line in node.log_text(this_start=False).splitlines() if re.search(pattern, line)]
        return found

    def keyed_seven(self, name, first_words=None, env=None):
        """A chain of seven BFT producers a to g, each with a secp256k1
        key of its own. `first_words`: what a node's `misbehave` file
        says at first (name -> word). `env`: more of a node's
        environment (name -> dict). (producers, keys, the first
        checkpoint that is surely after the change)"""
        first_words = first_words or {}
        env = env or {}
        self.chain(name)
        self.packages = ['Minimal', 'Explorer', 'TestUsers', 'AuthSig']
        a = self.node('a', producer=True)
        a.env.update(env.get('a', {}))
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
                out.write(first_words.get(name, ''))
            node.env['PSINODE_RS_TEST_DELTA_COMMIT'] = 'file:' + word
            node.env.update(env.get(name, {}))
            producers.append(node.start())
        wait('all at a\'s head', lambda: min(p.head()[0] for p in producers) >= a.head()[0] - 2, limit=300)
        self.load(a)
        self.signers = {}
        keys = {p.name: self.new_key(p) for p in producers}
        self.check(all(k['service'] == 'verify-k1' and len(k['rawData']) > 60 for k in keys.values()),
                   'each of the seven nodes made a secp256k1 key; its type is named verify-k1')
        self.proof_of_possession(a, producers[1], keys)
        auth = lambda names: [{'name': n, 'auth': keys[n]} for n in names]
        names = [p.name for p in producers]
        self.set_keyed(a, auth(['a', 'b', 'c']), [])
        wait('three producers', lambda: self.producers_are(a, ['a', 'b', 'c']), limit=240)
        self.set_keyed(a, auth(names), [keys[n] for n in ['a', 'b', 'c']])
        wait('seven producers', lambda: self.producers_are(a, names), limit=300)
        changed_at = a.head()[0]
        return producers, keys, (changed_at + 2 * SPAN) // SPAN * SPAN + SPAN - 1

    def phase_keys(self):
        print('--- keys: seven producers (BFT) with keys', flush=True)
        producers, keys, first = self.keyed_seven('keys', first_words={'g': 'old-key'})
        a, f, g = producers[0], producers[5], producers[6]
        names = [p.name for p in producers]
        auth = lambda names: [{'name': n, 'auth': keys[n]} for n in names]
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
        # A peer that is no producer floods the producers with made-up
        # commits in each producer's name for the block numbers around the
        # head (the next checkpoints are among them), commits of accounts
        # that are no producers, and made-up ids of sets (messages 48 and
        # 49 are not signed). Attesting goes on, and what every node holds
        # stays bounded: at most 16 commits a producer, the ids of 16
        # checkpoints.
        held_of = lambda node: unix_get(node.socket, ATTESTED, timeout=10)['held']
        z = self.node('z', peers=[p.socket for p in producers[:3]])
        z.env['PSINODE_RS_TEST_DELTA_COMMIT'] = 'flood'
        z.start()
        try:
            wait('z floods', lambda: 'this node floods its' in z.log_text(), limit=300)
            wait('z is at the head', lambda: z.head()[0] >= a.head()[0] - 2, limit=600)
            junk = lambda: len(self.logged(producers[:3], r'A delta commit of [a-f] for block \d+ is dropped'))
            had = junk()
            at = max((attested_of(p) or (0,))[0] for p in producers)
            wait('attested under the flood', lambda: min((attested_of(p) or (0,))[0] for p in producers) >= at + 4 * SPAN, limit=600)
            held = {n.name: held_of(n) for n in producers + [h, i]}
            self.check(junk() > had + 20, 'keys: the producers z is connected to dropped made-up commits in the producers\' names (%d log lines, one a producer a block)' % (junk() - had))
            self.check(True, 'keys: while z floods the producers with made-up commits and ids, attesting goes on: the set at block %d (it was %d)'
                       % (min(attested_of(p)[0] for p in producers), at))
            self.check(all(v['commits'] <= 16 * 7 and v['sets'] <= 16 * 7 for v in held.values()),
                       'keys: what each node holds stays bounded under the flood: %s'
                       % ', '.join('%s %d commits %d ids' % (n, v['commits'], v['sets']) for n, v in sorted(held.items())))
            self.same_attested(producers, 'under the flood')
        except Exception as e:
            self.check(False, 'keys: attesting under a flood of made-up commits and ids: %r' % e)
        z.stop()
        # state-deltas.md, section 12: a node started with other merge
        # parameters than its files were made with refuses to start; and a
        # node whose merge thread ends by itself stops.
        z.env.pop('PSINODE_RS_TEST_DELTA_COMMIT')
        self.refused(z, [], ['this node\'s merged deltas were made with fan-out %d' % delta_join_live.FAN_OUT],
                     env={'PSINODE_RS_STATE_DELTA_MERGE': '%d,%d,%d' % (delta_join_live.FAN_OUT + 1, delta_join_live.LOWEST_LEVEL, self.args.rate)})
        self.check('The merge thread has stopped' not in z.log_text(), 'keys: (the refusal is the start\'s own, not a line of a thread)')
        self.refused(z, [], ['Stopping: the merge thread has stopped, and a node does not run without it'],
                     env={'PSINODE_RS_TEST_STATE_DELTA_MERGE_FAILS': '1'})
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
        q = self.unfinished_attested_join('q', a, a, 'one producer, a join that did not finish')
        q.stop()
        self.nodes.remove(q)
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

    # ---- removing the files an attested set has replaced ----
    def on_disk(self, node):
        """(bytes in the node's merged deltas, how many, how many blocks'
        deltas, the checkpoints of the sets it keeps)"""
        d = deltas_dir(node)

        def sized(directory):
            total = count = 0
            try:
                for f in os.listdir(directory):
                    if f.endswith('.delta'):
                        try:
                            total += os.path.getsize(os.path.join(directory, f))
                            count += 1
                        except OSError:
                            pass
            except OSError:
                pass
            return total, count
        merged, blocks = sized(os.path.join(d, 'merged')), sized(d)
        try:
            kept = sorted(int(f[:8], 16) for f in os.listdir(os.path.join(d, 'sets')) if f.endswith('.state'))
        except OSError:
            kept = []
        return merged[0], merged[1], blocks[1], kept

    def names_on_disk(self, node):
        d = deltas_dir(node)
        names = set()
        for sub in ['', 'merged', 'sets']:
            try:
                names |= set(os.path.join(sub, f) for f in os.listdir(os.path.join(d, sub)) if '.partial' not in f and '-partial' not in f)
            except OSError:
                pass
        return names

    def files_of(self, node):
        return unix_get(node.socket, ATTESTED, timeout=10)['files']

    def held_to_their_names(self, node, what, attested=None, unnamed=None):
        """Every file the sets `node` keeps name is read and is what its
        name says (psinoder-delta-merge --check); the attested set is
        among them with the attested id."""
        tool = os.path.join(os.path.dirname(self.args.psinoder), 'psinoder-delta-merge')
        for _ in range(4):
            # (asked first: the set that is attested now is kept from now on)
            now = attested or (attested_of(node) if node.running() else None)
            r = subprocess.run([tool, '--check', deltas_dir(node)], capture_output=True, text=True, timeout=600)
            if r.returncode == 0:
                break
            # (a running node removes files while they are read)
            time.sleep(1)
        sets = {int(l.split()[1]): (l.split()[2], int(l.split()[4])) for l in r.stdout.splitlines() if l.startswith('set ')}
        loose = [int(l.split()[1]) for l in r.stdout.splitlines() if l.startswith('unnamed ')]
        ok = r.returncode == 0 and bool(sets) and (now is None or sets.get(now[0], ('',))[0] == now[1]) and (unnamed is None or loose == [unnamed])
        self.check(ok, '%s: every file the %d sets %s keeps name (blocks %s to %s) is there and is of its id and size%s; %s merged deltas that nothing names%s'
                   % (what, len(sets), node.name, min(sets, default='-'), max(sets, default='-'),
                      '' if now is None else '; the attested set, at block %d, is among them with the attested id' % now[0],
                      loose[0] if loose else '?', '' if r.returncode == 0 else ': ' + r.stderr.strip()[-300:]))
        return sets

    def curve(self, nodes, seconds=None):
        """Samples what the nodes hold, every 4 s, until told to stop."""
        rows = []
        stop = threading.Event()
        started = time.time()

        def run():
            while not stop.is_set():
                row = [time.time() - started]
                try:
                    row.append(nodes[0].head()[0])
                    row.append((attested_of(nodes[0]) or (0,))[0])
                    status = the_set(nodes[0])
                    deltas = status.get('deltas') or []
                    row.append((deltas[0]['last'] if deltas else 0, sum(d['size'] for d in deltas)))
                    for node in nodes:
                        merged, count, blocks, kept = self.on_disk(node)
                        row.append((merged, count, blocks, len(kept)))
                    rows.append(row)
                except Exception:
                    pass
                stop.wait(4)
        thread = threading.Thread(target=run, daemon=True)
        thread.start()

        def end():
            stop.set()
            thread.join(30)
            return rows
        return end

    def print_curve(self, nodes, rows, what):
        print('      %s: what is in merged/, sampled (MB; the number of merged deltas; of blocks\' deltas; of sets kept)' % what)
        print('      %6s %6s %9s %8s %7s  %s' % ('s', 'head', 'attested', 'base to', 'set MB', '  '.join('%-22s' % n for n in nodes)))
        for row in rows:
            print('      %6.0f %6d %9d %8d %7.1f  %s' % (row[0], row[1], row[2], row[3][0], row[3][1] / 1e6,
                                               '  '.join('%7.1f %4d %4d %4d' % (m / 1e6, c, b, k) for m, c, b, k in row[4:])), flush=True)

    RATE = 'PSINODE_RS_STATE_DELTA_SLOWEST_RATE'

    def attested_set_of_join(self, node):
        found = re.search(r'Delta join: ATTESTED: the delta set at block (\d+)', node.log_text())
        return int(found.group(1)) if found else None

    def prune_joiners(self, a, slow, genesis, what):
        """Joiners against a node that removes at once (`a`) and one
        that waits the grace time (`slow`)."""
        options = lambda source: ['--delta-sync-from', source.socket, '--trusted-genesis', genesis]
        # (ii) the grace time: the joiner has the proof of the set at X,
        # then waits 10 s before it asks for the set; meanwhile newer
        # sets are attested on the node it joins from.
        files = self.files_of(slow)
        g1 = self.node('g1', peers=[a.socket])
        g1.start(extra=options(slow), env={'PSINODE_RS_TEST_DELTA_JOIN_PAUSE': 'proof:10000'})
        x = self.attested_set_of_join(g1)
        line = self.joined_line(g1)
        now = attested_of(slow)[0]
        self.check(x is not None and line is not None and int(line[2]) == x and now > x,
                   '%s, the grace time: g1 took the proof of the set at block %s from %s, waited 10 s, and was then given that set, though the set at block %d had replaced it by then (the node keeps a replaced set for the size of what replaced it at %d bit/s: about %d s here)'
                   % (what, x, slow.name, now, files['slowestRate'], int(line[4]) * 8 // max(files['slowestRate'], 1) if line else 0))
        self.follows(g1, a, '%s, the grace time' % what, blocks=4)
        # ... and from a node that does not wait: the set is gone, the
        # joiner is told so and takes nothing
        g2 = self.node('g2', peers=[a.socket])
        self.refused(g2, options(a), ['have been removed', 'a newer set is attested'], env={'PSINODE_RS_TEST_DELTA_JOIN_PAUSE': 'proof:10000'})
        merged = os.path.join(g2.dir, 'state', 'state-deltas', 'merged')
        self.check(not os.path.exists(merged) or not os.listdir(merged), '%s, no grace time: g2, which waited 10 s after the proof, took no delta' % what)
        # a joiner after the removal is given the new set
        at = attested_of(a)[0]
        wait('a has removed what is older', lambda: min(self.on_disk(a)[3], default=0) >= at, limit=60)
        g3 = self.attested_join('g3', a, [a], a, '%s, after the removal' % what)
        x3 = self.attested_set_of_join(g3)
        self.check(x3 is not None and x3 >= at, '%s, after the removal: the set g3 was given, at block %s, is the attested one or newer (%s kept none below block %d when it asked)'
                   % (what, x3, a.name, at))
        # (iii) a stream: the joiner takes 500 ms for each chunk of the
        # base; the node goes on attesting and keeps what it is giving
        g4 = self.node('g4', peers=[a.socket])
        g4.spawn(extra=options(a), env={'PSINODE_RS_TEST_DELTA_JOIN_PAUSE': 'base:500'})
        seen = []
        deadline = time.time() + 240
        while time.time() < deadline and g4.child.poll() is None:
            try:
                if g4.status() is not None:
                    break
            except Exception:
                pass
            x4 = self.attested_set_of_join(g4)
            # (while the set is being taken: once it is whole the stream
            # is at the blocks' deltas and no longer holds the set)
            if x4 is not None and 'Delta join: the delta set is applied' not in g4.log_text():
                try:
                    seen.append((attested_of(a)[0], x4 in self.on_disk(a)[3]))
                except Exception:
                    pass
            time.sleep(0.5)
        x4 = self.attested_set_of_join(g4)
        line = self.joined_line(g4)
        replaced = [kept for attested, kept in seen if x4 is not None and attested >= x4 + SPAN]
        self.check(x4 is not None and line is not None and int(line[2]) == x4 and len(replaced) >= 2 and all(replaced),
                   '%s, a stream: g4 took %s s to take the set at block %s from %s, which removes at once; newer sets were attested meanwhile (seen %d times, to block %d) and the set was kept each time'
                   % (what, line[1] if line else '?', x4, a.name, len(replaced), max((s[0] for s in seen), default=0)))
        if x4 is not None:
            try:
                wait('the set g4 took is removed', lambda: x4 not in self.on_disk(a)[3], limit=60)
                self.check(True, '%s, a stream: once it ended, the set at block %d was removed' % (what, x4))
            except Exception as e:
                self.check(False, '%s, a stream: %r' % (what, e))
        self.follows(g4, a, '%s, a stream' % what, blocks=4)
        return [g1, g3, g4]

    def phase_prune(self):
        print('--- prune: one producer; the files an attested set has replaced are removed', flush=True)
        self.chain('prune')
        a = self.node('a', producer=True)
        a.env[self.RATE] = '0'
        a.start()
        self.boot(a)
        # b: the default rate; k: keeps everything (as every node did before)
        b = self.node('b', peers=[a.socket])
        del b.env[self.RATE]
        b.start()
        k = self.node('k', peers=[a.socket]).start()
        self.load(a)
        self.heavy(a)
        end = self.curve([a, b, k])
        first = wait('a first attested set', lambda: attested_of(a), limit=240)[0]
        wait('some more', lambda: attested_of(a)[0] >= first + 6 * SPAN, limit=240)
        genesis = a.api().get_block_header(3)['previous']
        files = {n.name: self.files_of(n) for n in [a, b, k]}
        self.check(files['a']['slowestRate'] == 0 and files['b']['slowestRate'] == 15000000 and files['k']['slowestRate'] == 1,
                   'the slowest supported rate: a 0 (removes at once), b 15,000,000 bit/s (the default), k 1 bit/s (keeps everything)')
        joined = self.prune_joiners(a, b, genesis, 'one producer')

        # a node that is killed while it removes
        r = self.node('r', peers=[a.socket])
        r.env[self.RATE] = '0'
        late = {'PSINODE_RS_TEST_STATE_DELTA_PRUNE_LATE_MS': '400'}
        r.start(env=late)
        self.follows(r, a, 'r', blocks=2)
        kills = []
        for round in range(4):
            at = wait('r has an attested set', lambda: attested_of(r), limit=120)[0]
            wait('a newer one', lambda: attested_of(r)[0] > at, limit=120)
            before = self.files_of(r)['removedFiles']
            time.sleep(0.3 + 0.35 * round)
            names = self.names_on_disk(r)
            r.kill()
            gone = len(names - self.names_on_disk(r))
            sets = self.held_to_their_names(r, 'r, killed while it removed (round %d)' % (round + 1))
            kills.append((before, len(sets)))
            r.start(env=late)
            wait('r is up', lambda: r.head()[0] > 0, limit=120)
        r.stop()
        r.start()
        self.follows(r, a, 'r, after four kills', blocks=6)
        at = attested_of(r)[0]
        wait('r has removed what is older', lambda: min(self.on_disk(r)[3], default=0) >= at, limit=120)

        wait('the base has moved', lambda: time.time() > 0 and attested_of(a)[0] >= first + self.args.prune_blocks, limit=self.args.prune_blocks * 3 + 300)
        rows = end()
        self.print_curve(['a (at once)', 'b (15 Mbit/s)', 'k (keeps)'], rows, 'one producer')
        self.prune_verdict(rows, 'one producer', kept=2)
        self.check(len(self.installed) >= 20 or not self.not_installed,
                   'packages installed meanwhile: %s%s' % (' '.join(self.installed), '; not: ' + self.not_installed if self.not_installed else ''))
        self.end_load()
        time.sleep(3)
        for node in [a, b, k, r] + joined:
            self.held_to_their_names(node, 'at the end')
        final = {n.name: self.files_of(n) for n in [a, b, k, r]}
        for name, f in final.items():
            self.note('%s says: %d bytes stand, %d are replaced and wait, %d bytes in %d files were removed since it started'
                      % (name, f['standingBytes'], f['waitingBytes'], f['freedBytes'], f['removedFiles']))
        self.check(final['a']['removedFiles'] > 0 and final['a']['waitingBytes'] == 0 and final['k']['removedFiles'] <= final['a']['removedFiles'] and final['k']['waitingBytes'] > 0,
                   'a has removed files and none waits; on k, which keeps every set, the replaced files wait')
        self.check(same_state(a, r) and same_state(a, b), 'a, b and r have the same state')
        self.stop_all()

    def prune_verdict(self, rows, what, kept, moves=2):
        """The node that removes at once (the first column) holds a
        bounded multiple of the current set; the one that keeps
        everything (column `kept`) only grows."""
        rows = [row for row in rows if row[2] > 0 and row[3][1] > 0]
        if len(rows) < 8:
            return self.check(False, '%s: too few samples (%d)' % (what, len(rows)))
        keeps = [row[4 + kept][0] for row in rows]
        counts = [row[4 + kept][1] for row in rows]
        bases = len(set(row[3][0] for row in rows))
        self.check(all(y >= x for x, y in zip(keeps, keeps[1:])) and counts[-1] > counts[0],
                   '%s: on the node that keeps everything merged/ only grew: %.1f MB in %d deltas to %.1f MB in %d' % (what, keeps[0] / 1e6, counts[0], keeps[-1] / 1e6, counts[-1]))
        # (a base that is being made stands beside the one it replaces:
        # twice the set, and the deltas of the levels)
        ratio = max(row[4][0] / row[3][1] for row in rows)
        self.check(ratio <= 2.6 and rows[-1][4][0] < keeps[-1] and bases - 1 >= moves,
                   '%s: on the node that removes at once merged/ was never more than %.2f times the bytes of the current set (the set: %.1f MB to %.1f MB; the base moved %d times in the samples); at the end %.1f MB against %.1f MB on the node that keeps everything, %d sets kept against %d'
                   % (what, ratio, rows[0][3][1] / 1e6, rows[-1][3][1] / 1e6, bases - 1, rows[-1][4][0] / 1e6, keeps[-1] / 1e6, rows[-1][4][3], rows[-1][4 + kept][3]))

    def heavy(self, node):
        """Packages are installed one after another, for as long as the
        load runs: the state grows by megabytes, so that the base moves."""
        source = '--package-source=' + os.path.join(self.args.build, 'share', 'psibase', 'packages')
        self.installed = []
        self.not_installed = ''

        def run():
            for package in ['Tokens', 'Nft', 'Sites', 'Docs', 'Supervisor', 'Evaluations', 'Ipfs', 'Exchange', 'Escrow', 'Favor',
                            'Contacts', 'Profiles', 'StagedTx', 'Identity', 'Www', 'AuthRecover', 'Registry', 'Branding',
                            'BtcWallet', 'Bridge', 'Relay', 'Host', 'XAdmin']:
                if self.stop_load.is_set():
                    return
                try:
                    r = subprocess.run([self.psibase, 'install'] + node.node_args() + [source, package], capture_output=True, text=True, timeout=300)
                    if r.returncode == 0:
                        self.installed.append(package)
                    elif not self.not_installed:
                        self.not_installed = '%s: %s' % (package, (r.stdout + r.stderr).strip()[-240:])
                except Exception:
                    pass
                self.stop_load.wait(6)
        thread = threading.Thread(target=run, daemon=True)
        thread.start()
        self.loaders.append(thread)

    def uploads(self, node, sender='alice', size=2000000, pause=5):
        """A file of random bytes is uploaded to the sender's site every
        few seconds, for as long as the load runs: the state grows by
        megabytes, so that the base moves.

        Not `heavy`: where the producers have keys, a package is not
        installed by a transaction nobody signed. `root` is the sender of
        an install, its authority is the producers' (auth-delg), and
        transact refuses it: "Authorization for root ->
        setcode::stagecode failed". That is the chain's rule, and on the
        chain of one producer without a key the same install passes."""
        self.uploaded = [0, 0]
        self.stop_uploads = threading.Event()
        self.not_uploaded = ''
        blob = os.path.join(node.dir, '..', 'upload.bin')

        def run():
            n = 0
            while not self.stop_load.is_set() and not self.stop_uploads.is_set():
                n += 1
                with open(blob, 'wb') as out:
                    out.write(os.urandom(size))
                try:
                    r = subprocess.run([self.psibase, 'upload'] + node.node_args() + ['-S', sender, '-t', 'application/octet-stream', blob, '/blob/%d' % n],
                                       capture_output=True, text=True, timeout=120)
                    if r.returncode == 0:
                        self.uploaded = [self.uploaded[0] + 1, self.uploaded[1] + size]
                    elif not self.not_uploaded:
                        self.not_uploaded = 'upload %d: %s' % (n, (r.stdout + r.stderr).strip()[-300:])
                except Exception as e:
                    if not self.not_uploaded:
                        self.not_uploaded = 'upload %d: %s' % (n, e)
                self.stop_uploads.wait(pause)
        thread = threading.Thread(target=run, daemon=True)
        thread.start()
        self.loaders.append(thread)

    def phase_prune7(self):
        print('--- prune7: seven producers (BFT) with keys; removing; three that never commit', flush=True)
        # a to f remove at once; g keeps everything
        env = {name: {self.RATE: '0'} for name in 'abcdef'}
        producers, keys, first = self.keyed_seven('prune7', env=env)
        a, g = producers[0], producers[6]
        self.uploads(a)
        end = self.curve([a, producers[3], g])
        wait('attested under seven', lambda: min((attested_of(p) or (0,))[0] for p in producers) >= first + 6 * SPAN, limit=400)
        genesis = a.api().get_block_header(3)['previous']
        # a follower with the default rate, for the grace time
        d2 = self.node('s', peers=[p.socket for p in producers])
        del d2.env[self.RATE]
        d2.start()
        self.follows(d2, a, 's', blocks=2)
        wait('s has what to give', lambda: (attested_of(d2) or (0,))[0] >= first + 8 * SPAN, limit=300)
        joined = self.prune_joiners(producers[4], d2, genesis, 'seven producers with keys')
        wait('the base has moved', lambda: attested_of(a)[0] >= first + self.args.prune_blocks, limit=self.args.prune_blocks * 3 + 300)
        rows = end()
        self.print_curve(['a (at once)', 'd (at once)', 'g (keeps)'], rows, 'seven producers with keys')
        self.prune_verdict(rows, 'seven producers with keys', kept=2)
        # (the transfers go on; the state has grown enough)
        self.stop_uploads.set()
        self.check(self.uploaded[0] >= 20 and not self.not_uploaded,
                   'alice uploaded %d files, %.1f MB, meanwhile%s' % (self.uploaded[0], self.uploaded[1] / 1e6, ': ' + self.not_uploaded if self.not_uploaded else ''))

        # three of the seven never commit: no set is attested, and
        # nothing is removed, ever
        quiet = producers[4:]
        for p in quiet:
            with open(os.path.join(p.dir, 'misbehave'), 'w') as out:
                out.write('silent')
        removing = producers[:4]

        def settled():
            seen = [attested_of(p) for p in producers]
            time.sleep(3 * SPAN)
            return seen == [attested_of(p) for p in producers] and seen[0]
        stuck = wait('nothing more is attested', settled, limit=300)
        time.sleep(2)
        names = {p.name: self.names_on_disk(p) for p in removing}
        removed = {p.name: self.files_of(p)['removedFiles'] for p in removing}
        sets = {p.name: len(self.on_disk(p)[3]) for p in removing}
        at = a.head()[0]
        wait('fifteen checkpoints with four of seven', lambda: min(p.head()[0] for p in producers) >= at + 15 * SPAN and min(max(self.on_disk(p)[3], default=0) for p in removing) >= at + 13 * SPAN, limit=400)
        now = [attested_of(p) for p in producers]
        lost = {p.name: sorted(names[p.name] - self.names_on_disk(p))[:3] for p in removing}
        grown = {p.name: len(self.on_disk(p)[3]) - sets[p.name] for p in removing}
        self.check(all(n == stuck for n in now), 'e, f and g never commit: after %d more blocks the attested set is still the one at block %d on all seven' % (a.head()[0] - at, stuck[0]))
        self.check(not any(lost.values()) and all(self.files_of(p)['removedFiles'] == removed[p.name] for p in removing) and min(grown.values()) >= 12,
                   'and a, b, c and d, which remove at once, removed nothing: every file of %d blocks before is there, and each keeps %s more sets%s'
                   % (a.head()[0] - at, sorted(set(grown.values())), '' if not any(lost.values()) else '; gone: %r' % lost))
        opened = [c for c in unix_get(a.socket, ATTESTED, timeout=10)['commits']]
        self.note('open commits in the state: %d, of %s' % (len(opened), sorted(set(c['producer'] for c in opened))))
        # they commit again: attesting goes on, and what was kept goes
        for p in quiet:
            with open(os.path.join(p.dir, 'misbehave'), 'w') as out:
                out.write('')
        wait('attested again', lambda: min((attested_of(p) or (0,))[0] for p in producers) >= max(self.on_disk(a)[3]) - 2 * SPAN and attested_of(a)[0] > stuck[0] + 15 * SPAN, limit=400)
        after = attested_of(a)[0]
        wait('a has removed what is older', lambda: min(self.on_disk(a)[3], default=0) >= after, limit=120)
        self.check(True, 'e, f and g commit again: the set at block %d is attested, and a keeps no set below it (it kept %d sets a moment before)'
                   % (after, sets['a'] + grown['a']))
        self.end_load()
        time.sleep(3)
        for node in producers + [d2] + joined:
            self.held_to_their_names(node, 'at the end')
        for p in [a, g, d2]:
            f = self.files_of(p)
            self.note('%s says: %d bytes stand, %d are replaced and wait, %d bytes in %d files were removed since it started'
                      % (p.name, f['standingBytes'], f['waitingBytes'], f['freedBytes'], f['removedFiles']))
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
    parser.add_argument('--psinoder', required=True)
    parser.add_argument('--work', required=True)
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--phases', default='one,seven,keys,rotate,stopall')
    parser.add_argument('--pythonpath', default=os.path.join(ROOT, 'external', 'psio', 'python', 'src'),
                        help="where PSIO's Python package is")
    parser.add_argument('--stopall-rounds', type=int, default=2)
    parser.add_argument('--rotate-producers', type=int, default=3)
    parser.add_argument('--rotate-push-at', type=int, default=None,
                        help='phase rotate: the key is taken when the head is this modulo the checkpoint span')
    parser.add_argument('--rotate-algorithm', default='CftConsensus', choices=['CftConsensus', 'BftConsensus'])
    parser.add_argument('--rate', type=int, default=3000000)
    parser.add_argument('--prune-blocks', type=int, default=240,
                        help='phases prune and prune7: how many blocks of attested sets the curve covers')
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
        for name, run in [('one', live.phase_one), ('seven', live.phase_seven), ('keys', live.phase_keys),
                          ('prune', live.phase_prune), ('prune7', live.phase_prune7), ('rotate', live.phase_rotate),
                          ('stopall', live.phase_stopall)]:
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
    socket_paths.finish(args.work, not live.failures, args.keep)
    print('FAILED: %d' % len(live.failures) if live.failures else 'PASSED')
    sys.exit(1 if live.failures else 0)


if __name__ == '__main__':
    main()
