#!/usr/bin/python

# Every answer a service gives says which block it was read at
# (gofractally/psibase#2357): the node adds Psibase-Block and
# Psibase-Block-Id to the reply, and nothing else can.

from predicates import *
from test_psibase import TestPackage, make_package_repository
from services import XAdmin, Transact
from psibase import Transaction, Action
from psinode import TransactionError, push_reply_trace
import testutil
import os
import re
import tempfile
import threading
import time
import unittest

NUM = 'Psibase-Block'
ID = 'Psibase-Block-Id'
GONE = 'Psibase-In-Block'    # no reply has it (gofractally/psibase#2419)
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
    def test_block_reply(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())

        # The reply that says a transaction is in a block
        # (gofractally/psibase#2419, packages/system/Transact/PUSH-LEVELS.md)
        # names the block in its body, with its id. The node holds the reply
        # until that block is its head, so the block the reply is stamped
        # with is the block the transaction is in: the same number and the
        # same id, which is the id the chain has for it.
        trx = Transaction(a.get_tapos(), actions=[
            Action('transact', 'transact', 'setSnapTime', {'seconds': 1000000})], claims=[])
        packed = a.pack_signed_transaction(trx, [])
        with a.post('/push_transaction?wait_for=block', service='transact',
                    headers={'Content-Type': 'application/octet-stream'}, data=packed) as reply:
            reply.raise_for_status()
            body = reply.json()
            (num, id) = self.stamp(reply)
            head = self.head(a)
            # No header names the block: Psibase-In-Block is gone
            self.assertNotIn(GONE, reply.headers)
            self.assertNotIn(GONE, reply.headers[EXPOSE])
        self.assertEqual((body['level'], body['outcome']), ('block', 'ok'))
        self.assertIsNone(body['trace']['error'])
        self.assertRegex(body['id'], r'\A[0-9a-f]{64}\Z')
        self.assertIsNone(body.get('head'))
        self.assertEqual(body['block'], {'number': num, 'id': id})
        # It was the head when the reply came
        self.assertGreaterEqual(head, num)
        self.assertEqual(self.block_id(a, num), id)

    @testutil.psinode_test
    def test_repush_in_a_block(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.install(sources=[testutil.test_packages()], packages=['Counter'])
        a.wait(new_block())

        # A transaction that is pushed again, byte for byte (the same id),
        # after it was applied is in the block it was applied in and in no
        # other (gofractally/psibase#2368). The answer to a second push,
        # while that block is not final, is the first application told
        # again from the record: it names the same block, and it is read
        # at that block or a later one, so that what it is stamped with
        # has the transaction (gofractally/psibase#2419).
        def push(packed):
            begin = time.monotonic()
            (status, trace, named, num) = self.push(a, packed)
            self.assertEqual(status, 200, trace)
            return (trace, named, num, time.monotonic() - begin)

        packed = self.inc(a, 'counter')
        (trace, first, _, _) = push(packed)
        self.assertIsNone(trace['error'])
        self.assertEqual(self.value(trace), 1)
        self.assertIsNotNone(first)

        # Pushed again at once. The first reply was held until its block
        # was the head, so this is the answer from the record of the
        # application: the same trace and the same block.
        (trace, named, num, _) = push(packed)
        print('first push in block %d; pushed again at once: in block %s, stamped %d' % (first, named, num))
        self.assertIsNone(trace['error'])
        self.assertEqual(self.value(trace), 1)
        self.assertEqual(named, first)
        self.assertGreaterEqual(num, first)

        # The answer from the record comes at once and not from the end of
        # a later block (the next block ends a second from now), and it is
        # read at the head. (The moment is found by looking: a push whose
        # answer is not back before the next block is made again with a
        # new transaction.)
        for attempt in range(5):
            packed = self.inc(a, 'counter')
            (trace, first, _, _) = push(packed)
            self.assertIsNone(trace['error'])
            count = self.value(trace)
            # The reply came when its block was the head, not before
            self.assertGreaterEqual(self.head(a), first)
            (trace, named, num, elapsed) = push(packed)
            header = a.get_block_header()
            print('in block %d; pushed again: stamped %d after %.3f s; then head %d' % (
                first, num, elapsed, header['blockNum']))
            if header['blockNum'] == first:
                break
        # The block of record was the head before the push and after its
        # answer
        self.assertEqual(header['blockNum'], first)
        self.assertLess(elapsed, 0.5)
        self.assertIsNone(trace['error'])
        self.assertEqual(self.value(trace), count)
        self.assertEqual(named, first)
        self.assertEqual(num, first)

        # Blocks later the block is final, nobody waits, and the record is
        # gone: the same bytes are tried, and the trial refuses them as
        # already in the chain. No block is named.
        while self.head(a) < first + 4:
            time.sleep(0.1)
        (trace, named, _, _) = push(packed)
        self.assertIsNone(named)
        self.assertIn('duplicate transaction', trace['error'])

        # and each took effect once
        (trace, _, _, _) = push(self.inc(a, 'counter'))
        self.assertIsNone(trace['error'])
        self.assertEqual(self.value(trace), count + 1)

    @testutil.psinode_test
    def test_push_after(self, cluster):
        # a produces; b follows it
        (a, b) = cluster.complete(*testutil.generate_names(2))
        a.boot(packages=['Minimal', 'Explorer'])
        a.install(sources=[testutil.test_packages()], packages=['Counter'])
        a.wait(new_block())
        self.accounts(a, ['pusher-one'])
        b.wait(new_block())
        # A node holds a transaction for a request that says which account
        # it is from: the pushes that are to be held carry a session
        user = self.session(a, 'pusher-one')

        # A transaction that says which block it must be tried at or after
        # (`after`, gofractally/psibase#2368): the node holds it, untried,
        # until that block is its head, and it is applied: never refused.
        #
        # The reply that says a transaction is in a block comes when that
        # block is the head (gofractally/psibase#2419), so one that depends
        # on it needs no `after`: tried at once, the account the second is
        # sent by exists. What is held here is a push that names the block
        # after the first one's, which is above the head.
        count = 0
        for name in ['alice-push', 'bobby-push', 'carol-push', 'david-push', 'erica-push']:
            (status, trace, first, num) = self.push(a, self.create(a, name))
            self.assertEqual(status, 200)
            self.assertIsNone(trace['error'])
            self.assertIsNotNone(first)
            # The reply of the level block is stamped with its block
            self.assertEqual(num, first)
            if name == 'alice-push':
                # with no `after`, and no session: not refused
                (status, trace, second, _) = self.push(a, self.inc(a, name))
                self.assertEqual(status, 200, trace)
                self.assertIsNone(trace['error'])
                count += 1
                self.assertEqual(self.value(trace), count)
                self.assertGreater(second, first)
                continue
            (status, trace, second, _) = self.push(user, self.inc(a, name), after=first + 1)
            self.assertEqual(status, 200, trace)
            self.assertIsNone(trace['error'])
            count += 1
            self.assertEqual(self.value(trace), count)
            # It was tried once the block it named was the head, so it is
            # in a block after that one
            self.assertGreater(second, first + 1)
            print('%s: created in block %d, its transaction, held for block %d, in block %d' % (name, first, first + 1, second))

        # Held with final to wait for, and with nothing said (which is to
        # wait for final): the same, and the reply is the one such a push
        # gets: it names the block the transaction is in, and is read at
        # that block or a later one
        for (name, query) in [('fiona-push', 'wait_for=final'), ('gregg-push', None)]:
            (status, trace, first, _) = self.push(a, self.create(a, name))
            self.assertIsNone(trace['error'])
            (status, trace, named, num) = self.push(user, self.inc(a, name), after=first + 1, query=query)
            self.assertEqual(status, 200, trace)
            self.assertIsNone(trace['error'])
            count += 1
            self.assertEqual(self.value(trace), count)
            self.assertGreater(named, first + 1)
            self.assertGreaterEqual(num, named)

        # The same transaction pushed again while it is held, by somebody
        # else and with no block named, waits with the first: it is not
        # tried on the side (it would then be in an earlier block than the
        # one it is held for) and it is applied once.
        (status, trace, first, _) = self.push(a, self.create(a, 'henry-push'))
        self.assertIsNone(trace['error'])
        packed = self.inc(a, 'henry-push')
        def second():
            time.sleep(0.05)
            return self.push(a, packed)
        replies = self.together([lambda: self.push(user, packed, after=first + 1), second])
        count += 1
        for (status, trace, named, _) in replies:
            self.assertEqual(status, 200, trace)
            self.assertIsNone(trace['error'])
            self.assertEqual(self.value(trace), count)
            self.assertGreater(named, first + 1)
        self.assertEqual(replies[0][2], replies[1][2])
        (status, trace, _, _) = self.push(a, self.inc(a, 'henry-push'))
        count += 1
        self.assertEqual(self.value(trace), count)

        # `after` at or below the head changes nothing, with either thing to
        # wait for and with none, and needs no session
        for (query, after) in [('wait_for=block', self.head(a)), ('wait_for=block', 1),
                               ('wait_for=final', self.head(a)), (None, self.head(a))]:
            (status, trace, named, num) = self.push(a, self.inc(a, 'alice-push'), after=after, query=query)
            self.assertEqual(status, 200, trace)
            self.assertIsNone(trace['error'])
            if query == 'wait_for=block':
                self.assertEqual(named, num)
            else:
                self.assertGreaterEqual(num, named)

        # A transaction that was held and then fails its trial is refused as
        # a trial refuses: a trace with the error, not a word about blocks
        (status, trace, first, _) = self.push(a, self.inc(a, 'alice-push'))
        self.assertIsNone(trace['error'])
        (status, trace, named, _) = self.push(user, self.create(a, 'alice-push'), after=first + 1)
        self.assertEqual(status, 200, trace)
        self.assertIn('account already exists', trace['error'])
        self.assertIsNone(named)
        # and so is one whose sender does not pass the first check
        (status, trace, first, _) = self.push(a, self.inc(a, 'alice-push'))
        self.assertIsNone(trace['error'])
        (status, trace, named, _) = self.push(user, self.inc(a, 'grace-push'), after=first + 1)
        self.assertEqual(status, 200, trace)
        self.assertIsNotNone(trace['error'])
        print('held, then refused at the first check: %s' % trace['error'])
        self.assertIsNone(named)

        # The furthest block a node holds for is 2 above its head, and its
        # head gets there within the time it holds for, wherever in a block
        # the push arrives. Pushed right after a block: the longest wait.
        for i in range(3):
            head = self.next_block(a)
            begin = time.monotonic()
            (status, trace, named, _) = self.push(user, self.inc(a, 'alice-push'), after=head + 2)
            print('2 blocks above the head: applied in block %s after %.2f s' % (named, time.monotonic() - begin))
            self.assertEqual(status, 200, trace)
            self.assertIsNone(trace['error'])
            self.assertGreater(named, head + 2)

        # A block further above the head than that: refused at once, in
        # words, and not as a trial refuses
        for ahead in [3, 10]:
            head = self.head(a)
            begin = time.monotonic()
            (status, text, named, num) = self.push(user, self.inc(a, 'alice-push'), after=head + ahead)
            self.assertEqual(status, 409, text)
            self.assertRegex(text, r'\ANot tried: the transaction asked to be tried at or after block %d, which is more than 2 blocks above this node\'s head, block \d+\.\Z' % (head + ahead))
            self.assertIsNone(named)
            self.assertLess(time.monotonic() - begin, 1)

        # `after` is a block number or it is left out
        for after in ['soon', '', '-1', '1.5', '+7', '0x10', '4294967296', '99999999999999999999']:
            (status, text, _, _) = self.push(user, self.inc(a, 'alice-push'), after=after)
            self.assertEqual(status, 400, (after, text))
            self.assertEqual(text, 'The after parameter of push_transaction is a block number.')

        # A block the head does not reach: b no longer hears of blocks. It
        # holds the transaction for 3 seconds, then says in words that it
        # was not tried.
        (status, trace, _, _) = self.push(a, self.inc(a, 'alice-push'))
        self.assertIsNone(trace['error'])
        count = self.value(trace)
        b.wait(lambda node: self.head(node) >= self.head(a) - 1)
        onb = self.session(b, 'pusher-one')
        b.disconnect(a)
        time.sleep(2)
        head = self.head(b)
        # Sequenced: it is pushed once more at the end, long after a
        # transaction made for now would have expired
        packed = self.inc(b, 'alice-push', sequenced=True)
        begin = time.monotonic()
        (status, text, named, num) = self.push(onb, packed, after=head + 2)
        elapsed = time.monotonic() - begin
        print('given up after %.2f s: %s' % (elapsed, text))
        self.assertEqual(status, 409)
        self.assertEqual(text, "Not tried: the transaction asked to be tried at or after block %d, and this node's head, block %d, did not reach it in 3 seconds." % (head + 2, head))
        self.assertIsNone(named)
        self.assertEqual(num, head)
        # The push itself was held that long
        self.assertGreaterEqual(elapsed, 2.9)
        self.assertLess(elapsed, 6)
        # It was not applied, there or anywhere. b is connected again and
        # hands on whatever it has to hand on; blocks later the counter is
        # where it was,
        b.connect(a)
        b.wait(lambda node: self.head(node) >= self.head(a) - 1)
        for i in range(3):
            self.next_block(a)
        (status, trace, _, _) = self.push(a, self.inc(a, 'alice-push'))
        self.assertIsNone(trace['error'])
        self.assertEqual(self.value(trace), count + 1)
        # and the transaction that was given up is still one the chain has
        # not seen: pushed now, it is applied
        (status, trace, _, _) = self.push(a, packed)
        self.assertEqual(status, 200, trace)
        self.assertIsNone(trace['error'])
        self.assertEqual(self.value(trace), count + 2)

    @testutil.psinode_test
    def test_hold_bounds(self, cluster):
        # What a node will hold for a later block is bounded on every side
        # (gofractally/psibase#2368): who for, how much for each, how large,
        # and how much in all.
        (a, b) = cluster.complete(*testutil.generate_names(2))
        a.boot(packages=['Minimal', 'Explorer'])
        a.install(sources=[testutil.test_packages()], packages=['Counter'])
        a.wait(new_block())
        names = ['holder-%s' % (chr(ord('a') + i)) for i in range(17)]
        self.accounts(a, names + ['sender-one'])
        a.wait(new_block())

        # What frees room, first: a held transaction that is tried. One
        # account has 4 held, all are applied, and it can have 4 held again.
        user = self.session(a, names[0])
        for i in range(2):
            packed = [self.inc(a, 'sender-one') for k in range(5)]
            self.next_block(a)
            (status, trace, first, _) = self.push(a, packed.pop())
            self.assertIsNone(trace['error'])
            # (all of them were held: the block after it was not the head yet)
            self.assertLess(self.head(a), first + 1)
            replies = self.together([lambda p=p: self.push(user, p, after=first + 1) for p in packed])
            for (status, trace, named, _) in replies:
                self.assertEqual(status, 200, trace)
                self.assertIsNone(trace['error'])
                self.assertGreater(named, first + 1)

        # The rest is asked of b, which no longer hears of blocks: what it
        # holds, it holds for 3 seconds, and then gives up.
        b.wait(lambda node: self.head(node) >= self.head(a) - 1)
        users = [self.session(b, name) for name in names]
        b.disconnect(a)
        time.sleep(2)
        head = self.head(b)
        after = head + 1
        def small():
            return self.inc(b, 'sender-one')
        def large(size=63000):
            return self.inc(b, 'sender-one', key='k' * size)
        GIVEN_UP = "Not tried: the transaction asked to be tried at or after block %d, and this node's head, block %d, did not reach it in 3 seconds." % (after, head)
        FULL = 'Not tried: this node already holds as much as it holds for a later block (64 transactions or 1048576 bytes).'
        def held(reply):
            # The push was held and then given up
            (status, text, named, num) = reply
            self.assertEqual((status, text), (409, GIVEN_UP))
            self.assertIsNone(named)

        # No session: not held and not tried, said at once and in words
        begin = time.monotonic()
        (status, text, named, num) = self.push(b, small(), after=after)
        self.assertEqual(status, 401)
        self.assertEqual(text, "Not tried: the transaction asked to be tried at or after block %d, which is above this node's head, block %d. A node holds a transaction for a later block only for a request that carries an account's session." % (after, head))
        self.assertIsNone(named)
        self.assertEqual(num, head)
        self.assertLess(time.monotonic() - begin, 1)

        # A transaction larger than what is held: the same
        packed = large(66000)
        begin = time.monotonic()
        (status, text, named, num) = self.push(users[0], packed, after=after)
        self.assertEqual(status, 413)
        self.assertEqual(text, "Not tried: the transaction asked to be tried at or after block %d, which is above this node's head, block %d, and is %d bytes. A node holds a transaction of at most 65536 bytes for a later block." % (after, head, len(packed)))
        self.assertIsNone(named)
        self.assertLess(time.monotonic() - begin, 1)

        # One account: 4 are held and the fifth is not. Another account's
        # is. When the 4 have been given up there is room for it again.
        def hold(api, count):
            # (made first: the pushes are then sent together)
            packed = [small() for k in range(count)]
            return self.start([lambda p=p: self.push(api, p, after=after) for p in packed])
        begin = time.monotonic()
        four = hold(users[0], 4)
        time.sleep(0.5)
        (status, text, named, num) = self.push(users[0], small(), after=after)
        self.assertEqual(status, 429)
        self.assertEqual(text, 'Not tried: this node already holds 4 transactions of %s for a later block, which is as many as it holds for one account.' % names[0])
        self.assertIsNone(named)
        other = hold(users[1], 1)
        for reply in self.finish(four):
            held(reply)
        # they were held for the 3 seconds
        self.assertGreaterEqual(time.monotonic() - begin, 2.9)
        held(self.finish(other)[0])
        held(self.push(users[0], small(), after=after))

        # A client that goes away while its transaction is held: it is
        # given up like any other and its room is free again
        gone = users[2]
        def abandon(packed):
            try:
                with gone.post('/push_transaction?wait_for=block&after=%d' % after, service='transact',
                               headers={'Content-Type': 'application/octet-stream'}, data=packed, timeout=0.5) as reply:
                    return reply.status_code
            except Exception as e:
                return type(e).__name__
        left = self.together([lambda p=p: abandon(p) for p in [small() for k in range(4)]])
        print('clients that went away: %s' % left)
        for outcome in left:
            self.assertIn('Timeout', str(outcome))
        # (still held: this account has no room)
        (status, text, _, _) = self.push(gone, small(), after=after)
        self.assertEqual(status, 429, text)
        time.sleep(3.5)
        for reply in self.finish(hold(gone, 4)):
            held(reply)

        # The node: 64 are held, 4 each for 16 accounts, and no more for
        # anybody, whoever asks. When they have been given up there is room.
        packed = [small() for k in range(64)]
        probe = small()
        begin = time.monotonic()
        all = self.start([lambda p=p: self.push(users[0], p, after=after) for p in packed[:4]])
        time.sleep(0.3)
        rest = self.start([lambda u=u, p=p: self.push(u, p, after=after)
                           for (u, p) in zip([u for u in users[1:16] for k in range(4)], packed[4:])])
        self.wait_full(users[0], lambda: probe, after)
        (status, text, named, num) = self.push(users[16], small(), after=after)
        print('64 held after %.2f s' % (time.monotonic() - begin))
        self.assertEqual(status, 503)
        self.assertEqual(text, FULL)
        self.assertIsNone(named)
        self.assertEqual(num, head)
        replies = self.finish(all) + self.finish(rest)
        self.assertEqual(len(replies), 64)
        for reply in replies:
            held(reply)
        held(self.push(users[16], small(), after=after))

        # The same for bytes: 16 transactions of 63 kB are held and a
        # seventeenth is not, until those have been given up
        packed = [large() for k in range(17)]
        self.assertLessEqual(sum(len(p) for p in packed[:16]), 1048576)
        self.assertGreater(sum(len(p) for p in packed), 1048576)
        all = self.start([lambda p=p: self.push(users[0], p, after=after) for p in packed[:4]])
        time.sleep(0.3)
        rest = self.start([lambda u=u, p=p: self.push(u, p, after=after)
                           for (u, p) in zip([u for u in users[1:4] for k in range(4)], packed[4:16])])
        self.wait_full(users[0], lambda: packed[16], after)
        (status, text, _, _) = self.push(users[4], packed[16], after=after)
        self.assertEqual((status, text), (503, FULL))
        # (it is the bytes: a small one is held)
        one = hold(users[5], 1)
        for reply in self.finish(all) + self.finish(rest):
            held(reply)
        held(self.finish(one)[0])
        held(self.push(users[4], packed[16], after=after))

    @testutil.psinode_test
    def test_held_push_of_a_hosts_account(self, cluster):
        # A push over HTTP is the node's gateway asking, with nobody signed
        # in (gofractally/psibase#3521): at the first look, in the trial,
        # and when a push that was held for a later block is tried. An
        # account on auth-any that has host data is left to its host: no
        # such push is let in as it, and nobody signs in as it at /login.
        # An open account is answered as before at each of these.
        #
        # (The cases of the first look and the trial are in
        # packages/system/Transact/test/Transact-test.cpp; the tester has
        # no timers, so the try of a held push is shown here, on a node.)
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.install(sources=[testutil.test_packages()], packages=['Counter'])
        a.wait(new_block())
        self.accounts(a, ['holder-one', 'hosted-one'])
        a.wait(new_block())
        user = self.session(a, 'holder-one')

        # While it is open, hosted-one counts, signs in, and gives itself
        # host data, all over HTTP
        (status, trace, _, _) = self.push(a, self.inc(a, 'hosted-one'))
        self.assertEqual(status, 200, trace)
        self.assertIsNone(trace['error'])
        count = self.value(trace)
        self.session(a, 'hosted-one')
        a.push_action('hosted-one', 'auth-any', 'setHost', {'data': '010203'})
        refused = 'Authorization for hosted-one -> counter::inc failed'
        def words(said):
            return said if isinstance(said, str) else str(said.get('error'))

        # From then on nobody signs in as it at /login
        with self.assertRaises(Exception) as login:
            self.session(a, 'hosted-one')
        self.assertIn('400', str(login.exception))
        # A push as it is refused at the first look
        (status, said, named, _) = self.push(a, self.inc(a, 'hosted-one'))
        self.assertEqual(status, 500, said)
        self.assertIn(refused, words(said))
        # A push as it that is held for a later block, by a request that is
        # signed in as another account, is refused when it is tried: it is
        # answered when the block it named is the head, and is in no block
        head = self.next_block(a)
        (status, said, named, _) = self.push(user, self.inc(a, 'hosted-one'), after=head + 2)
        self.assertIsNone(named, said)
        self.assertIn(refused, words(said))
        self.assertGreaterEqual(self.head(a), head + 2)
        # None of these counted: the open account's count is the next one
        (status, trace, _, _) = self.push(a, self.inc(a, 'holder-one'))
        self.assertEqual(status, 200, trace)
        self.assertIsNone(trace['error'])
        self.assertEqual(self.value(trace), count + 1)
        # A push of the open account that is held is applied, as before
        head = self.next_block(a)
        (status, trace, named, _) = self.push(user, self.inc(a, 'holder-one'), after=head + 2)
        self.assertEqual(status, 200, trace)
        self.assertIsNone(trace['error'])
        self.assertEqual(self.value(trace), count + 2)
        self.assertGreater(named, head + 1)

    def accounts(self, node, names):
        '''Makes accounts that anyone may act for'''
        node.push_transaction(Transaction(node.get_tapos(), actions=[
            Action('root', 'accounts', 'newAccount', {'name': name, 'authService': 'auth-any', 'mode': 2})
            for name in names], claims=[]))

    def session(self, node, account):
        '''A client of node that is signed in as account'''
        api = node.new_api()
        api.session.headers['Authorization'] = 'Bearer ' + Transact(node).login(account)
        return api

    def create(self, node, name):
        return node.pack_signed_transaction(Transaction(node.get_tapos(), actions=[
            Action('root', 'accounts', 'newAccount',
                   {'name': name, 'authService': 'auth-any', 'mode': 2})], claims=[]), [])

    made = 0
    def inc(self, node, sender, key='', sequenced=False):
        '''A transaction that counts. `id` makes each a transaction of its
        own: two made in the same second on the same head would otherwise be
        one. (The test service counts under the empty key, whatever it is
        given.)

        It is to be pushed at once: it expires 8 seconds after the head
        block it was made on. `sequenced`: one that is kept and pushed
        later; it is good for 120 blocks.'''
        TestBlockStamp.made += 1
        tapos = node.get_sequenced_tapos(sender) if sequenced else node.get_tapos()
        return node.pack_signed_transaction(Transaction(tapos, actions=[
            Action(sender, 'counter', 'inc', {'key': key, 'id': TestBlockStamp.made})], claims=[]), [])

    def next_block(self, node):
        '''Returns the head as soon as it has changed'''
        head = self.head(node)
        while True:
            now = self.head(node)
            if now != head:
                return now
            time.sleep(0.01)

    def start(self, calls):
        '''Makes the calls at once, each in a thread of its own'''
        results = [None] * len(calls)
        def run(i):
            try:
                results[i] = calls[i]()
            except Exception as e:
                results[i] = e
        threads = [threading.Thread(target=run, args=(i,)) for i in range(len(calls))]
        for thread in threads:
            thread.start()
        return (threads, results)

    def finish(self, started):
        (threads, results) = started
        for thread in threads:
            thread.join()
        for result in results:
            if isinstance(result, Exception):
                raise result
        return results

    def together(self, calls):
        return self.finish(self.start(calls))

    def wait_full(self, api, make, after):
        '''Returns when the node holds as much as it holds: a push by api
        that asks to be held is then answered 503. api is an account that
        already has as many held as one account may, so that until then it
        is answered 429 and asking holds nothing.'''
        end = time.monotonic() + 2
        while True:
            (got, text, _, _) = self.push(api, make(), after=after)
            if got == 503:
                return
            self.assertEqual(got, 429, text)
            self.assertLess(time.monotonic(), end, 'not held in time')
            time.sleep(0.02)

    def push(self, node, packed, after=None, query='wait_for=block'):
        '''Pushes a packed transaction. Returns the status, the trace (or the
        text, if the transaction was not accepted: a refusal is words), the
        number of the block the reply names as the transaction's (None if
        it names none), and the block the reply is stamped with.'''
        args = [query] if query else []
        if after is not None:
            args.append('after=%s' % after)
        with node.post('/push_transaction' + ('?' + '&'.join(args) if args else ''), service='transact',
                       headers={'Content-Type': 'application/octet-stream'}, data=packed) as reply:
            self.assertNotIn(GONE, reply.headers)
            (num, id) = self.stamp(reply) if NUM in reply.headers else (None, None)
            if reply.status_code != 200:
                return (reply.status_code, reply.text, None, num)
            body = reply.json()
            try:
                trace = push_reply_trace(reply)
                # In a block, which the reply is read at or after
                block = body['block']
                self.assertIn(body['level'], ['block', 'final'])
                self.assertRegex(block['id'], r'\A[0-9a-f]{64}\Z')
                self.assertGreaterEqual(num, block['number'])
                if num == block['number']:
                    self.assertEqual(id, block['id'])
                return (200, trace, block['number'], num)
            except TransactionError as e:
                # In no block, and the reply says so by naming none
                self.assertIsNone(body.get('block'))
                return (200, e.trace, None, num)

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
        # and nothing names a block the answer is "in"
        self.assertNotIn(GONE, reply.headers)
        self.assertNotIn(GONE, exposed)
        return (int(num), id)

    def assertUnstamped(self, reply):
        self.assertNotIn(NUM, reply.headers)
        self.assertNotIn(ID, reply.headers)

if __name__ == '__main__':
    testutil.main()
