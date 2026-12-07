#!/usr/bin/python

# A producer that is told to stop ends at a block. A transaction that was
# answered "applied" was executed in the block that was open then; the
# producer finishes that block and sends it to its peers before it closes
# its connections, so the transaction is in the chain: on the producer when
# it starts again, and on a peer that never stopped.

from predicates import *
from psibase import Transaction, Action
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

class TestCleanStop(unittest.TestCase):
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

if __name__ == '__main__':
    testutil.main()
