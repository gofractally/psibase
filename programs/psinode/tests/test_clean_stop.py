#!/usr/bin/python

# A producer that is told to stop ends at a block. A transaction that was
# answered "applied" was executed in the block that was open then; the
# producer finishes that block and sends it to its peers before it closes
# its connections, so the transaction is in the chain: on the producer when
# it starts again, and on a peer that never stopped.

from predicates import *
from psibase import Transaction, Action
import signal
import testutil
import time
import unittest

def exists(node, name):
    found = node.graphql('accounts', 'query { getAccount(accountName: "%s") { accountNum } }' % name)
    return found['getAccount'] is not None

def new_account(node, name):
    return node.push_transaction(Transaction(node.get_tapos(timeout=30), actions=[
        Action('root', 'accounts', 'newAccount', {'name': name, 'authService': 'auth-any', 'mode': 2})],
        claims=[]))

def stop_by_signal(node, sig, again=False):
    '''Sends the node the signal and waits for it to end. Returns its exit
    code and how long it took.'''
    start = time.monotonic()
    node.child.send_signal(sig)
    if again:
        # A signal while the node is stopping changes nothing
        time.sleep(0.05)
        if node.child.poll() is None:
            node.child.send_signal(sig)
    code = node.child.wait(timeout=20)
    taken = time.monotonic() - start
    node.session.close()
    del node.child
    return (code, taken)

class TestCleanStop(unittest.TestCase):
    # How long a node that is told to stop may take to end, in seconds.
    # The Rust node promises its two limits: two seconds for its peers to
    # have its last block (LAST_BLOCK_LIMIT) and two for what it runs to
    # end (SHUTDOWN_LIMIT), and then closes its database. The C++ node
    # waits for its peers the same two seconds and gives itself ten at
    # most. The margin of four is for the database and a loaded machine.
    EXIT_LIMIT = 2 + 2 + 4

    # How long a producer may take to end that stops while the others go on
    # making blocks, in seconds. It waits for nothing then: its peers have
    # every block it has, and both nodes end in under a tenth of a second.
    # A node that leaves a timer of its consensus waiting ends when the
    # timer does. For a CFT producer that is its election timer, 3 to 6
    # seconds from the last block that arrived, which is 2 seconds or more
    # from the stop; for a BFT producer the timer of its view, most of the
    # node's ten seconds. EXIT_LIMIT is above what the first of them takes,
    # so it is not the bound of these cases.
    PROMPT_LIMIT = 1

    @testutil.psinode_test
    def test_applied_is_in_a_block(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        for round in range(4):
            # At the start of a block, so that the stop comes while the
            # block that holds them is open
            head = a.get_block_header()['blockNum']
            while a.get_block_header()['blockNum'] == head:
                time.sleep(0.01)
            names = ['onestop%d%s' % (round, chr(ord('a') + i)) for i in range(3)]
            for name in names:
                new_account(a, name)
            a.shutdown()
            a.start()
            a.wait(new_block())
            for name in names:
                self.assertTrue(exists(a, name), name)

    @testutil.psinode_test
    def test_peer_has_the_last_block(self, cluster):
        (a, b) = cluster.line(testutil.generate_names(1)[0], None)
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        b.wait(new_block())
        for round in range(4):
            head = a.get_block_header()['blockNum']
            while a.get_block_header()['blockNum'] == head:
                time.sleep(0.01)
            names = ['peerstop%d%s' % (round, chr(ord('a') + i)) for i in range(3)]
            for name in names:
                new_account(a, name)
            a.shutdown()
            # b did not stop and nobody produces now: what it has is what a
            # sent before it closed the connection
            for name in names:
                self.assertTrue(exists(b, name), name)
            a.start()
            a.connect(b)
            a.wait(new_block())
            b.wait(new_block())

    # SIGTERM and SIGINT are the same clean stop as the admin service's
    # shutdown (doc/consensus/leaving.md: "a signal"): the node ends at a
    # block and exits by itself with code 0. It is not ended by the signal
    # (the code would be the signal's, negative). A second signal while it
    # stops changes nothing. Nothing here is of one node only: the file is
    # run against the C++ node and the Rust node.
    @testutil.psinode_test
    def test_a_signal_ends_at_a_block(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        rounds = [(signal.SIGTERM, 'SIGTERM', False), (signal.SIGINT, 'SIGINT', False),
                  (signal.SIGTERM, 'SIGTERM', True)]
        for (round, (sig, name, again)) in enumerate(rounds):
            head = a.get_block_header()['blockNum']
            while a.get_block_header()['blockNum'] == head:
                time.sleep(0.01)
            names = ['sigstop%d%s' % (round, chr(ord('a') + i)) for i in range(3)]
            for account in names:
                new_account(a, account)
            (code, taken) = stop_by_signal(a, sig, again)
            self.assertEqual(code, 0, '%s: the node did not end by itself' % name)
            self.assertLess(taken, self.EXIT_LIMIT, name)
            a.start()
            a.wait(new_block())
            for account in names:
                self.assertTrue(exists(a, account), account)

    # And the block it ended at is with its peer before the connection is
    # closed, as after the admin service's shutdown
    @testutil.psinode_test
    def test_a_signal_leaves_the_peer_the_last_block(self, cluster):
        (a, b) = cluster.line(testutil.generate_names(1)[0], None)
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        b.wait(new_block())
        for (round, sig) in enumerate([signal.SIGTERM, signal.SIGINT]):
            head = a.get_block_header()['blockNum']
            while a.get_block_header()['blockNum'] == head:
                time.sleep(0.01)
            names = ['sigpeer%d%s' % (round, chr(ord('a') + i)) for i in range(3)]
            for account in names:
                new_account(a, account)
            (code, taken) = stop_by_signal(a, sig)
            self.assertEqual(code, 0)
            self.assertLess(taken, self.EXIT_LIMIT)
            for account in names:
                self.assertTrue(exists(b, account), account)
            a.start()
            a.connect(b)
            a.wait(new_block())
            b.wait(new_block())

    # A node that does not produce stops the same way while the blocks of
    # the producer keep arriving
    @testutil.psinode_test
    def test_a_signal_stops_a_node_that_follows(self, cluster):
        (a, b) = cluster.line(testutil.generate_names(1)[0], None)
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        b.wait(new_block())
        for sig in [signal.SIGTERM, signal.SIGINT]:
            (code, taken) = stop_by_signal(b, sig)
            self.assertEqual(code, 0)
            self.assertLess(taken, self.EXIT_LIMIT)
            b.start()
            b.connect(a)
            b.wait(new_block())

    # A producer stops at once while the others go on making blocks: no
    # timer of its consensus holds the process. (The timer of its view, or
    # of its election, was left waiting, and the node took up to its ten
    # seconds to end.) Told by a signal and told by the admin service.
    def a_producer_stops_while_the_chain_moves(self, cluster, algorithm, count):
        prods = cluster.complete(*testutil.generate_names(count))
        testutil.boot_with_producers(prods, algorithm, packages=['Minimal', 'Explorer'])
        for p in prods:
            p.wait(new_block())
        for by_signal in [True, False]:
            # One that did not make the head block (if the lead moves in
            # between, the one that stops is the leader: it stops as fast)
            leader = prods[0].get_block_header()['producer']
            stopping = next(p for p in prods if p.producer != leader)
            other = next(p for p in prods if p is not stopping)
            if by_signal:
                (code, taken) = stop_by_signal(stopping, signal.SIGTERM)
            else:
                start = time.monotonic()
                stopping.shutdown()
                taken = time.monotonic() - start
                code = 0
            how = 'by a signal' if by_signal else 'by the admin service'
            # The time itself, for whoever compares two runs
            print('%s producer of %d told to stop %s: ended in %.2f s' % (algorithm, count, how, taken),
                  flush=True)
            self.assertEqual(code, 0)
            self.assertLess(taken, self.PROMPT_LIMIT, how)
            # The others are enough to go on
            other.wait(new_block())
            other.wait(new_block())
            stopping.start()
            stopping.connect(other)
            stopping.wait(new_block())

    @testutil.psinode_test
    def test_a_cft_producer_stops_while_the_chain_moves(self, cluster):
        self.a_producer_stops_while_the_chain_moves(cluster, 'cft', 3)

    @testutil.psinode_test
    def test_a_bft_producer_stops_while_the_chain_moves(self, cluster):
        self.a_producer_stops_while_the_chain_moves(cluster, 'bft', 4)

if __name__ == '__main__':
    testutil.main()
