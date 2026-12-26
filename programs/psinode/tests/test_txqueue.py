#!/usr/bin/python

import testutil
import unittest
from predicates import *
import time
from threading import Thread
from psinode import Action, Transaction, TransactionError, PrivateKey
from services import Accounts, AuthSig, Tokens, Transact, transfer_args

# The token service. A boot with TestUsers gives alice and bob 1000000000 each of token 1.
SERVICE = 'tokens'
# More than either holds
TOO_MUCH = 10000000000

class TestTransactionQueue(unittest.TestCase):
    @testutil.psinode_test
    def test_submit(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())
        a.install(sources=[testutil.test_packages()], packages=['SubjectiveCounter'])
        a.wait(new_block())

        tokens = Tokens(a)
        txqueue = Transact(a)
        auth = txqueue.login('alice')
        old_balance = tokens.balance('alice', token=1, token_auth=auth)

        txqueue.push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 10000, "test"))

        a.wait(new_block())
        new_balance = tokens.balance('alice', token=1, token_auth=auth)
        self.assertEqual(old_balance - 10000, new_balance)

        with txqueue.get('/foo') as response:
            print(response.text)
            self.assertEqual(response.status_code, 404)

        with self.assertRaises(TransactionError, msg='Transaction expired'):
            txqueue.push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, TOO_MUCH, "fail"), timeout=4)

        with self.assertRaises(TransactionError, msg="Transaction expired"):
            inc = Action('alice', 's-counter', 'inc', {"key":"","id":0})
            fail = Action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, TOO_MUCH, "fail"))
            txqueue.push_transaction(Transaction(a.get_tapos(timeout=4), [inc, fail], []), wait_for="final")
        with a.get('/value', 's-counter') as response:
            response.raise_for_status()
            # Applying the transaction doesn't wait for speculative execution
            # to complete, so the transaction might be attempted or not.
            # Speculative execution doesn't update the subjective database
            counter = response.json()
            self.assertIn(counter, [0, 1])

        # Check that a transaction with an invalid signature can't change subjective data
        class InvalidPrivateKey(PrivateKey):
            def sign_prehashed(self, digest):
                return b'';
        badkey = InvalidPrivateKey()
        with self.assertRaises(TransactionError, msg="Transaction expired"):
            inc = Action('alice', 's-counter', 'inc', {"key":"","id":0})
            txqueue.push_action('alice', 's-counter', 'inc', {"key":"","id":0}, keys=[badkey])
        with a.get('/value', 's-counter') as response:
            response.raise_for_status()
            self.assertEqual(response.json(), counter)

    @testutil.psinode_test
    def test_forward(self, cluster):
        prods = cluster.complete(*testutil.generate_names(3))
        a = testutil.boot_with_producers(prods, packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())

        tokens = Tokens(a)
        transact = Transact(a)
        auth = transact.login('alice')
        txqueue = Transact(prods[2])
        old_balance = tokens.balance('alice', token=1, token_auth=auth)
        txqueue.push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 10000, "test"))

        a.wait(new_block())
        new_balance = tokens.balance('alice', token=1, token_auth=auth)
        self.assertEqual(old_balance - 10000, new_balance)

    @testutil.psinode_test
    def test_signed(self, cluster):
        prods = cluster.complete(*testutil.generate_names(4))
        testutil.boot_with_producers(prods[:3], packages=['Minimal', 'Explorer', 'AuthSig', 'TestUsers'])
        (a, b, c, d) = prods

        tokens = Tokens(a)

        key = PrivateKey()
        AuthSig(a).set_key('alice', key)
        # alice signs in on each node once the node has her key: a sign-in
        # is given under the account's keys as they are, and one made
        # before the key was set ends with that change
        # (gofractally/psibase#2817).
        #
        # The key is in a block node a has published when set_key returns,
        # so a's head is that block or a later one. Each node is waited on
        # until its head is a block AFTER that head, by number. (A wait by
        # the head's time, new_block(), takes a head up to a second old:
        # with two blocks a second that can be the block before the key,
        # and the sign-in is then refused on that node.)
        with_key = a.get_block_header()['blockNum']
        for node in (a, b, c, d):
            node.wait(block_after(with_key))
        auth_a = Transact(a).login('alice', keys=[key])
        auth_b = Transact(b).login('alice', keys=[key])
        auth_c = Transact(c).login('alice', keys=[key])
        auth_d = Transact(d).login('alice', keys=[key])

        txqueue = Transact(c)
        old_balance = tokens.balance('alice', token=1, token_auth=auth_a)
        txqueue.push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 10000, "test"), keys=[key])
        pred = new_block()
        a.wait(pred)
        a_balance = Tokens(a).balance('alice', token=1, token_auth=auth_a)
        b.wait(pred)
        b_balance = Tokens(b).balance('alice', token=1, token_auth=auth_b)
        c.wait(pred)
        c_balance = Tokens(c).balance('alice', token=1, token_auth=auth_c)
        d.wait(pred)
        d_balance = Tokens(d).balance('alice', token=1, token_auth=auth_d)
        expected_balance = old_balance - 10000
        self.assertEqual(a_balance, expected_balance)
        self.assertEqual(b_balance, expected_balance)
        self.assertEqual(c_balance, expected_balance)
        self.assertEqual(d_balance, expected_balance)

    @testutil.psinode_test
    def test_restart_node(self, cluster):
        (a, b) = cluster.complete(*testutil.generate_names(2))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())

        # Make sure that b is ready
        b.wait(new_block())

        # Make sure that transactions submitted to b can't reach the producer 
        b.disconnect(a)

        tx = b.pack_signed_transaction(Transaction(b.get_tapos(), actions=[Action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 10000, "test"))], claims=[]))

        # This should not return, because b is not getting new blocks
        def run_delayed():
            try:
                b.push_transaction(tx)
            except:
                pass
        delayed = Thread(target=run_delayed)
        delayed.start()

        # Push the same transaction to a
        a.push_transaction(tx)

        # Kill and restart b
        b.shutdown(force=True)
        b.start()
        delayed.join()

        # Submit another transaction to b
        # (Sequenced: b has just restarted without its peer, so its head,
        # which a hash-mode expiration is counted from, is seconds behind
        # a's; a sequenced transaction is valid for 120 blocks after it.)
        tx2 = b.pack_signed_transaction(Transaction(b.get_sequenced_tapos('bob'), actions=[Action('bob', SERVICE, 'transfer', transfer_args('bob', 'alice', 1, 10000, "back"))], claims=[]))
        traces = []
        t2thread = Thread(target=lambda: traces.append(b.push_transaction(tx2)))
        t2thread.start()

        # Reconnect b to start receiving transactions
        b.connect(a)

        a.push_transaction(tx2)
        t2thread.join();

        found_bob = False
        for trace in traces[0]['actionTraces'][0]['innerTraces']:
            if 'ActionTrace' in trace['inner']:
                action = trace['inner']['ActionTrace']['action']
                if action['service'] == SERVICE and action['method'] == 'transfer':
                    if action['sender'] == 'bob':
                        found_bob = True
                    self.assertNotEqual(action['sender'], 'alice')
        self.assertTrue(found_bob)

    @testutil.psinode_test
    def test_timeout(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer'])
        a.install(sources=[testutil.test_packages()], packages=['Loop'])

        with self.assertRaises(TransactionError) as ctx:
            a.push_action('loop', 'loop', 'loop', {})

        self.assertIn("timed out", ctx.exception.trace['error'])

if __name__ == '__main__':
    testutil.main()
