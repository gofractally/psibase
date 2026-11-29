#!/usr/bin/python

# The tokens2 live view, end to end on a node (gofractally/psibase#2311):
# the service emits, the node filters by reader and delivers over
# WebSockets, and what each connection received is recorded together with
# the query before and the query after.
#
# This test checks what a node alone can show: who is sent what. The
# recording it writes (TOKENS2_RECORDING, default
# /tmp/tokens2-recording.json) is replayed by the plugin's own code in
# `cargo test -p tokens2-plugin --test replay`, which checks that
# applying the recorded events to the first query gives the second.

import asyncio
import json
import os
import shutil
import struct
import testutil
import unittest
import urllib3
import websockets
from predicates import *
from services import Transact

SUBSCRIBED, EVENTS, RESET = 0, 1, 2
SERVICE = 'tokens2'
RECORDING = os.environ.get('TOKENS2_RECORDING', '/tmp/tokens2-recording.json')

# The numbers of the service's events (tokens2-core, events.rs)
PUBLIC_EVENTS = {0, 1, 2, 13, 14, 15, 16}

SNAPSHOT = '''block sysToken userFlags
  tokens { id precision flags nft issued burned maxIssued policy hooks iconHash }
  balances { tokenId amount }
  pending { creditor debitor tokenId amount }
  balFlags { tokenId flags }
  subs
  subBalances { sub tokenId amount }'''

def websocket_url(node, path='/', service=None):
    url = urllib3.util.parse_url(node.url)
    host = service + '.' + url.host if service is not None else url.host
    return urllib3.util.Url('ws', url.auth, host, url.port, path).url

def parse(message):
    '''(kind, block, [body])'''
    assert isinstance(message, bytes), message
    kind, block = struct.unpack_from('<BI', message, 0)
    bodies = []
    if kind == EVENTS:
        (n,) = struct.unpack_from('<I', message, 5)
        sizes = struct.unpack_from('<%dI' % n, message, 9)
        pos = 9 + 4 * n
        for size in sizes:
            bodies.append(bytes(message[pos:pos + size]))
            pos += size
        assert pos == len(message)
    return kind, block, bodies

def event_index(body):
    '''which of the service's events a body is'''
    (_, type_) = struct.unpack_from('<QQ', body, 0)
    low = type_ & ((1 << 56) - 1)
    assert low and low & (low - 1) == 0, type_
    return low.bit_length() - 1

class Reader:
    '''One connection: who it is signed in as, and everything it was sent.'''
    def __init__(self, node, name, token, watch=()):
        self.node = node
        self.name = name
        self.token = token
        self.watch = list(watch)
        self.blocks = []
        self.after = None
        self.websocket = None
        self.task = None
    def query(self):
        watch = '[' + ','.join(str(t) for t in self.watch) + ']'
        if self.name is None:
            q = '{ publicView(watch: %s) { %s } }' % (watch, SNAPSHOT)
        else:
            q = '{ wallet(user: "%s", watch: %s) { %s } }' % (self.name, watch, SNAPSHOT)
        return self.node.graphql(SERVICE, q, token=self.token)
    async def start(self, connect):
        self.websocket = await connect(self.token)
        await self.websocket.send(json.dumps({'filters': [{'service': SERVICE}]}))
        kind, block, _ = parse(await asyncio.wait_for(self.websocket.recv(), 10))
        assert kind == SUBSCRIBED, kind
        self.after = block
        self.task = asyncio.create_task(self.listen())
        # Ask after subscribing: the events of every later block follow.
        self.first = await asyncio.to_thread(self.query)
    async def listen(self):
        async for message in self.websocket:
            kind, block, bodies = parse(message)
            assert kind == EVENTS, 'the chain did not fork in this test'
            assert block > self.after
            if self.blocks:
                assert block > self.blocks[-1][0], 'blocks arrive in order'
            self.blocks.append((block, bodies))
    async def stop(self):
        self.last = await asyncio.to_thread(self.query)
        self.task.cancel()
        await self.websocket.close()
    def events(self):
        return [event_index(body) for _, bodies in self.blocks for body in bodies]
    def record(self):
        return {
            'user': self.name or '',
            'watch': self.watch,
            'first': json.dumps(self.first),
            'last': json.dumps(self.last),
            'blocks': [{'block': block, 'bodies': [body.hex() for body in bodies]}
                       for block, bodies in self.blocks],
        }

class TestTokens2Live(unittest.TestCase):
    @testutil.psinode_test
    async def test_live_view(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
        # The packages built beside psinode, unless told otherwise.
        packages = os.environ.get('TOKENS2_PACKAGES') or os.path.join(
            os.path.dirname(shutil.which(testutil.args.psinode)), 'share', 'psibase', 'packages')
        a.install(sources=[packages], packages=['Tokens2'])
        a.install_local(['XEvents'])
        a.wait(new_block())

        transact = Transact(a)
        tokens = {name: transact.login(name) for name in ('alice', 'bob')}
        url = websocket_url(a, '/subscribe', service='x-events')
        def connect(token=None):
            headers = {'Authorization': 'Bearer ' + token} if token else {}
            return websockets.unix_connect(a.socketpath, url, additional_headers=headers)
        def push_and_wait(sender, service, method, data):
            # One action to a block, so that each is applied before the
            # next is sent and the order of the events is the order here.
            a.push_action(sender, service, method, data)
            a.wait(new_block())
        def push(sender, method, data, service=SERVICE):
            return asyncio.to_thread(push_and_wait, sender, service, method, data)
        def refused(sender, method, data):
            async def run():
                with self.assertRaises(Exception):
                    await push(sender, method, data)
            return run()

        # A token exists before anybody listens, so that the first query
        # has something in it.
        await push('alice', 'create', {'precision': 4, 'max_issued': 1000000})
        a.wait(new_block())
        nft = a.graphql(SERVICE, '{ token(tokenId: 1) { nft } }')['token']['nft']
        await push('alice', 'debit', {'nftId': nft, 'memo': ''}, service='nft')
        await push('alice', 'mint', {'token_id': 1, 'amount': 5000, 'memo': 'first'})

        # A private query is the account's own.
        with self.assertRaises(Exception):
            a.graphql(SERVICE, '{ wallet(user: "alice") { block } }', token=tokens['bob'])
        with self.assertRaises(Exception):
            a.graphql(SERVICE, '{ wallet(user: "alice") { block } }')

        alice = Reader(a, 'alice', tokens['alice'])
        bob = Reader(a, 'bob', tokens['bob'])
        watcher = Reader(a, 'bob', tokens['bob'], watch=[1, 2])
        public = Reader(a, None, None, watch=[1, 2])
        nobody = Reader(a, None, None)
        readers = [alice, bob, watcher, public, nobody]
        for reader in readers:
            await reader.start(connect)

        t = {'token_id': 1}
        # Waits to be accepted; accepted in part; the rest taken back.
        await push('alice', 'credit', {**t, 'debitor': 'bob', 'amount': 300, 'memo': 'rent'})
        await push('bob', 'debit', {**t, 'creditor': 'alice', 'amount': 100, 'memo': 'thanks'})
        await push('alice', 'uncredit', {**t, 'debitor': 'bob', 'amount': 50, 'memo': ''})
        await push('bob', 'reject', {**t, 'creditor': 'alice', 'memo': 'too much'})
        # Bob asks for credits to arrive directly; the next one does.
        await push('bob', 'setUserConf', {'index': 0, 'enabled': True})
        await push('alice', 'credit', {**t, 'debitor': 'bob', 'amount': 700, 'memo': 'direct'})
        # And back, which waits, because alice has not asked.
        await push('bob', 'credit', {**t, 'debitor': 'alice', 'amount': 25, 'memo': 'change'})
        # Sub-accounts
        await push('bob', 'toSub', {**t, 'sub': 'savings', 'amount': 200})
        await push('bob', 'createSub', {'sub': 'empty'})
        await push('bob', 'fromSub', {**t, 'sub': 'savings', 'amount': 50})
        await push('bob', 'setBalConf', {**t, 'index': 1, 'enabled': True})
        # Supply: burn, recall from a balance, a sub-account and a pending amount
        await push('bob', 'burn', {**t, 'amount': 10, 'memo': 'gone'})
        await push('alice', 'recall', {**t, 'from': 'bob', 'amount': 5, 'memo': 'back'})
        await push('alice', 'recallSub', {**t, 'from': 'bob', 'sub': 'savings', 'amount': 5, 'memo': ''})
        await push('alice', 'recallPend', {**t, 'creditor': 'bob', 'debitor': 'alice', 'amount': 5, 'memo': ''})
        # The token itself
        await push('alice', 'setTokenConf', {**t, 'index': 0, 'enabled': True})
        await refused('bob', 'credit', {**t, 'debitor': 'alice', 'amount': 1, 'memo': ''})
        await push('alice', 'setTokenConf', {**t, 'index': 0, 'enabled': False})
        # A second token, which bob comes to hold while he is listening
        await push('bob', 'create', {'precision': 0, 'max_issued': 100})
        a.wait(new_block())
        nft2 = a.graphql(SERVICE, '{ token(tokenId: 2) { nft } }')['token']['nft']
        await push('bob', 'debit', {'nftId': nft2, 'memo': ''}, service='nft')
        await push('bob', 'mint', {'token_id': 2, 'amount': 40, 'memo': ''})
        await push('bob', 'credit', {'token_id': 2, 'debitor': 'alice', 'amount': 4, 'memo': 'new'})
        await push('alice', 'debit', {'token_id': 2, 'creditor': 'bob', 'amount': 4, 'memo': ''})
        # Refused actions emit nothing.
        await refused('bob', 'mint', {**t, 'amount': 1, 'memo': ''})
        await refused('alice', 'credit', {**t, 'debitor': 'bob', 'amount': 10**9, 'memo': ''})

        a.wait(new_block())
        a.wait(new_block())
        await asyncio.sleep(2)
        for reader in readers:
            await reader.stop()

        # Who was sent what. A connection that is not signed in is sent
        # only what is public.
        self.assertTrue(set(public.events()) <= PUBLIC_EVENTS, public.events())
        self.assertEqual(public.events(), nobody.events())
        # Both connections of one account are sent the same.
        self.assertEqual(bob.blocks, watcher.blocks)
        # Each party of a transfer is sent it: 7 credited, 8 debited,
        # 9 uncredited, 10 rejected, 6 transferred.
        for index in (6, 7, 8, 9, 10):
            self.assertIn(index, alice.events())
            self.assertIn(index, bob.events())
        # Bob's own sub-accounts and settings are his alone: 11 to-sub,
        # 12 from-sub, 17 settings, 18 settings for a token, 20 sub created.
        for index in (11, 12, 17, 18, 20):
            self.assertIn(index, bob.events())
            self.assertNotIn(index, alice.events())
        # A burn tells the account (4) and tells everybody the totals (13).
        self.assertIn(4, bob.events())
        self.assertNotIn(4, alice.events())
        self.assertIn(13, public.events())
        # The owner who recalled is told (5), as is the account.
        self.assertEqual(alice.events().count(5), 3)
        self.assertEqual(bob.events().count(5), 3)

        with open(RECORDING, 'w') as f:
            json.dump({'readers': [reader.record() for reader in readers]}, f)
        print('recording written to', RECORDING)

if __name__ == '__main__':
    testutil.main()
