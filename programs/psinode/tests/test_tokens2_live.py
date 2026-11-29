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
  held { custodian account tokenId amount }'''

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
        # As a supervisor does it: the socket is opened with no credential,
        # signed in by its first message, and then subscribed.
        self.websocket = await connect()
        if self.token is not None:
            await self.websocket.send(json.dumps({'token': self.token}))
        await self.websocket.send(json.dumps({'subscribe': [{'service': SERVICE}]}))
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
        def connect():
            return websockets.unix_connect(a.socketpath, url)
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
        # Custody: bob, as a custodian, sets 200 of his balance aside as
        # held for alice, and takes 50 of it back. Alice has no authority
        # over what is held for her.
        await push('bob', 'hold', {**t, 'account': 'alice', 'amount': 200})
        await refused('alice', 'release', {**t, 'account': 'alice', 'amount': 1})
        await push('bob', 'release', {**t, 'account': 'alice', 'amount': 50})
        await push('bob', 'setBalConf', {**t, 'index': 1, 'enabled': True})
        # Supply: burn, recall from a balance, from what is held and from a pending amount
        await push('bob', 'burn', {**t, 'amount': 10, 'memo': 'gone'})
        await push('alice', 'recall', {**t, 'from': 'bob', 'amount': 5, 'memo': 'back'})
        await push('alice', 'recallHeld', {**t, 'custodian': 'bob', 'account': 'alice', 'amount': 5, 'memo': ''})
        await push('alice', 'recallPend', {**t, 'creditor': 'bob', 'debitor': 'alice', 'amount': 5, 'memo': ''})
        # The token itself
        await push('alice', 'setTokenConf', {**t, 'index': 0, 'enabled': True})
        await refused('bob', 'credit', {**t, 'debitor': 'alice', 'amount': 1, 'memo': ''})
        await push('alice', 'setTokenConf', {**t, 'index': 0, 'enabled': False})
        # A second token, which bob comes to hold while he is listening
        await push('bob', 'create', {'precision': 0, 'max_issued': 100})
        a.wait(new_block())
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
        # The custodian and the account the tokens are held for are each
        # sent 11 held and 12 released, once, and nobody else is.
        for index in (11, 12):
            self.assertEqual(bob.events().count(index), 1)
            self.assertEqual(alice.events().count(index), 1)
            self.assertNotIn(index, public.events())
        # Bob's settings are his alone: 17 settings, 18 settings for a token.
        for index in (17, 18):
            self.assertIn(index, bob.events())
            self.assertNotIn(index, alice.events())
        # There are 20 events, numbered 0 to 19.
        for reader in readers:
            self.assertTrue(all(index < 20 for index in reader.events()), reader.events())
        # A burn tells the account (4) and tells everybody the totals (13).
        self.assertIn(4, bob.events())
        self.assertNotIn(4, alice.events())
        self.assertIn(13, public.events())
        # A recall (5) is sent to the account it was taken from, to the
        # token's owner, and to the account the tokens were held for or
        # were waiting for. There were three, each of bob's tokens and
        # each by alice, the owner (from his balance, from what he held
        # for alice, from what he had sent alice): both are sent all
        # three, each once.
        self.assertEqual(alice.events().count(5), 3)
        self.assertEqual(bob.events().count(5), 3)
        # What is held shows in both accounts' queries: 200 - 50 - 5.
        for reader in (alice, bob):
            self.assertEqual(reader.last['wallet']['held'],
                             [{'custodian': 'bob', 'account': 'alice', 'tokenId': 1, 'amount': '145'}])

        with open(RECORDING, 'w') as f:
            json.dump({'readers': [reader.record() for reader in readers]}, f)
        print('recording written to', RECORDING)

if __name__ == '__main__':
    testutil.main()
