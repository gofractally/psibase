#!/usr/bin/python

# Every answer a service gives says which block it was read at
# (gofractally/psibase#2357): the node adds Psibase-Block and
# Psibase-Block-Id to the reply, and nothing else can.

from predicates import *
from test_psibase import TestPackage, make_package_repository
from services import XAdmin
from psibase import Transaction, Action
import testutil
import os
import re
import tempfile
import time
import unittest

NUM = 'Psibase-Block'
ID = 'Psibase-Block-Id'
IN = 'Psibase-In-Block'
EXPOSE = 'Access-Control-Expose-Headers'
FOREVER = 'max-age=31536000, immutable'

class TestBlockStamp(unittest.TestCase):
    @testutil.psinode_test
    def test_block_stamp(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={
            'index.html': 'foo home',
            'assets/index-DiwrgTda.js': 'foo script',
        })
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.install(sources=[testutil.test_packages()], packages=['AsyncQuery'])
        XAdmin(a).install(os.path.join(testutil.test_packages(), 'XDelay.psi'))
        a.wait(new_block())

        # A query's stamp is the head: no lower than the head before it was
        # asked, no higher than the head after it was answered, and the id is
        # that block's.
        before = self.head(a)
        with a.post('/send', service='as-query', json={'t': 'send'}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), {'t': 'send'})
            (num, id) = self.stamp(reply)
            # A page on another origin may read both
            self.assertEqual(reply.headers[EXPOSE], 'Psibase-Block, Psibase-Block-Id')
        self.assertLessEqual(before, num)
        self.assertLessEqual(num, self.head(a))
        self.assertEqual(id, self.block_id(a, num))

        # The same for a query that is answered by returning from serveSys
        before = self.head(a)
        with a.post('/graphql', service='explorer', json={'query': 'query { blocks(last:1) { edges { node { header { blockNum } } } } }'}) as reply:
            reply.raise_for_status()
            (num, id) = self.stamp(reply)
            # What the answer holds is not newer than what it says it was read at
            self.assertEqual(reply.json()['data']['blocks']['edges'][0]['node']['header']['blockNum'], num)
        self.assertLessEqual(before, num)
        self.assertEqual(id, self.block_id(a, num))

        # An answer the service itself gives up on is stamped too: it ran
        with a.post('/undefined', service='as-query', json={}) as reply:
            self.assertEqual(reply.status_code, 404)
            self.stamp(reply)

        # A reply sent by a later run carries that run's block, not the block
        # of the run the request arrived in. as-query answers /send_async
        # when the next block is applied.
        with a.post('/send', service='as-query', json={}) as reply:
            reply.raise_for_status()
            (sent, _) = self.stamp(reply)
        with a.post('/send_async', service='as-query', json={'t': 'async'}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), {'t': 'async'})
            (num, id) = self.stamp(reply)
        self.assertGreater(num, sent)
        self.assertEqual(id, self.block_id(a, num))

        # x-delay answers from a timer, seconds (and so blocks) later
        before = self.head(a)
        with a.get('/wait?seconds=5', service='x-delay') as reply:
            reply.raise_for_status()
            (num, id) = self.stamp(reply)
        after = self.head(a)
        print('deferred: head before %d, stamp %d, head after %d' % (before, num, after))
        self.assertGreaterEqual(num, before + 2)
        self.assertLessEqual(num, after)
        self.assertEqual(id, self.block_id(a, num))

        # Only the node sets the stamp: what a service puts under either name
        # is replaced, and the names are added to what the service exposed.
        before = self.head(a)
        with a.get('/claim-block', service='x-delay') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.text, 'claimed')
            (num, id) = self.stamp(reply)
            self.assertEqual(reply.headers[EXPOSE], 'X-Delay, Psibase-Block, Psibase-Block-Id')
        self.assertLessEqual(before, num)
        self.assertGreater(before, 1)
        self.assertEqual(id, self.block_id(a, num))
        # Where the node does not stamp, the service's own are still removed
        with a.get('/claim-block-cached', service='x-delay') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.text, 'claimed')
            self.assertEqual(reply.headers['Cache-Control'], 'private, Max-Age=60')
            self.assertUnstamped(reply)
            self.assertEqual(reply.headers[EXPOSE], 'X-Delay')

        # A file that is checked with the server every time is an answer like
        # any other; one that a cache may keep is not stamped, nor is a 304.
        with a.get('/index.html', 'foo') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.text, 'foo home')
            self.assertEqual(reply.headers['Cache-Control'], 'no-cache')
            (num, id) = self.stamp(reply)
            etag = reply.headers['ETag']
        self.assertEqual(id, self.block_id(a, num))
        with a.get('/assets/index-DiwrgTda.js', 'foo') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.text, 'foo script')
            self.assertEqual(reply.headers['Cache-Control'], FOREVER)
            self.assertUnstamped(reply)
            # and what the service exposed is left as it was
            self.assertNotIn('Psibase-Block', reply.headers.get(EXPOSE, ''))
        with a.get('/index.html', 'foo', headers={'If-None-Match': etag}) as reply:
            self.assertEqual(reply.status_code, 304)
            self.assertUnstamped(reply)

        # What the node says without running a service is not stamped: no
        # state was read for it.
        with a.get('/native/admin/status', service='x-admin') as reply:
            reply.raise_for_status()
            self.assertUnstamped(reply)
        with a.post('/abort', service='as-query', json={}) as reply:
            self.assertEqual(reply.status_code, 500)
            self.assertUnstamped(reply)

    @testutil.psinode_test
    def test_applied_transaction(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())

        # A query is read at a block and is in none
        with a.get('/common/tapos/head') as reply:
            reply.raise_for_status()
            self.stamp(reply)
            self.assertNotIn(IN, reply.headers)

        # The reply that says a transaction was applied is sent from inside
        # the block the transaction is in. That block is not the one the
        # reply was read at (it has no id yet): it is named beside it, and
        # the transaction's effect is in the state from that block on.
        trx = Transaction(a.get_tapos(), actions=[
            Action('transact', 'transact', 'setSnapTime', {'seconds': 1000000})], claims=[])
        packed = a.pack_signed_transaction(trx, [])
        with a.post('/push_transaction?wait_for=applied', service='transact',
                    headers={'Content-Type': 'application/octet-stream'}, data=packed) as reply:
            reply.raise_for_status()
            self.assertIsNone(reply.json()['error'])
            (num, id) = self.stamp(reply)
            self.assertEqual(len(reply.raw.headers.getlist(IN)), 1, reply.raw.headers)
            inBlock = int(reply.headers[IN])
            self.assertIn(IN, [name.strip() for name in reply.headers[EXPOSE].split(',')])
        # This asserts the only path there is today: the transaction was
        # applied in the block being produced, whose parent is the head the
        # reply was read at. A callback run while an older block is replayed
        # would name that block, and the relation to the stamp would differ.
        self.assertEqual(inBlock, num + 1)
        # The block it named becomes the head, on top of the one stamped
        while self.head(a) < inBlock:
            a.wait(new_block())
        self.assertEqual(self.block_id(a, num), id)

    @testutil.psinode_test
    def test_repush_applied(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.install(sources=[testutil.test_packages()], packages=['Counter'])
        a.wait(new_block())

        # A transaction that is pushed again, byte for byte (the same id),
        # after it was applied is in the block it was applied in and in no
        # other (gofractally/psibase#2368). Only the reply sent while it
        # was being applied names that block. The answer to a second push
        # names none: it is the first application, told again, and it is
        # read at that block or a later one, so that what it is stamped
        # with has the transaction.
        def inc(key):
            return a.pack_signed_transaction(Transaction(a.get_tapos(timeout=30), actions=[
                Action('counter', 'counter', 'inc', {'key': key, 'id': 0})], claims=[]), [])
        def push(packed):
            with a.post('/push_transaction?wait_for=applied', service='transact',
                        headers={'Content-Type': 'application/octet-stream'}, data=packed) as reply:
                reply.raise_for_status()
                (num, _) = self.stamp(reply)
                named = reply.raw.headers.getlist(IN)
                self.assertLessEqual(len(named), 1, reply.raw.headers)
                return (reply.json(), int(named[0]) if named else None, num)
        def value(trace):
            '''What inc returned: the counter after it'''
            return int.from_bytes(bytes.fromhex(trace['actionTraces'][0]['rawRetval'])[-4:], 'little')

        # (the test service counts under the empty key, whatever it is given)
        packed = inc('')
        (trace, first, _) = push(packed)
        self.assertIsNone(trace['error'])
        self.assertEqual(value(trace), 1)
        self.assertIsNotNone(first)

        # At once (the block it is in is still being produced), when that
        # block is the head, and blocks later
        again = [push(packed)]
        while self.head(a) < first:
            a.wait(new_block())
        again.append(push(packed))
        while self.head(a) < first + 4:
            a.wait(new_block())
        again.append(push(packed))
        print('first push in block %d; pushed again: %s' % (
            first, [(t['error'], named, num) for (t, named, num) in again]))
        for (trace, named, num) in again:
            self.assertIsNone(named)
            if trace['error'] is None:
                # Answered as applied: it is the first application that is
                # told, and the answer was read where it can be seen
                self.assertEqual(value(trace), 1)
                self.assertGreaterEqual(num, first)
            else:
                # Refused as already in the chain
                self.assertIn('duplicate transaction', trace['error'])
        # The one that was asked while the block was being produced, or was
        # the head, is answered as applied, and when that block is the head:
        # not blocks later, when it is final.
        self.assertIsNone(again[0][0]['error'])
        self.assertEqual(again[0][2], first)

        # and it took effect once
        (trace, _, _) = push(inc(''))
        self.assertIsNone(trace['error'])
        self.assertEqual(value(trace), 2)

    @testutil.psinode_test
    def test_push_after(self, cluster):
        # a produces; b follows it
        (a, b) = cluster.complete(*testutil.generate_names(2))
        a.boot(packages=['Minimal', 'Explorer'])
        a.install(sources=[testutil.test_packages()], packages=['Counter'])
        a.wait(new_block())
        b.wait(new_block())

        # A transaction that depends on one that was just applied
        # (gofractally/psibase#2368). The reply that says the first was
        # applied comes while its block is being produced, and a trial is
        # of the head, which is the block before: there the account the
        # second is sent by does not exist. The second says which block it
        # must be tried at or after (`after`), the node holds it, untried,
        # until that block is its head, and it is applied: never refused.
        def create(node, name):
            return node.pack_signed_transaction(Transaction(node.get_tapos(timeout=30), actions=[
                Action('root', 'accounts', 'newAccount',
                       {'name': name, 'authService': 'auth-any', 'mode': 2})], claims=[]), [])
        made = []
        def inc(node, sender):
            # `id` makes each a transaction of its own: two made in the
            # same second on the same head would otherwise be one
            made.append(None)
            return node.pack_signed_transaction(Transaction(node.get_tapos(timeout=30), actions=[
                Action(sender, 'counter', 'inc', {'key': '', 'id': len(made)})], claims=[]), [])
        count = 0
        for name in ['alice-push', 'bobby-push', 'carol-push', 'david-push', 'erica-push']:
            (status, trace, first, _) = self.push(a, create(a, name))
            self.assertEqual(status, 200)
            self.assertIsNone(trace['error'])
            self.assertIsNotNone(first)
            (status, trace, second, _) = self.push(a, inc(a, name), after=first)
            self.assertEqual(status, 200, trace)
            self.assertIsNone(trace['error'])
            count += 1
            self.assertEqual(self.value(trace), count)
            # It was tried once the first one's block was the head, so it
            # is in the block after it: held for the rest of one block
            self.assertEqual(second, first + 1)
            print('%s: created in block %d, its transaction in block %d' % (name, first, second))

        # `after` at or below the head changes nothing, with either thing to
        # wait for and with none
        for (query, after) in [('wait_for=applied', self.head(a)), ('wait_for=applied', 1),
                               ('wait_for=final', self.head(a)), (None, self.head(a))]:
            (status, trace, named, num) = self.push(a, inc(a, 'alice-push'), after=after, query=query)
            self.assertEqual(status, 200, trace)
            self.assertIsNone(trace['error'])
            if query == 'wait_for=applied':
                self.assertEqual(named, num + 1)
            else:
                self.assertIsNone(named)

        # A transaction that was held and then fails its trial is refused as
        # a trial refuses: a trace with the error, not a word about blocks
        (status, trace, first, _) = self.push(a, inc(a, 'alice-push'))
        self.assertIsNone(trace['error'])
        (status, trace, named, _) = self.push(a, create(a, 'alice-push'), after=first)
        self.assertEqual(status, 200, trace)
        self.assertIn('account already exists', trace['error'])
        self.assertIsNone(named)
        # and so is one whose sender does not pass the first check
        (status, trace, first, _) = self.push(a, inc(a, 'alice-push'))
        self.assertIsNone(trace['error'])
        (status, trace, named, _) = self.push(a, inc(a, 'grace-push'), after=first)
        self.assertEqual(status, 200, trace)
        self.assertIsNotNone(trace['error'])
        print('held, then refused at the first check: %s' % trace['error'])
        self.assertIsNone(named)

        # A block further above the head than the node holds for: refused
        # at once, in words, and not as a trial refuses
        head = self.head(a)
        begin = time.monotonic()
        (status, text, named, num) = self.push(a, inc(a, 'alice-push'), after=head + 10)
        self.assertEqual(status, 409)
        self.assertRegex(text, r'\ANot tried: the transaction asked to be tried at or after block %d, which is more than 3 blocks above this node\'s head, block \d+\.\Z' % (head + 10))
        self.assertIsNone(named)
        self.assertLess(time.monotonic() - begin, 1)
        (status, text, _, _) = self.push(a, inc(a, 'alice-push'), after='soon')
        self.assertEqual(status, 400)

        # A block the head does not reach: b no longer hears of blocks. It
        # holds the transaction for 3 seconds, then says in words that it
        # was not tried.
        b.disconnect(a)
        time.sleep(2)
        head = self.head(b)
        begin = time.monotonic()
        (status, trace, _, _) = self.push(a, inc(a, 'alice-push'))
        self.assertIsNone(trace['error'])
        count = self.value(trace)
        (status, text, named, num) = self.push(b, inc(b, 'alice-push'), after=head + 2)
        elapsed = time.monotonic() - begin
        print('given up after %.2f s: %s' % (elapsed, text))
        self.assertEqual(status, 409)
        self.assertEqual(text, "Not tried: the transaction asked to be tried at or after block %d, and this node's head, block %d, did not reach it in 3 seconds." % (head + 2, head))
        self.assertIsNone(named)
        self.assertEqual(num, head)
        self.assertGreaterEqual(elapsed, 2.9)
        self.assertLess(elapsed, 6)
        # It was not applied, there or anywhere: the next one counts on
        # from the one before it
        (status, trace, _, _) = self.push(a, inc(a, 'alice-push'))
        self.assertIsNone(trace['error'])
        self.assertEqual(self.value(trace), count + 1)

    def push(self, node, packed, after=None, query='wait_for=applied'):
        '''Pushes a packed transaction. Returns the status, the trace (or the
        text, if the node did not answer with a trace), the block the reply
        names as the transaction's, and the block it is stamped with.'''
        args = [query] if query else []
        if after is not None:
            args.append('after=%s' % after)
        with node.post('/push_transaction' + ('?' + '&'.join(args) if args else ''), service='transact',
                       headers={'Content-Type': 'application/octet-stream'}, data=packed) as reply:
            named = reply.raw.headers.getlist(IN)
            self.assertLessEqual(len(named), 1, reply.raw.headers)
            json = reply.headers.get('Content-Type', '').startswith('application/json')
            (num, _) = self.stamp(reply) if reply.status_code in (200, 409) else (None, None)
            return (reply.status_code, reply.json() if json else reply.text,
                    int(named[0]) if named else None, num)

    def value(self, trace):
        '''What counter's inc returned: the counter after it'''
        return int.from_bytes(bytes.fromhex(trace['actionTraces'][0]['rawRetval'])[-4:], 'little')

    def head(self, node):
        return node.get_block_header()['blockNum']

    def block_id(self, node, num):
        '''The id of a block, as the block after it names it'''
        def has_next(node):
            return node.get_block_header()['blockNum'] > num
        node.wait(has_next)
        header = node.get_block_header(num + 1)
        self.assertEqual(header['blockNum'], num + 1)
        return header['previous'].lower()

    def stamp(self, reply):
        '''The block a reply says it was read at: (number, id)'''
        # Each appears once, whatever the service sent
        self.assertEqual(len(reply.raw.headers.getlist(NUM)), 1, reply.raw.headers)
        self.assertEqual(len(reply.raw.headers.getlist(ID)), 1, reply.raw.headers)
        num = reply.headers[NUM]
        id = reply.headers[ID]
        self.assertRegex(num, r'\A[1-9][0-9]*\Z')
        # The block id in lowercase hex
        self.assertRegex(id, r'\A[0-9a-f]{64}\Z')
        exposed = [name.strip() for name in reply.headers[EXPOSE].split(',')]
        self.assertIn(NUM, exposed)
        self.assertIn(ID, exposed)
        return (int(num), id)

    def assertUnstamped(self, reply):
        self.assertNotIn(NUM, reply.headers)
        self.assertNotIn(ID, reply.headers)

if __name__ == '__main__':
    testutil.main()
