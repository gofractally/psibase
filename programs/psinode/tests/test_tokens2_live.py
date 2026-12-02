#!/usr/bin/python

# The tokens2 live view, end to end on a node (gofractally/psibase#2311):
# the service emits, the node filters by reader and delivers over
# WebSockets. Each connection sends its query on the socket, which answers
# it and then sends the service's events from the block after the answer;
# what each connection received is recorded together with a query made
# once the chain is quiet again.
#
# This test checks what a node alone can show: who is sent what. The
# recording it writes (TOKENS2_RECORDING, default
# /tmp/tokens2-recording.json) is replayed by the plugin's own code in
# `cargo test -p tokens2-plugin --test replay`, which checks that
# applying the recorded events to the socket's answer gives the last query.

import asyncio
import json
import os
import shutil
import struct
from dataclasses import dataclass
from typing import Optional
import psio
from psio import u8, u32, u64
import testutil
import unittest
import urllib3
import websockets
from name import account_to_number
from predicates import *
from services import Transact

SUBSCRIBED, EVENTS, RESET, RESULT, GAP = 0, 1, 2, 3, 4
SERVICE = 'tokens2'
RECORDING = os.environ.get('TOKENS2_RECORDING', '/tmp/tokens2-recording.json')

# The numbers of the service's events (tokens2-core, events.rs): 0 token
# created, 1 its flags set, 2 minted, 3 burned, 4 recalled, 5 transferred,
# 6 supply, 7 icon set, 8 icon removed, 9 a trustee's offer set, 10 an
# account's state for a token set, 11 a token's symbol set, 12 what a token
# is in an account's list of the tokens it controls.
CREATED, FLAGS, MINTED, BURNED, RECALLED, TRANSFERRED, SUPPLY = 0, 1, 2, 3, 4, 5, 6
OFFER, STATE = 9, 10
EVENT_COUNT = 13
PUBLIC_EVENTS = {0, 1, 6, 7, 8, 9, 11}

# An account's state for a token, a kind of escrow, and an escrow's settings
ASK, ACCEPT, REJECT = 0, 1, 2
PENDING, SAVINGS, TRADING, LOCKED = 1, 16, 17, 18
ONE_WAY, AUTO_DEPOSIT, THIRD_PARTY, KEEP_ZERO, PARTIAL = 1, 2, 4, 8, 16

# The query a view starts from, as the plugin writes it: the first page of
# each of an account's four lists, each row with its token, and the watched
# tokens, all read at one block. Nobody signed in: the watched tokens.
TOKEN = 'id precision flags nft issued burned maxIssued iconHash symbol'
ESCROW = 'tokenId trustee beneficiary kind tag amount settings memo data'
LISTS = ('holdings', 'heldForMe', 'waitingForMe', 'waitingFromMe')

def snapshot_query(user, watch=()):
    watched = 'tokens(ids: [%s]) { %s }' % (','.join(str(t) for t in watch), TOKEN)
    if user is None:
        return '{ %s }' % watched
    def one(name, fields):
        return ('%s(user: "%s", first: 100) { edges { node { %s token { %s } } } pageInfo { hasNextPage } }'
                % (name, user, fields, TOKEN))
    holdings = one('holdings', 'tokenId own heldForOthers heldForMe state claimable { trustee kind amount settings }')
    return '{ %s %s %s }' % (holdings, ' '.join(one(name, ESCROW) for name in LISTS[1:]), watched)

def rows(data, name):
    '''the rows of one list of an answer, in the list's order'''
    return [edge['node'] for edge in data[name]['edges']]

def escrows_of(data, user):
    '''every escrow an answer lists: those kept in the account's records,
    those with rows of their own, and the transfers that wait either way'''
    kept = [{'tokenId': h['tokenId'], 'trustee': e['trustee'], 'beneficiary': user, 'kind': e['kind'],
             'tag': '', 'amount': e['amount'], 'settings': e['settings'], 'memo': ''}
            for h in rows(data, 'holdings') for e in h['claimable']]
    return kept + [e for name in LISTS[1:] for e in rows(data, name)]

def own(account):
    '''an account's own balance, as an address'''
    return {'trustee': account, 'beneficiary': account, 'kind': 0, 'tag': ''}

def escrow(trustee, beneficiary, kind, tag=''):
    '''what `trustee` holds for `beneficiary`'''
    return {'trustee': trustee, 'beneficiary': beneficiary, 'kind': kind, 'tag': tag}

def websocket_url(node, path='/', service=None):
    url = urllib3.util.parse_url(node.url)
    host = service + '.' + url.host if service is not None else url.host
    return urllib3.util.Url('ws', url.auth, host, url.port, path).url

# What a client sends: binary messages, the packed (pssz) EventSocketRequest
# of services/local/XEvents.hpp, as in test_ui_events.py. Nothing on this
# socket is JSON.
@dataclass
class Filter:
    service: u64
    mask: Optional[u64] = None
    kinds: Optional[u8] = None

@dataclass
class Query:
    sub: u32
    service: u64
    target: str = '/graphql'
    method: Optional[str] = None
    contentType: Optional[str] = None
    body: Optional[str] = None
    mask: Optional[u64] = None
    kinds: Optional[u8] = None

@dataclass
class Request:
    token: Optional[str] = None
    unsubscribe: Optional[list[u64]] = None
    subscribe: Optional[list[Filter]] = None
    query: Optional[Query] = None

def request(**members):
    return psio.to_pssz(Request(**members))

def query(sub, body):
    return request(query=Query(sub, account_to_number(SERVICE), body=body))

# What the node sends: the packed EventSocketMessage of psibase/UiEvent.hpp,
# the alternative's number and then its record. Every record starts with the
# size of its fixed part (it can gain members), and what says where something
# is counts from the end of that size, as in test_ui_events.py.
def parse_result(message):
    '''A packed QueryResult, [u32 14] sub block status [where the body is]
    -> (sub, block, status, body)'''
    (kind, fixed, sub, block, status, at) = struct.unpack_from('<BIIIHI', message, 0)
    assert (kind, fixed, at) == (RESULT, 14, 14), (kind, fixed, at)
    return sub, block, status, bytes(message[5 + at:])

def parse_events(message):
    '''A packed EventsOfBlock, [u32 12] block sub [where the list is]
    -> (block, sub, [body]), each body a packed UiEventBody as it came'''
    (kind, fixed, block, sub, at) = struct.unpack_from('<BIIII', message, 0)
    assert (kind, fixed, at) == (EVENTS, 12, 12), (kind, fixed, at)
    items = message[5 + at:]
    bodies = []
    if items:
        # A list of variable-size items: where each begins, then the items
        (first,) = struct.unpack_from('<I', items, 0)
        n = first // 4
        starts = list(struct.unpack_from('<%dI' % n, items, 0)) + [len(items)]
        assert starts == sorted(starts), starts
        bodies = [bytes(items[starts[k]:starts[k + 1]]) for k in range(n)]
    return block, sub, bodies

def event_index(body):
    '''which of the service's events a body is: a packed UiEventBody,
    [u16 18] service type [where the data is]'''
    (fixed, service, type_, at) = struct.unpack_from('<HQQH', body, 0)
    assert (fixed, service) == (18, account_to_number(SERVICE)), body.hex()
    assert 18 <= at and 2 + at <= len(body), body.hex()
    low = type_ & ((1 << 56) - 1)
    assert low and low & (low - 1) == 0, type_
    return low.bit_length() - 1

class Reader:
    '''One connection: who it is signed in as, and everything it was sent.'''
    next_sub = 100
    # The connections that are subscribed
    live = []
    def __init__(self, node, name, token, watch=()):
        self.node = node
        self.name = name
        self.token = token
        self.watch = list(watch)
        self.blocks = []
        self.first = None
        self.first_block = None
        self.websocket = None
        self.task = None
        self.was_reset = False
        Reader.next_sub += 1
        self.sub = Reader.next_sub
    def query_text(self):
        return snapshot_query(self.name, self.watch)
    async def start(self, connect):
        # As a supervisor does it: the socket is opened with no credential,
        # signed in by its first message, and then sent ONE message: the
        # query, which is also the subscription. Nothing is read over HTTP
        # and nothing waits for a block.
        # Whether anybody else is subscribed: if nobody is, the node was
        # not writing UI events (gofractally/psibase#2311), and this
        # connection may be told ONCE to read again.
        # (Nobody: or nobody who has been sent anything yet. The ones that
        # connect in the same block are told with the first.)
        self.alone = all(r.alone and not r.blocks for r in Reader.live)
        Reader.live.append(self)
        self.websocket = await connect()
        if self.token is not None:
            await self.websocket.send(request(token=self.token))
        await self.websocket.send(query(self.sub, self.query_text()))
        self.answered = asyncio.get_running_loop().create_future()
        self.task = asyncio.create_task(self.listen())
        await asyncio.wait_for(self.answered, 15)
    async def listen(self):
        async for message in self.websocket:
            assert isinstance(message, bytes), message
            kind = message[0]
            if kind == RESULT:
                sub, block, status, body = parse_result(message)
                assert self.first is None, 'one query, one answer'
                assert (sub, status) == (self.sub, 200), (sub, status, body[:200])
                # The body as it came, and the block the node read it at
                self.first = body.decode()
                self.first_block = block
                assert 'errors' not in json.loads(self.first), self.first
                if not self.answered.done():
                    self.answered.set_result(None)
                continue
            if kind == RESET:
                # Allowed only as the first thing after the first answer of
                # a connection made when nobody was subscribed: the block
                # that was being built had emitted before the node began
                # to write events. The query is made again, under a new
                # number, and what follows THAT answer must be exact: no
                # further reset. What is recorded starts from the second
                # answer.
                assert self.alone and not self.was_reset and not self.blocks and \
                    self.first is not None, 'an unexpected EventsReset'
                self.was_reset = True
                self.first = None
                self.first_block = None
                # (A query replaces the socket's subscription to its service.)
                Reader.next_sub += 1
                self.sub = Reader.next_sub
                await self.websocket.send(query(self.sub, self.query_text()))
                continue
            assert kind == EVENTS, 'the chain did not fork and the node kept up: kind %d' % kind
            block, sub, bodies = parse_events(message)
            assert sub == self.sub, sub
            if self.blocks:
                assert block >= self.blocks[-1][0], 'blocks arrive in order (a block can come in several messages, one per transaction)'
            self.blocks.append((block, bodies))
    async def stop(self):
        # The chain has been quiet for a while: this is the state after
        # the last event the connection was sent.
        self.last = await asyncio.to_thread(
            self.node.graphql, SERVICE, self.query_text(), token=self.token)
        if self.task.done():
            # It ended by itself: a check in `listen` failed.
            self.task.result()
        self.task.cancel()
        await self.websocket.close()
        Reader.live.remove(self)
        assert self.first is not None, 'a query made again after a reset was not answered'
        # Every block of events is after the block of the answer. (They may
        # arrive before the answer does; here none did, or the order above
        # would not have held.)
        assert all(block > self.first_block for block, _ in self.blocks)
    def events(self):
        return [event_index(body) for _, bodies in self.blocks for body in bodies]
    def record(self):
        return {
            'user': self.name or '',
            'watch': self.watch,
            'first': self.first,
            'firstBlock': self.first_block,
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
        # A token is the account's at any host (gofractally/psibase#2328).
        tokens = {name: transact.login(name) for name in ('alice', 'bob')}
        url = websocket_url(a, '/subscribe', service='x-events')
        def connect():
            return websockets.unix_connect(a.socketpath, url)
        def push_and_wait(sender, service, method, data):
            # One action to a block, so that each is applied before the
            # next is sent and the order of the events is the order here.
            a.push_action(sender, service, method, data)
            a.wait(new_block())
        def typed(data):
            # An amount is a Quantity, which is written {"value": n}.
            return {k: ({'value': v} if k in ('amount', 'max_issued') else v) for k, v in data.items()}
        def push(sender, method, data, service=SERVICE):
            return asyncio.to_thread(push_and_wait, sender, service, method, typed(data))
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
            a.graphql(SERVICE, '{ holdings(user: "alice") { edges { node { tokenId own } } } }', token=tokens['bob'])
        with self.assertRaises(Exception):
            a.graphql(SERVICE, '{ holdings(user: "alice") { edges { node { tokenId own } } } }')

        alice = Reader(a, 'alice', tokens['alice'])
        bob = Reader(a, 'bob', tokens['bob'])
        watcher = Reader(a, 'bob', tokens['bob'], watch=[1, 2])
        public = Reader(a, None, None, watch=[1, 2])
        nobody = Reader(a, None, None)
        readers = [alice, bob, watcher, public, nobody]
        for reader in readers:
            await reader.start(connect)
        # The same over the socket: the answer is the refusal, and a
        # connection that is not signed in as alice is sent nothing of hers
        # by asking for her wallet.
        async def refused_on_socket(token):
            async with connect() as ws:
                if token is not None:
                    await ws.send(request(token=token))
                await ws.send(query(7, '{ holdings(user: "alice") { edges { node { tokenId own } } } }'))
                sub, _, _, body = parse_result(await asyncio.wait_for(ws.recv(), 15))
                self.assertEqual(sub, 7)
                self.assertIn('permission denied', body.decode())
        await refused_on_socket(tokens['bob'])
        await refused_on_socket(None)

        def move(sender, token, source, to, amount, memo='', ack=False):
            return {'sender': sender, 'method': 'transfer', 'data': {
                'token_id': token, 'from': source, 'to': to, 'amount': amount,
                'memo': memo, 'data': '', 'requireAck': ack}}
        def transfer(*args, **kwargs):
            return push(**move(*args, **kwargs))
        def refused_transfer(*args, **kwargs):
            return refused(**move(*args, **kwargs))
        def waiting(sender, receiver, token, memo):
            '''the transfer with this memo that waits, as the receiver reads it'''
            # One token's, which is a range of the list's key.
            asked = ('{ waitingForMe(user: "%s", tokenId: %d) { edges { node { %s } } pageInfo { hasNextPage } } }'
                     % (receiver, token, ESCROW))
            listed = rows(a.graphql(SERVICE, asked, token=tokens[receiver]), 'waitingForMe')
            found = [e for e in listed
                     if (e['trustee'], e['beneficiary'], e['kind'], e['tokenId'], e['memo'])
                     == (sender, receiver, PENDING, token, memo)]
            self.assertEqual(len(found), 1, listed)
            self.assertEqual(len(found[0]['tag']), 32)
            return escrow(sender, receiver, PENDING, found[0]['tag'])

        t = {'token_id': 1}
        # Bob has said nothing about the token, so what he is sent waits:
        # alice holds it for him. He accepts it, whole.
        await transfer('alice', 1, own('alice'), own('bob'), 300, 'rent')
        rent = waiting('alice', 'bob', 1, 'rent')
        await refused_transfer('bob', 1, rent, own('bob'), 100)
        await transfer('bob', 1, rent, own('bob'), 300, 'thanks')
        # One alice takes back, and one bob sends back.
        await transfer('alice', 1, own('alice'), own('bob'), 50, 'again')
        await transfer('alice', 1, waiting('alice', 'bob', 1, 'again'), own('alice'), 50)
        await transfer('alice', 1, own('alice'), own('bob'), 20, 'too much')
        await transfer('bob', 1, waiting('alice', 'bob', 1, 'too much'), own('alice'), 20)
        # Bob accepts the token; the next one lands, unless its sender
        # asks him to acknowledge it.
        await push('bob', 'setState', {**t, 'state': ACCEPT})
        await transfer('alice', 1, own('alice'), own('bob'), 700, 'direct')
        await transfer('alice', 1, own('alice'), own('bob'), 10, 'sign here', ack=True)
        await transfer('bob', 1, waiting('alice', 'bob', 1, 'sign here'), own('bob'), 10)
        # And back, which waits, because alice has not said she accepts it.
        await transfer('bob', 1, own('bob'), own('alice'), 25, 'change')
        # Nobody deposits into a transfer that waits.
        await refused_transfer('bob', 1, own('bob'), waiting('bob', 'alice', 1, 'change'), 1)

        # Escrows. Bob, as a trustee, sets 200 of his own aside for alice:
        # with no offer it has the default settings, which let alice take
        # it, whole. She cannot take part of it, and cannot add to it.
        savings = escrow('bob', 'alice', SAVINGS)
        await transfer('bob', 1, own('bob'), savings, 200)
        await refused_transfer('alice', 1, savings, own('alice'), 1)
        await refused_transfer('alice', 1, own('alice'), savings, 1)
        # Bob offers one that anyone may open for themselves and take
        # from in part: alice deposits, takes some back, and bob takes some.
        trading = escrow('bob', 'alice', TRADING)
        await refused_transfer('alice', 1, own('alice'), trading, 30)
        await push('bob', 'setOffer', {**t, 'kind': TRADING, 'settings': AUTO_DEPOSIT | PARTIAL})
        await transfer('alice', 1, own('alice'), trading, 30, 'deposit')
        await transfer('alice', 1, trading, own('alice'), 10)
        await transfer('bob', 1, trading, own('bob'), 5)
        # And one its beneficiary cannot take from (as fuel is).
        locked = escrow('bob', 'alice', LOCKED)
        await push('bob', 'setOffer', {**t, 'kind': LOCKED,
                                       'settings': ONE_WAY | AUTO_DEPOSIT | THIRD_PARTY | PARTIAL})
        await transfer('alice', 1, own('alice'), locked, 15)
        await refused_transfer('alice', 1, locked, own('alice'), 15)
        # An escrow cannot acknowledge, and an offer cannot be of the
        # type transfers wait in.
        await refused_transfer('alice', 1, own('alice'), locked, 1, ack=True)
        await refused('bob', 'setOffer', {**t, 'kind': PENDING, 'settings': 0})
        # The offer is withdrawn; the escrow that is open keeps its settings.
        await push('bob', 'setOffer', {**t, 'kind': LOCKED, 'settings': None})
        await transfer('alice', 1, own('alice'), locked, 1)

        # Supply: bob burns; alice, the owner, recalls from his balance,
        # from what he holds for her, and from what he sent her that waits.
        await push('bob', 'burn', {**t, 'amount': 10, 'memo': 'gone'})
        await push('alice', 'recall', {**t, 'from': own('bob'), 'amount': 5, 'memo': 'back'})
        await push('alice', 'recall', {**t, 'from': savings, 'amount': 5, 'memo': ''})
        await push('alice', 'recall', {**t, 'from': waiting('bob', 'alice', 1, 'change'), 'amount': 5, 'memo': ''})
        # A second token, which alice comes to hold while she is listening
        await push('bob', 'create', {'precision': 0, 'max_issued': 100})
        a.wait(new_block())
        await push('bob', 'mint', {'token_id': 2, 'amount': 40, 'memo': ''})
        await transfer('bob', 2, own('bob'), own('alice'), 4, 'new')
        await transfer('alice', 2, waiting('bob', 'alice', 2, 'new'), own('alice'), 4)
        # Bob asks again for the first token: what he is sent waits again.
        # And he rejects his own second token from others: it fails.
        await push('bob', 'setState', {**t, 'state': ASK})
        await transfer('alice', 1, own('alice'), own('bob'), 1, 'waits again')
        await push('bob', 'setState', {'token_id': 2, 'state': REJECT})
        await refused_transfer('alice', 2, own('alice'), own('bob'), 1)
        # The token itself: alice gives up recalling, for good.
        await push('alice', 'setTokenConf', {**t, 'index': 0, 'enabled': True})
        await refused('alice', 'recall', {**t, 'from': own('bob'), 'amount': 1, 'memo': ''})
        await refused('alice', 'setTokenConf', {**t, 'index': 0, 'enabled': False})
        # Refused actions emit nothing.
        await refused('bob', 'mint', {**t, 'amount': 1, 'memo': ''})
        await refused_transfer('alice', 1, own('alice'), own('bob'), 10**9)
        await refused('bob', 'setState', {**t, 'state': 3})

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
        for reader in readers:
            self.assertTrue(all(index < EVENT_COUNT for index in reader.events()), reader.events())
        # Every movement is one event, sent to the accounts of the two
        # addresses it moved between. All of them here were between alice
        # and bob, so both were sent every one, and nobody else any.
        moved = alice.events().count(TRANSFERRED)
        self.assertEqual(moved, 19)
        self.assertEqual(bob.events().count(TRANSFERRED), moved)
        self.assertNotIn(TRANSFERRED, public.events())
        # An account's state for a token is its own business.
        self.assertEqual(bob.events().count(STATE), 3)
        self.assertNotIn(STATE, alice.events())
        # What a trustee offers is public: set twice, withdrawn once.
        for reader in readers:
            self.assertEqual(reader.events().count(OFFER), 3)
        # Bob minted and burned: he is told, and everybody is told the
        # totals. Alice did neither while she listened.
        for index in (MINTED, BURNED):
            self.assertEqual(bob.events().count(index), 1)
            self.assertNotIn(index, alice.events())
        self.assertIn(SUPPLY, public.events())
        self.assertIn(CREATED, public.events())
        self.assertIn(FLAGS, public.events())
        # A recall is sent to the token's owner and to the accounts of the
        # address it was taken from. There were three, each by alice, the
        # owner, and each from bob (his balance, what he holds for her,
        # what he sent her that waits): both are sent all three.
        self.assertEqual(alice.events().count(RECALLED), 3)
        self.assertEqual(bob.events().count(RECALLED), 3)
        self.assertNotIn(RECALLED, public.events())
        # An account's query lists what is held for it, and the transfers
        # that wait either way. What a trustee holds for others, other
        # than transfers it sent, is in its totals only: a trustee is a
        # service and keeps its own books.
        def escrows(reader):
            return sorted((e['tokenId'], e['trustee'], e['beneficiary'], e['kind'], e['amount'], e['memo'])
                          for e in escrows_of(reader.last, reader.name))
        waits = [
            (1, 'bob', 'alice', PENDING, '20', 'change'),
            (1, 'alice', 'bob', PENDING, '1', 'waits again'),
        ]
        self.assertEqual(escrows(alice), sorted(waits + [
            (1, 'bob', 'alice', SAVINGS, '195', ''),
            (1, 'bob', 'alice', TRADING, '15', ''),
            (1, 'bob', 'alice', LOCKED, '16', ''),
        ]))
        self.assertEqual(escrows(bob), sorted(waits))
        # Each account's own figures: what it can spend, and the totals
        # of what it holds for others and of what it could take back.
        def holding(reader, token):
            (h,) = [h for h in rows(reader.last, 'holdings') if h['tokenId'] == token]
            return (h['own'], h['heldForOthers'], h['heldForMe'], h['state'])
        # alice: 5000 - 300 - 700 - 10 (to bob) - 30 + 10 (trading) - 15 - 1
        # (locked) - 1 (waits). What she could take back: savings, trading
        # and the transfer that waits, not what is locked.
        self.assertEqual(holding(alice, 1), ('3953', '1', '230', ASK))
        # bob: 300 + 700 + 10 - 25 - 200 + 5 - 10 (burned) - 5 (recalled)
        self.assertEqual(holding(bob, 1), ('775', '246', '1', ASK))
        self.assertEqual(holding(alice, 2), ('4', '0', '0', ASK))
        self.assertEqual(holding(bob, 2), ('36', '0', '0', REJECT))

        with open(RECORDING, 'w') as f:
            json.dump({'readers': [reader.record() for reader in readers]}, f)
        print('recording written to', RECORDING)

if __name__ == '__main__':
    testutil.main()
