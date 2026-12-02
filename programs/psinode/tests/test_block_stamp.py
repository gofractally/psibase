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
import unittest

NUM = 'Psibase-Block'
ID = 'Psibase-Block-Id'
IN = 'Psibase-In-Block'
EXPOSE = 'Access-Control-Expose-Headers'
FOREVER = 'max-age=31536000, immutable'

class TestBlockStamp(unittest.TestCase):
    @testutil.psinode_test
    def test_preflight(self, cluster):
        '''A preflight is answered, and says how long its answer may be kept.

        The reply to a preflight goes through the same check of the headers
        a service may set as any other reply, so a header the server adds to
        it must be one that check allows: 28f310fd9 added one that it did not,
        and every preflight was answered 500.'''
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])
        a.wait(new_block())
        root = a.url.split('//')[1].rstrip('/')
        page = {'Origin': 'https://supervisor.' + root,
                'Access-Control-Request-Method': 'POST',
                'Access-Control-Request-Headers': 'authorization, content-type'}
        # A service that answers its own preflights, one that leaves them to
        # the server, and a host that has no service at all
        for (service, path) in [('transact', '/login'), ('sites', '/graphql'),
                                ('explorer', '/graphql'), ('common-api', '/common/tapos/head'),
                                ('nothing-here', '/anything')]:
            with a.request('OPTIONS', path, service=service, headers=page) as reply:
                self.assertEqual(reply.status_code, 200, (service, path, reply.text))
                self.assertEqual(reply.headers.get('Access-Control-Max-Age'), '7200', (service, path))
                self.assertIn('Access-Control-Allow-Origin', reply.headers, (service, path))
        # Only a preflight says it
        with a.get('/common/tapos/head') as reply:
            reply.raise_for_status()
            self.assertNotIn('Access-Control-Max-Age', reply.headers)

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
