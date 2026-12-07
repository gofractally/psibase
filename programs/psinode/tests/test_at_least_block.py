#!/usr/bin/python

# A query may name the block it wants to be answered at or after
# (gofractally/psibase#2425): `Psibase-At-Least-Block: N`. The node answers
# at once if its head is there, and otherwise holds the request until block
# N is published or a block interval and half a second have passed. An
# answer that was held says for how long (`Psibase-Waited`, milliseconds);
# the stamp of every answer (gofractally/psibase#2357) says what it was read
# at.
#
# The Rust node has this; the C++ node's twin follows, and until then this
# file is run against psinode-rs only (rust/CMakeLists.txt).

from predicates import *
from services import Transact
from psibase import Transaction, Action
import testutil
import threading
import time
import unittest

ASK = 'Psibase-At-Least-Block'
WAITED = 'Psibase-Waited'
NUM = 'Psibase-Block'
ID = 'Psibase-Block-Id'
EXPOSE = 'Access-Control-Expose-Headers'
QUERY = {'query': 'query { blocks(last:1) { edges { node { header { blockNum } } } } }'}

class TestAtLeastBlock(unittest.TestCase):
    @testutil.psinode_test
    def test_at_least_block(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        a.push_transaction(Transaction(a.get_tapos(timeout=30), actions=[
            Action('root', 'accounts', 'newAccount', {'name': 'reader-one', 'authService': 'auth-any', 'mode': 2})],
            claims=[]))
        a.wait(new_block())
        # A request is held only for a session: this client is signed in
        user = a.new_api()
        user.session.headers['Authorization'] = 'Bearer ' + Transact(a).login('reader-one')
        before = self.waits(a)

        # The head is at the block already: answered at once, as any query
        head = self.next_block(a)
        (num, block, waited, elapsed) = self.ask(user, head)
        self.assertGreaterEqual(num, head)
        self.assertEqual(block, num)
        self.assertIsNone(waited)
        self.assertLess(elapsed, 0.5)

        # The next block: held, and answered when it is the head. What the
        # answer holds is that block's state. (A block is a second; this is
        # asked at the start of one.)
        head = self.next_block(a)
        (num, block, waited, elapsed) = self.ask(user, head + 1)
        print('asked for %d at head %d: stamped %d after %.3f s, waited %s ms' % (head + 1, head, num, elapsed, waited))
        self.assertEqual(num, head + 1)
        self.assertEqual(block, num)
        self.assertIsNotNone(waited)
        self.assertGreater(waited, 300)
        self.assertLessEqual(waited, elapsed * 1000)
        self.assertLess(elapsed, 1.45)

        # The same for a GET
        head = self.next_block(a)
        begin = time.monotonic()
        with user.get('/common/tapos/head', service='transact', headers={ASK: str(head + 1)}) as reply:
            reply.raise_for_status()
            elapsed = time.monotonic() - begin
            self.assertEqual(int(reply.headers[NUM]), head + 1)
            self.assertGreater(int(reply.headers[WAITED]), 300)
            # A page on another origin may read it, beside the stamp
            exposed = [name.strip() for name in reply.headers[EXPOSE].split(',')]
            self.assertEqual(exposed[-3:], [NUM, ID, WAITED])
        self.assertLess(elapsed, 1.45)

        # Two blocks on: it does not come within the wait (a block interval
        # and half a second), and the answer is what the node has then. Its
        # stamp is below what was asked for, which is how a client tells.
        head = self.next_block(a)
        (num, block, waited, elapsed) = self.ask(user, head + 2)
        print('asked for %d at head %d: stamped %d after %.3f s, waited %s ms' % (head + 2, head, num, elapsed, waited))
        self.assertEqual(num, head + 1)
        self.assertEqual(block, num)
        self.assertGreaterEqual(waited, 1500)
        self.assertLess(elapsed, 1.95)

        # Further than three blocks: not waited for
        head = self.next_block(a)
        (num, _, waited, elapsed) = self.ask(user, head + 4)
        self.assertLessEqual(num, head + 1)
        self.assertIsNone(waited)
        self.assertLess(elapsed, 0.5)

        # No session: not held
        head = self.next_block(a)
        (num, _, waited, elapsed) = self.ask(a, head + 1)
        self.assertEqual(num, head)
        self.assertIsNone(waited)
        self.assertLess(elapsed, 0.5)

        # Not a block number: the header is not there
        (num, _, waited, elapsed) = self.ask(user, 'next')
        self.assertIsNone(waited)
        self.assertLess(elapsed, 0.5)

        # A pushed transaction is not a query: it is not held for the block
        # it names (which never comes within the wait), and is applied
        head = self.next_block(a)
        trx = Transaction(a.get_tapos(), actions=[
            Action('transact', 'transact', 'setSnapTime', {'seconds': 1000000})], claims=[])
        begin = time.monotonic()
        with user.post('/push_transaction?wait_for=applied', service='transact',
                       headers={'Content-Type': 'application/octet-stream', ASK: str(head + 3)},
                       data=a.pack_signed_transaction(trx, [])) as reply:
            reply.raise_for_status()
            elapsed = time.monotonic() - begin
            self.assertIsNone(reply.json()['error'])
            self.assertNotIn(WAITED, reply.headers)
        self.assertLess(elapsed, 1.45)

        # The node counted each: three held and answered at their block, one
        # whose wait ended, one too far, one without a session
        after = self.waits(a)
        print('queryWaits: %s' % after)
        counted = {name: after[name] - before[name] for name in after}
        self.assertEqual(counted, {'parked': 3, 'atBlock': 2, 'waitEnded': 1,
                                   'sessionLimit': 0, 'noSession': 1, 'tooFar': 1})

    @testutil.psinode_test
    def test_session_limit(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        a.push_transaction(Transaction(a.get_tapos(timeout=30), actions=[
            Action('root', 'accounts', 'newAccount', {'name': 'reader-one', 'authService': 'auth-any', 'mode': 2})],
            claims=[]))
        a.wait(new_block())
        token = Transact(a).login('reader-one')
        def client():
            api = a.new_api()
            api.session.headers['Authorization'] = 'Bearer ' + token
            return api
        clients = [client() for i in range(12)]
        for c in clients:
            self.ask(c, 1)
        before = self.waits(a)

        # A session has eight held at a time; what it asks beyond that is
        # answered at once. Twelve at the start of a block, for the next.
        head = self.next_block(a)
        results = [None] * len(clients)
        def run(i):
            results[i] = self.ask(clients[i], head + 1)
        threads = [threading.Thread(target=run, args=(i,)) for i in range(len(clients))]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        held = [r for r in results if r[2] is not None]
        at_once = [r for r in results if r[2] is None]
        print('held: %s' % [(r[0], r[2]) for r in held])
        print('at once: %s' % [r[0] for r in at_once])
        self.assertEqual(len(held), 8)
        for (num, block, waited, elapsed) in held:
            self.assertEqual(num, head + 1)
            self.assertEqual(block, num)
        for (num, block, waited, elapsed) in at_once:
            self.assertEqual(num, head)
        after = self.waits(a)
        counted = {name: after[name] - before[name] for name in after}
        self.assertEqual(counted, {'parked': 8, 'atBlock': 8, 'waitEnded': 0,
                                   'sessionLimit': 4, 'noSession': 0, 'tooFar': 0})

    def ask(self, api, block):
        '''A query that names a block: (the block it is stamped with, the head
        block its answer holds, the milliseconds it was held or None, the
        seconds it took)'''
        begin = time.monotonic()
        with api.post('/graphql', service='explorer', json=QUERY, headers={ASK: str(block)}) as reply:
            reply.raise_for_status()
            elapsed = time.monotonic() - begin
            self.assertEqual(len(reply.raw.headers.getlist(NUM)), 1, reply.raw.headers)
            self.assertLessEqual(len(reply.raw.headers.getlist(WAITED)), 1, reply.raw.headers)
            waited = reply.headers.get(WAITED)
            if waited is not None:
                self.assertRegex(waited, r'\A(0|[1-9][0-9]*)\Z')
                self.assertIn(WAITED, [name.strip() for name in reply.headers[EXPOSE].split(',')])
                waited = int(waited)
            else:
                self.assertNotIn(WAITED, reply.headers.get(EXPOSE, ''))
            return (int(reply.headers[NUM]),
                    reply.json()['data']['blocks']['edges'][0]['node']['header']['blockNum'],
                    waited, elapsed)

    def waits(self, node):
        '''The node's count of what became of such queries'''
        with node.get('/native/admin/perf', service='x-admin') as reply:
            reply.raise_for_status()
            return reply.json()['queryWaits']

    def next_block(self, node):
        '''Returns the head as soon as it has changed'''
        head = node.get_block_header()['blockNum']
        while True:
            now = node.get_block_header()['blockNum']
            if now != head:
                return now
            time.sleep(0.01)

if __name__ == '__main__':
    testutil.main()
