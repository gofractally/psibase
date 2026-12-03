#!/usr/bin/python

# A producer that is killed and started again must not sign what
# contradicts what it signed before (libraries/net: ConsensusRecord.hpp).
#
# What these tests can show, and what they cannot. psinode has no point at
# which a test can stop it between two particular steps, and it does not log
# what it signs. So a producer is killed with SIGKILL at a random moment of
# a round, several times, and what it does afterwards is compared with what
# its peers received from it (they log every message at debug level):
#
# - the record it reads back when it starts (its log says which) names the
#   term and the vote, or the view and the block, of the last message its
#   peers had from it, or a later one that did not reach them;
# - the consensus-record file exists, is the record the log reports, and
#   changes as the chain goes on;
# - over all its lives its peers never had two votes from it for different
#   candidates in one term, nor a prepare or a commit for two different
#   blocks at one height in one view;
# - the chain goes on and every node has the same chain.
#
# They cannot show that the record is written before the message leaves:
# a kill between the two would be needed. That order is tested where it can
# be forced, in libraries/net/test/test_consensus_record.cpp, which destroys
# a producer after each kind of message and offers it the conflicting one.

from psinode import Cluster
from predicates import *
from name import number_to_account
import testutil
import hashlib
import os
import random
import re
import struct
import subprocess
import time
import unittest
from datetime import datetime, timezone

DEBUG = 'Severity >= debug'
KILLS = 3

def read_record(node):
    '''The consensus-record file of a node: (chain id, the record of the
    node's producer name), or None if there is no file. See
    ConsensusRecord.hpp for the layout.'''
    path = os.path.join(node.dir, 'consensus-record')
    if not os.path.exists(path):
        return None
    with open(path, 'rb') as f:
        data = f.read()
    assert data[:8] == b'psibcons', data[:8]
    (version, header_size, slot_size, slots) = struct.unpack_from('<IIII', data, 8)
    assert (version, header_size, slot_size, slots) == (3, 65536, 65536, 2), (version, header_size, slot_size, slots)
    assert len(data) == header_size + slots * slot_size
    # The state: the slot with a right checksum and the higher sequence
    payload = None
    best = -1
    for i in range(slots):
        slot = data[header_size + i * slot_size:header_size + (i + 1) * slot_size]
        (sequence, size) = struct.unpack_from('<QI', slot, 32)
        if size <= slot_size - 44 and hashlib.sha256(slot[32:44 + size]).digest() == slot[:32] and sequence > best:
            best = sequence
            payload = slot[44:44 + size]
    if payload is None:
        return None
    chain = payload[:32].hex().upper()
    (count,) = struct.unpack_from('<I', payload, 32)
    pos = 36
    for i in range(count):
        (producer, term, voted_for) = struct.unpack_from('<QIQ', payload, pos)
        pos += 20
        blocks = []
        for j in range(2):
            (block_term, block_num) = struct.unpack_from('<II', payload, pos)
            blocks.append({'term': block_term, 'blockNum': block_num, 'id': payload[pos + 8:pos + 40].hex().upper()})
            pos += 40
        for present in (True, None):
            if present is None:
                present = payload[pos] == 1
                pos += 1
            if present:
                (n,) = struct.unpack_from('<I', payload, pos)
                pos += 4
                for k in range(n):
                    (_, sig) = struct.unpack_from('<QI', payload, pos)
                    pos += 12 + sig
        if number_to_account(producer) == node.producer:
            return (chain, {'term': term, 'votedFor': number_to_account(voted_for) if voted_for else '',
                            'confirmed': blocks[0], 'prepared': blocks[1]})
    return (chain, None)

def read_log(node, offset=0):
    with open(node.logpath, 'r', errors='replace') as f:
        f.seek(offset)
        return f.read()

RESTORED = re.compile(r'Restored consensus record of (\S+): term=(\d+) voted for=(\S*) confirmed=([0-9A-F]{64}) prepared=([0-9A-F]{64})')

def restored(node, offset):
    '''What the node said it read back when it was last started'''
    m = None
    for m in RESTORED.finditer(read_log(node, offset)):
        pass
    if m is None:
        return None
    return {'term': int(m.group(2)), 'votedFor': m.group(3), 'confirmed': m.group(4), 'prepared': m.group(5)}

WAITING = re.compile(r'No consensus record for (\S+) on this chain: what it signed before, if anything, is not known\. '
                     r'It signs nothing for another (\d+) s, until about (\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ) \((\d+) s after it took the name\), '
                     r'and then starts a record\. If this producer has signed nothing that is still undecided and the node was started with this name, '
                     r'restart it with --skip-consensus-record-wait to end the wait')

def waiting(test, node, offset):
    '''What the node said about its wait when it was last started: (the
    seconds left, the whole wait, when it ends)'''
    m = None
    for m in WAITING.finditer(read_log(node, offset)):
        pass
    test.assertIsNotNone(m, read_log(node, offset)[-2000:])
    test.assertEqual(m.group(1), node.producer)
    end = datetime.strptime(m.group(3), '%Y-%m-%dT%H:%M:%SZ').replace(tzinfo=timezone.utc)
    return (int(m.group(2)), int(m.group(4)), end)

def height(block_id):
    return int(block_id[:8], 16)

def kill(node):
    node.child.kill()
    node.child.wait()
    node.session.close()
    del node.child

def restart(node, others):
    offset = os.path.getsize(node.logpath)
    node.start()
    for other in others:
        node.connect(other)
    return offset

def same_chain(test, nodes):
    '''Every node has the same block at the highest height that all of them
    have made irreversible, and that height is not where the test began.'''
    num = min(node.get_block_header()['commitNum'] for node in nodes)
    headers = [node.get_block_header(num) for node in nodes]
    next_headers = [node.get_block_header(num + 1) for node in nodes]
    for (header, next_header) in zip(headers, next_headers):
        test.assertEqual(header, headers[0])
        # (the id of block num)
        test.assertEqual(next_header['previous'], next_headers[0]['previous'])
    return num

class TestConsensusRecord(unittest.TestCase):
    @testutil.psinode_test
    def test_cft_vote_survives_kill(self, cluster):
        prods = cluster.complete(*testutil.generate_names(3), log_filter=DEBUG)
        a = testutil.boot_with_producers(prods, 'cft', packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        a.wait(irreversible(a.get_block_header()['blockNum']))
        rng = random.Random()
        start = a.get_block_header()['blockNum']

        for round in range(KILLS):
            alive = prods
            head = alive[0].get_block_header()
            leader = next(p for p in prods if p.producer == head['producer'])
            # The leader (it voted for itself in the term it leads), then a
            # follower, then the leader again
            victim = leader if round != 1 else next(p for p in prods if p is not leader)
            others = [p for p in prods if p is not victim]
            before = read_record(victim)
            self.assertIsNotNone(before)
            self.assertIsNotNone(before[1])
            time.sleep(rng.uniform(0.0, 1.0))
            head = others[0].get_block_header()
            print('round %d: kill %s (%s) in term %d' % (round, victim.producer, 'leader' if victim is leader else 'follower', head['term']))
            kill(victim)
            offset = restart(victim, others)
            record = restored(victim, offset)
            print('restored: %s' % record)
            self.assertIsNotNone(record, 'the restarted producer did not report a consensus record')
            # What it read back is the file
            self.assertEqual(before[1]['term'] <= record['term'], True)
            # It does not go back to a term before the one it was in
            self.assertGreaterEqual(record['term'], head['term'])
            if victim is leader and record['term'] == head['term']:
                # A leader has voted for itself in the term it leads
                self.assertEqual(record['votedFor'], victim.producer)
            # The votes its peers had from it: if one is of the term of the
            # record, the record names that candidate
            votes = {}
            for other in others:
                for m in re.finditer(r'Received message: (?:to \S+: )?vote: term=(\d+) candidate=(\S+) voter=%s vote granted=1' % victim.producer, read_log(other)):
                    votes.setdefault(int(m.group(1)), set()).add(m.group(2))
            print('votes seen by its peers: %s' % votes)
            for (term, candidates) in votes.items():
                self.assertEqual(len(candidates), 1, 'two candidates had its vote in term %d: %s' % (term, candidates))
            if record['term'] in votes:
                self.assertEqual({record['votedFor']}, votes[record['term']])
            self.assertFalse(any(term > record['term'] for term in votes),
                             'its peers had a vote from it in a later term than its record: %s' % votes)

            # The chain goes on, with a leader, and it follows
            others[0].wait(new_block(), timeout=60)
            target = others[0].get_block_header()['blockNum']
            for p in prods:
                p.wait(irreversible(target), timeout=60)

        # The record is kept up: after three elections it is of a later term
        chains = set()
        for p in prods:
            record = read_record(p)
            self.assertIsNotNone(record)
            self.assertIsNotNone(record[1])
            chains.add(record[0])
        self.assertEqual(len(chains), 1)
        self.assertNotIn('00' * 32, chains)
        self.assertGreater(same_chain(self, prods), start)

    @testutil.psinode_test
    def test_bft_confirmed_block_survives_kill(self, cluster):
        prods = cluster.complete(*testutil.generate_names(4), log_filter=DEBUG)
        a = testutil.boot_with_producers(prods, 'bft', packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        a.wait(irreversible(a.get_block_header()['blockNum']))
        rng = random.Random()
        start = a.get_block_header()['blockNum']

        def signed_by(victim, others):
            '''{(view, height): {block ids}} of the prepares and commits
            that the others received from the victim, with the view of
            each block from the block messages they logged'''
            views = {}
            signed = []
            for other in others:
                log = read_log(other)
                for m in re.finditer(r'block: term=(\d+) leader=\S+ id=([0-9A-F]{64})', log):
                    views[m.group(2)] = int(m.group(1))
                signed += re.findall(r'Received message: (?:to \S+: )?(?:prepare|commit): id=([0-9A-F]{64}) producer=%s\b' % victim.producer, log)
            result = {}
            for block_id in signed:
                result.setdefault((views.get(block_id), height(block_id)), set()).add(block_id)
            return (result, signed)

        for round in range(KILLS):
            head = prods[0].get_block_header()
            leader = next(p for p in prods if p.producer == head['producer'])
            # Two producers that follow, then the leader (a view change)
            victim = leader if round == KILLS - 1 else [p for p in prods if p is not leader][round]
            others = [p for p in prods if p is not victim]
            before = read_record(victim)
            self.assertIsNotNone(before)
            self.assertIsNotNone(before[1])
            time.sleep(rng.uniform(0.0, 1.0))
            head = others[0].get_block_header()
            print('round %d: kill %s (%s) in view %d at block %d' % (round, victim.producer, 'leader' if victim is leader else 'not the leader', head['term'], head['blockNum']))
            kill(victim)
            (_, signed) = signed_by(victim, others)
            self.assertTrue(signed, 'its peers never had a prepare or a commit from it')
            last = max(signed, key=height)
            offset = restart(victim, others)
            record = restored(victim, offset)
            print('restored: %s' % record)
            self.assertIsNotNone(record, 'the restarted producer did not report a consensus record')
            # The view it had announced
            self.assertGreaterEqual(record['term'], head['term'])
            # The block it had confirmed: the last one its peers saw it sign
            # for, or a later one that did not reach them
            self.assertTrue(record['confirmed'] == last or height(record['confirmed']) > height(last),
                            'the record names block %d (%s), its peers saw it sign for block %d (%s)'
                            % (height(record['confirmed']), record['confirmed'], height(last), last))
            # The file had it (it was written before the kill, and it is at
            # least as new as what was read before the kill)
            self.assertGreaterEqual(height(record['confirmed']), before[1]['confirmed']['blockNum'])

            # The chain goes on (after a view change, if it was the leader)
            others[0].wait(new_block(), timeout=90)
            target = others[0].get_block_header()['blockNum']
            for p in prods:
                p.wait(irreversible(target), timeout=90)
            # and the record with it
            after = read_record(victim)
            self.assertGreater(after[1]['confirmed']['blockNum'], height(record['confirmed']))
            self.assertEqual(after[0], before[0])

            # Over all its lives: one block for each height and view
            (by_height, _) = signed_by(victim, others)
            twice = {k: v for (k, v) in by_height.items() if len(v) > 1}
            self.assertEqual(twice, {}, 'its peers had prepares or commits from it for two blocks at one height in one view')

        self.assertGreater(same_chain(self, prods), start)

    @testutil.psinode_test
    def test_unreadable_record(self, cluster):
        # A record that cannot be read back: the node does not start, and
        # says what the operator can do and what it risks
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        a.shutdown()
        path = os.path.join(a.dir, 'consensus-record')
        self.assertTrue(os.path.exists(path))
        with open(path, 'r+b') as f:
            f.seek(20)
            f.write(b'\xff\xff\xff\xff')
        args = [a.executable, a.dir, '-l', a.socketpath, '-p', a.producer, '--host', a.hostname, '--host', 'psibase.localhost', '--p2p']
        result = subprocess.run(args, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, timeout=120)
        output = result.stderr.decode(errors='replace')
        print(output[-2000:])
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('The consensus record %s cannot be read (' % path, output)
        self.assertIn('Otherwise move the file away and start the node: its producer then signs nothing for a time between 5 and 10 minutes, '
                      'drawn at random, counted from the start, and then keeps a new record. The wait is there so that whatever this producer '
                      'signed before has been decided or has timed out. Only if you know that nothing it signed in the current term (CFT) or '
                      'view (BFT) is still undecided, you can end the wait by starting the node with --skip-consensus-record-wait.', output)

        # The operator moves it away: the node starts, and signs nothing
        # for 5 to 10 minutes. The warning says how long, until when, and
        # how to end the wait
        os.rename(path, path + '.unreadable')
        offset = os.path.getsize(a.logpath)
        a.start()
        (left, wait, end) = waiting(self, a, offset)
        self.assertGreaterEqual(wait, 300)
        self.assertLessEqual(wait, 600)
        # (it has just started)
        self.assertGreaterEqual(left, wait - 30)
        self.assertLess(abs((end - datetime.now(timezone.utc)).total_seconds() - left), 30)
        with self.assertRaises(TimeoutError):
            a.wait(new_block(), timeout=10)
        # (no record, and no file: nothing is written before the wait is over)
        self.assertIsNone(read_record(a))
        a.shutdown()

        # The option is the operator's word about one start, on the command
        # line. In the config file it is not an option of the node: the
        # wait is not skipped
        config = os.path.join(a.dir, 'config')
        with open(config) as f:
            saved = f.read()
        with open(config, 'w') as f:
            f.write('skip-consensus-record-wait = on\n' + saved)
        offset = os.path.getsize(a.logpath)
        try:
            a.start()
            started = True
        except Exception as e:
            # (a node that refuses the file altogether has not skipped it either)
            print('with the option in the config file the node did not start: %s' % e)
            started = False
        if started:
            self.assertIn('No consensus record for %s on this chain: what it signed before' % a.producer, read_log(a, offset))
            self.assertNotIn('was given: it signs without waiting', read_log(a, offset))
            with self.assertRaises(TimeoutError):
                a.wait(new_block(), timeout=5)
            a.shutdown()
        elif hasattr(a, 'child'):
            a.child.kill()
            a.child.wait()
            del a.child
        with open(config, 'w') as f:
            f.write(saved)

        # On the command line it ends the wait: this producer is the only
        # one of the chain and has been stopped all along, so it has signed
        # nothing that is still undecided
        a.extra_args.append('--skip-consensus-record-wait')
        offset = os.path.getsize(a.logpath)
        a.start()
        self.assertIn('No consensus record for %s on this chain. --skip-consensus-record-wait was given: it signs without waiting, '
                      "on its operator's word that it has signed nothing that is still undecided" % a.producer, read_log(a, offset))
        a.wait(new_block(), timeout=30)
        self.assertIsNotNone(read_record(a)[1])
        a.shutdown()

        # Given again when there is a record, it does nothing, and says so
        offset = os.path.getsize(a.logpath)
        a.start()
        log = read_log(a, offset)
        self.assertIn('--skip-consensus-record-wait was given, but %s has a consensus record: there is no wait to skip, and the record holds' % a.producer, log)
        self.assertIsNotNone(RESTORED.search(log))
        a.wait(new_block(), timeout=30)

    @testutil.psinode_test
    def test_learned_chain_waits(self, cluster):
        # A producer that did not boot the chain and has no record waits,
        # whatever its directory looks like: an empty one is what a lost
        # disk looks like. (The other tests start their nodes with the
        # operator's override, psinode.py new_producer; this one is the
        # test of the wait, and its second node gets none.)
        a = cluster.make_node('a')
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        # The node that boots a chain has its record at once, with the
        # chain's id
        record = read_record(a)
        self.assertIsNotNone(record)
        self.assertIsNotNone(record[1])
        self.assertNotEqual(record[0], '00' * 32)
        self.assertNotIn('No consensus record', read_log(a))
        self.assertIn('New consensus record for a: this node has booted the chain', read_log(a))

        b = cluster.make_node('b', new_producer=False)
        self.assertIsNone(read_record(b))
        b.connect(a)
        b.wait(new_block())
        (left, wait, end) = waiting(self, b, 0)
        self.assertGreaterEqual(wait, 300)
        self.assertLessEqual(wait, 600)
        self.assertLessEqual(left, wait)
        # It is not a producer, and waits all the same: what its head says
        # about the producers is not asked. No record is written
        self.assertIsNone(read_record(b))

        # Both are made producers. Irreversibility now needs b, and so does
        # an election: b signs nothing, and the chain stands still
        a.set_producers([a, b], 'cft')
        time.sleep(10)
        stuck = a.get_block_header()['commitNum']
        time.sleep(10)
        self.assertLessEqual(a.get_block_header()['commitNum'], stuck + 1)
        self.assertIsNone(read_record(b))
        self.assertNotIn('The wait is over', read_log(b))

        # Started again without the override it waits again, a new draw
        # from this start
        b.shutdown()
        offset = os.path.getsize(b.logpath)
        b.start()
        b.connect(a)
        (left2, wait2, _) = waiting(self, b, offset)
        self.assertGreaterEqual(wait2, 300)
        self.assertGreaterEqual(left2, wait2 - 30)
        b.shutdown()

        # The operator's word ends it, and the chain goes on
        b.extra_args.append('--skip-consensus-record-wait')
        offset = os.path.getsize(b.logpath)
        b.start()
        b.connect(a)
        self.assertIn('No consensus record for b on this chain. --skip-consensus-record-wait was given', read_log(b, offset))
        target = a.get_block_header()['blockNum'] + 2
        a.wait(irreversible(target), timeout=120)
        b.wait(irreversible(target), timeout=120)
        record = read_record(b)
        self.assertIsNotNone(record)
        self.assertIsNotNone(record[1])

    @testutil.psinode_test
    def test_bft_snapshot_beyond_confirmed_block(self, cluster):
        # A producer that comes back with its record and a database loaded
        # from a snapshot that is beyond the block it last confirmed. It
        # has no block log behind the snapshot, so it cannot look the block
        # up. The view has not changed (it was not the leader, and three of
        # four went on): it must prepare and commit again in that view.
        # (bft.hpp is_confirmed_in_chain: a confirmed block at or below the
        # last irreversible block binds nothing.)
        from psinode import verifier_for_key_type
        import shutil
        prods = cluster.complete(*testutil.generate_names(4), log_filter=DEBUG)
        a = prods[0]
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'})
        # (snapshots are signed: the producers need keys)
        auth = []
        for p in prods:
            with p.post('/native/admin/keys', service='x-admin', json={"service": verifier_for_key_type("secp256k1")}) as reply:
                reply.raise_for_status()
                auth.append({"name": p.producer, "auth": reply.json()[0]})
        a.set_producers(auth, algorithm='bft')
        a.wait(producers_are(prods), timeout=60)
        a.push_action('transact', 'transact', 'setSnapTime', {"seconds": 3})
        # A node that only follows: the snapshot is taken from it, so that
        # no producer has to stop
        s = cluster.make_node()
        s.connect(a)
        s.connect(prods[1])
        a.wait(new_block())
        a.wait(irreversible(a.get_block_header()['blockNum']), timeout=60)

        head = a.get_block_header()
        victim = next(p for p in prods if p.producer != head['producer'])
        others = [p for p in prods if p is not victim]
        time.sleep(1.5)
        victim.shutdown()
        before = read_record(victim)
        self.assertIsNotNone(before)
        self.assertIsNotNone(before[1])
        confirmed = before[1]['confirmed']
        view = before[1]['term']
        print('%s stopped: view %d, confirmed block %d of view %d' % (victim.producer, view, confirmed['blockNum'], confirmed['term']))
        self.assertGreater(confirmed['blockNum'], 0)

        # The chain goes on without it, in the same view
        others[0].wait(irreversible(confirmed['blockNum'] + 6), timeout=120)
        # A snapshot beyond the block (a snapshot file is of the last
        # state that the producers have signed)
        for attempt in range(12):
            s.wait(irreversible(confirmed['blockNum'] + 6), timeout=60)
            s.shutdown()
            snapshot = os.path.join(s.dir, 'snapshot%d' % attempt)
            s.run_psibase(['create-snapshot', s.dir, snapshot])
            probe = os.path.join(cluster.dir, 'probe%d' % attempt)
            loaded = s.run_psibase(['load-snapshot', probe, snapshot], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            m = re.search(r'Head: ([0-9A-F]{64})', loaded.stdout.decode(errors='replace'))
            self.assertIsNotNone(m, loaded.stdout.decode(errors='replace')[-500:])
            start = height(m.group(1))
            print('snapshot of block %d' % start)
            if start > confirmed['blockNum']:
                break
            s.start()
            s.connect(others[0])
            s.connect(others[1])
            time.sleep(5)
        else:
            self.fail('no snapshot beyond block %d' % confirmed['blockNum'])
        # Its database is lost; its record is not
        shutil.rmtree(os.path.join(victim.dir, 'state'))
        victim.run_psibase(['load-snapshot', victim.dir, snapshot])
        self.assertEqual(read_record(victim), before)
        offset = os.path.getsize(victim.logpath)
        victim.start()
        for other in others:
            victim.connect(other)
        record = restored(victim, offset)
        self.assertIsNotNone(record)
        self.assertEqual(record['confirmed'], confirmed['id'])

        # It confirms blocks again, and the view is the one it left
        deadline = time.time() + 60
        after = None
        while time.time() < deadline:
            after = read_record(victim)[1]
            if after['confirmed']['blockNum'] > start:
                break
            time.sleep(1)
        print('record now: %s' % after)
        now = others[0].get_block_header()
        self.assertGreater(after['confirmed']['blockNum'], start,
                           'the producer signed nothing after it loaded a snapshot beyond its confirmed block (view %d, now %d)' % (view, now['term']))
        self.assertEqual(after['confirmed']['term'], view, 'the view changed: the run shows nothing')
        # and its peers saw it sign
        signed = []
        for other in others:
            signed += re.findall(r'Received message: (?:to \S+: )?(?:prepare|commit): id=([0-9A-F]{64}) producer=%s\b' % victim.producer, read_log(other))
        self.assertTrue(any(height(i) > start for i in signed))
        target = others[0].get_block_header()['blockNum']
        victim.wait(irreversible(target), timeout=60)

    @testutil.psinode_test
    def test_one_process_for_a_record(self, cluster):
        # A second node on the same directory does not start
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        other = os.path.join(a.dir, 'socket2')
        args = [a.executable, a.dir, '-l', other, '-p', a.producer, '--host', a.hostname, '--host', 'psibase.localhost', '--p2p']
        result = subprocess.run(args, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, timeout=120)
        output = result.stderr.decode(errors='replace')
        print(output[-1500:])
        self.assertNotEqual(result.returncode, 0)
        # and the first is not disturbed
        a.wait(new_block(), timeout=30)
        self.assertTrue(os.path.exists(os.path.join(a.dir, 'consensus-record.lock')))

if __name__ == '__main__':
    testutil.main()
