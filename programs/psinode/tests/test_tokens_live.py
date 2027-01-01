#!/usr/bin/python

# The tokens live view, end to end on a node (gofractally/psibase#2311):
# the service emits, the node filters by reader and delivers over
# WebSockets. Each connection sends its query on the socket, which answers
# it and then sends the service's events from the block after the answer;
# what each connection received is recorded together with a query made
# once the chain is quiet again.
#
# This test checks what a node alone can show: who is sent what. With
# TOKENS_RECORDING set to a path it also writes a recording there, which is
# replayed by the client plugin's own code in
# `cargo test -p tokens-client-plugin --test replay` (given the same path); that
# checks that applying the recorded events to the socket's answer gives the
# last query. Without TOKENS_RECORDING no recording is written: the test
# leaves no file behind.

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
from services import Accounts, Transact

SUBSCRIBED, EVENTS, RESET, RESULT, GAP = 0, 1, 2, 3, 4
SERVICE = 'tokens'
RECORDING = os.environ.get('TOKENS_RECORDING')

# The numbers of the service's events (tokens-core, events.rs): 0 token
# created, 1 its flags set, 2 transferred (every movement: a mint, a burn
# and the issuer's taking too), 3 supply, 4 icon set, 5 icon removed, 6 a
# trustee's offer set, 7 an account's state for a token set, 8 what a
# token's issuer recorded for an account (approved, rejected), 9 an
# address's orders set (frozen, a standing order), 10 an account accepted
# a token, 11 what a token proxies, 12 cancelled, 13 a row swept, 14 the
# token removed, 15 named, 16 a day's totals closed. Every number from 0
# to 16 is an event's: none is left out.
CREATED, FLAGS, TRANSFERRED, SUPPLY = 0, 1, 2, 3
PROXIES = 11
OFFER, STATE, HOLDER, ORDERS, ACCEPTED = 6, 7, 8, 9, 10
EVENT_COUNT = 17
PUBLIC_EVENTS = {0, 1, 3, 4, 5, 6, 11, 12, 14, 15, 16}

# A token's settings, by bit value: what `setTokenConf` takes (the bits to
# turn on; nothing turns one off) and what `createWith` takes. The fourth
# is given at creation or never.
UNRECALLABLE, UNFREEZABLE, UNCANCELLABLE = 1, 2, 4
# The groups of actions a token routes to its issuer's service
# (`createWith`'s may_proxy, `setProxies`)
PROXY_TRANSFER, PROXY_ACCEPT, PROXY_SET_UP, PROXY_READ = 1, 2, 4, 8
ISSUER_SEES_ALL = 16
# The issuer keeps a list of every transfer of the token (`setHistory`): a setting of the token as well.
KEEPS_HISTORY = 8
# What an issuer recorded for an account (`allowHolder`, `denyHolder`,
# `forgetHolder`), as the query says it
HOLDER_NONE, HOLDER_APPROVED, HOLDER_REJECTED = 'none', 'approved', 'rejected'

# An account's state for a token; the kinds of address (from 16 up they
# are the trustee's); the terms of a row, its orders, a transfer's flags
ASK, ACCEPT, REJECT = 0, 1, 2
PENDING, UNISSUED, RETIRED, SAVINGS, TRADING, LOCKED, VAULT = 1, 2, 3, 16, 17, 18, 19
TRUSTEE_WITHDRAWS, BENEFICIARY_WITHDRAWS, ANYONE_DEPOSITS, REFUSES, KEEP_ZERO, ALL_OR_NOTHING = 1, 2, 4, 16, 32, 64
# What an own balance has besides its arrival bits, what an escrow its
# trustee opens with no offer has, and what a transfer that waits has
OWN = DEFAULT = TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS
WAITING = DEFAULT | ALL_OR_NOTHING
TRUSTEE_PROVES, BENEFICIARY_PROVES, FROZEN = 1, 2, 4
PROVE, WAIT = 1, 2

# The query a view starts from, as the plugin writes it (`snapshot_query`,
# client-plugin/src/logic.rs): the first page of each of an account's two lists,
# each row with its token, and the watched tokens, all read at one block.
# Nobody signed in: the watched tokens.
TOKEN = 'id precision flags proxies mayProxy cancelled issuer issued retired maxIssued icon label'
ROW = 'tokenId trustee beneficiary kind tag amount terms orders'
LISTS = ('mine', 'heldByMe')

def snapshot_query(user, watch=()):
    watched = 'tokens(ids: [%s]) { %s }' % (','.join(str(t) for t in watch), TOKEN)
    if user is None:
        return 'query { %s }' % watched
    def one(name):
        return ('%s(user: "%s", first: 100) { edges { node { %s token { %s } } } pageInfo { hasNextPage } }'
                % (name, user, ROW, TOKEN))
    return 'query { %s %s }' % (' '.join(one(name) for name in LISTS), watched)

def rows(data, name):
    '''the rows of one list of an answer, in the list's order'''
    return [edge['node'] for edge in data[name]['edges']]

def own(account):
    '''an account's own balance, as an address'''
    return {'trustee': account, 'beneficiary': account, 'kind': 0, 'tag': '0'}

def retired(issuer):
    '''where what is destroyed goes: the issuer's retired address'''
    return {'trustee': issuer, 'beneficiary': issuer, 'kind': RETIRED, 'tag': '0'}

def escrow(trustee, beneficiary, kind, tag='0'):
    '''what `trustee` holds for `beneficiary`; the tag is a 64-bit number,
    written as its decimal digits in a string ("0" for none)'''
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
    '''A packed EventsOfBlock, [u32 16] block sub [where the list is]
    [the block's time] -> (block, sub, [body]), each body a packed
    UiEventBody as it came'''
    (kind, fixed, block, sub, at) = struct.unpack_from('<BIIII', message, 0)
    assert (kind, fixed, at) == (EVENTS, 16, 16), (kind, fixed, at)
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

class TestTokensLive(unittest.TestCase):
    @testutil.psinode_test
    async def test_live_view(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer'])
        # The packages built beside psinode, unless told otherwise.
        packages = os.environ.get('TOKENS_PACKAGES') or os.path.join(
            os.path.dirname(shutil.which(testutil.args.psinode)), 'share', 'psibase', 'packages')
        a.install(sources=[packages], packages=['Tokens'])
        a.install_local(['XEvents'])
        # The accounts only: the test numbers its own tokens from 1, so
        # no package that creates a token (TestUsers) is installed. (A
        # name this short is made by the accounts service itself, as
        # TestUsers does.)
        for name in ('alice', 'bob'):
            Accounts(a).new_account(name, sender='accounts')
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
            a.graphql(SERVICE, '{ mine(user: "alice") { edges { node { tokenId amount } } } }', token=tokens['bob'])
        with self.assertRaises(Exception):
            a.graphql(SERVICE, '{ mine(user: "alice") { edges { node { tokenId amount } } } }')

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
                await ws.send(query(7, '{ mine(user: "alice") { edges { node { tokenId amount } } } }'))
                sub, _, _, body = parse_result(await asyncio.wait_for(ws.recv(), 15))
                self.assertEqual(sub, 7)
                self.assertIn('permission denied', body.decode())
        await refused_on_socket(tokens['bob'])
        await refused_on_socket(None)

        def move(sender, token, source, to, amount, memo='', flags=0):
            return {'sender': sender, 'method': 'transfer', 'data': {
                'token_id': token, 'from': source, 'to': to, 'amount': amount,
                'memo': memo, 'data': '', 'flags': flags, 'terms': 0}}
        def transfer(*args, **kwargs):
            return push(**move(*args, **kwargs))
        def refused_transfer(*args, **kwargs):
            return refused(**move(*args, **kwargs))
        def waiting(sender, receiver, token, amount):
            '''the transfer of this amount that waits, as the receiver reads it'''
            # A row holds no memo: the one that waits is known by its
            # sender and its amount. One token's rows, which is a range of
            # the list's key.
            asked = ('{ mine(user: "%s", tokenId: %d, first: 100) { edges { node { %s } } pageInfo { hasNextPage } } }'
                     % (receiver, token, ROW))
            listed = rows(a.graphql(SERVICE, asked, token=tokens[receiver]), 'mine')
            found = [e for e in listed
                     if (e['trustee'], e['beneficiary'], e['kind'], e['tokenId'], e['amount'], e['terms'])
                     == (sender, receiver, PENDING, token, str(amount), WAITING)]
            self.assertEqual(len(found), 1, listed)
            # The tag of a transfer that waits: a 64-bit number, never 0,
            # answered as its decimal digits in a string.
            tag = found[0]['tag']
            self.assertIsInstance(tag, str)
            self.assertRegex(tag, r'^[1-9][0-9]*$')
            self.assertLess(int(tag), 2**64)
            return escrow(sender, receiver, PENDING, tag)

        t = {'token_id': 1}
        # Bob has not accepted the token, so what he is sent waits: alice
        # holds it for him. He cannot claim it, nor say what happens to
        # deposits of it, until he accepts the token, which is an act of
        # its own and opens his balance. Then he claims it, whole.
        await transfer('alice', 1, own('alice'), own('bob'), 300, 'rent')
        rent = waiting('alice', 'bob', 1, 300)
        await refused_transfer('bob', 1, rent, own('bob'), 100)
        await refused_transfer('bob', 1, rent, own('bob'), 300)
        await refused('bob', 'setState', {**t, 'state': ACCEPT})
        await push('bob', 'accept', t)
        await refused_transfer('bob', 1, rent, own('bob'), 100)
        await transfer('bob', 1, rent, own('bob'), 300, 'thanks')
        # Accepting again is nothing: no event.
        await push('bob', 'accept', t)
        # One alice takes back, and one bob sends back.
        await transfer('alice', 1, own('alice'), own('bob'), 50, 'again')
        await transfer('alice', 1, waiting('alice', 'bob', 1, 50), own('alice'), 50)
        await transfer('alice', 1, own('alice'), own('bob'), 20, 'too much')
        await transfer('bob', 1, waiting('alice', 'bob', 1, 20), own('alice'), 20)
        # Bob takes the token in from now on; the next one lands (its
        # sender asks for a merkle event of it, which changes nothing
        # else), unless its sender asks him to acknowledge it.
        await push('bob', 'setState', {**t, 'state': ACCEPT})
        await transfer('alice', 1, own('alice'), own('bob'), 700, 'direct', flags=PROVE)
        await transfer('alice', 1, own('alice'), own('bob'), 10, 'sign here', flags=WAIT)
        await transfer('bob', 1, waiting('alice', 'bob', 1, 10), own('bob'), 10)
        # And back, which waits, because alice has not said she accepts it.
        await transfer('bob', 1, own('bob'), own('alice'), 25, 'change')
        # Nobody deposits into a transfer that waits.
        await refused_transfer('bob', 1, own('bob'), waiting('bob', 'alice', 1, 25), 1)
        # A transfer has the two flags and no other.
        await refused_transfer('alice', 1, own('alice'), own('bob'), 1, flags=4)

        # Escrows. Bob, as a trustee, sets 200 of his own aside for alice:
        # with no offer it opens with the default terms, which let either
        # of the two take from it, in part. She takes some and, as its
        # beneficiary, puts it back.
        savings = escrow('bob', 'alice', SAVINGS)
        await transfer('bob', 1, own('bob'), savings, 200)
        await transfer('alice', 1, savings, own('alice'), 1)
        await transfer('alice', 1, own('alice'), savings, 1)
        # Bob offers one that anyone may open for themselves and take
        # from in part: alice deposits, takes some back, and bob takes some.
        trading = escrow('bob', 'alice', TRADING)
        await refused_transfer('alice', 1, own('alice'), trading, 30)
        await push('bob', 'setOffer', {**t, 'kind': TRADING,
                                       'terms': TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS})
        await transfer('alice', 1, own('alice'), trading, 30, 'deposit')
        await transfer('alice', 1, trading, own('alice'), 10)
        await transfer('bob', 1, trading, own('bob'), 5)
        # And one its beneficiary cannot take from (as fuel is).
        locked = escrow('bob', 'alice', LOCKED)
        await push('bob', 'setOffer', {**t, 'kind': LOCKED,
                                       'terms': TRUSTEE_WITHDRAWS | ANYONE_DEPOSITS})
        await transfer('alice', 1, own('alice'), locked, 15)
        # (Alice is its beneficiary, who may not withdraw from it; but she
        # issues this token, and the issuer's right is bound by no
        # withdraw bit. That a beneficiary without the bit is refused is
        # held by the rules' own tests. More than is there is refused to
        # anybody.)
        await refused_transfer('alice', 1, locked, own('alice'), 16)
        # An escrow cannot acknowledge; an offer cannot be of the kind
        # transfers wait in, and somebody has to be able to take the funds
        # out again.
        await refused_transfer('alice', 1, own('alice'), locked, 1, flags=WAIT)
        await refused('bob', 'setOffer', {**t, 'kind': PENDING, 'terms': DEFAULT})
        await refused('bob', 'setOffer', {**t, 'kind': LOCKED, 'terms': ANYONE_DEPOSITS})
        # The offer is withdrawn; the escrow that is open keeps its terms.
        await push('bob', 'setOffer', {**t, 'kind': LOCKED, 'terms': None})
        await transfer('alice', 1, own('alice'), locked, 1)

        # Standing orders. Bob sets up an escrow before it is funded: his
        # order on an address with no row opens the row, empty, with the
        # terms he gives (all or nothing). Only its trustee does that.
        vault = escrow('bob', 'alice', VAULT)
        await refused('alice', 'setOrder', {**t, 'address': vault, 'on': True, 'terms': None})
        await push('bob', 'setOrder', {**t, 'address': vault, 'on': True,
                                       'terms': DEFAULT | ALL_OR_NOTHING})
        await transfer('bob', 1, own('bob'), vault, 40)
        # (A part of an all-or-nothing escrow is refused to its parties;
        # alice issues this token, and the issuer may take a part. More
        # than is there is refused to anybody.)
        await refused_transfer('alice', 1, vault, own('alice'), 41)
        # Alice sets her own order on it, and bob clears his: each party
        # has its own bit. The terms of a row that exists are not changed.
        await push('alice', 'setOrder', {**t, 'address': vault, 'on': True, 'terms': None})
        await refused('bob', 'setOrder', {**t, 'address': vault, 'on': False, 'terms': DEFAULT})
        await push('bob', 'setOrder', {**t, 'address': vault, 'on': False, 'terms': None})

        # Supply: bob burns. Alice, the issuer, takes from his balance,
        # from what he holds for her, and from what he sent her that waits
        # (a part of it, which only the issuer's right allows), and
        # destroys each: an ordinary transfer to her retired address.
        await push('bob', 'burn', {**t, 'amount': 10, 'memo': 'gone'})
        await transfer('alice', 1, own('bob'), retired('alice'), 5, 'back')
        await transfer('alice', 1, savings, retired('alice'), 5)
        await transfer('alice', 1, waiting('bob', 'alice', 1, 25), retired('alice'), 5)
        # Nothing leaves the retired address, and it is the issuer's.
        await refused_transfer('alice', 1, retired('alice'), own('alice'), 1)
        await refused_transfer('bob', 1, own('bob'), retired('bob'), 1)
        # The issuer freezes bob's balance: nothing leaves it by bob's
        # act. Only the issuer freezes. And she unfreezes it.
        await refused('bob', 'freeze', {**t, 'address': own('alice'), 'frozen': True})
        await push('alice', 'freeze', {**t, 'address': own('bob'), 'frozen': True})
        await refused_transfer('bob', 1, own('bob'), own('alice'), 1)
        await push('alice', 'freeze', {**t, 'address': own('bob'), 'frozen': False})
        # A second token, which alice comes to hold while she is listening
        await push('bob', 'create', {'precision': 0, 'max_issued': 100})
        a.wait(new_block())
        await push('bob', 'mint', {'token_id': 2, 'amount': 40, 'memo': ''})
        await transfer('bob', 2, own('bob'), own('alice'), 4, 'new')
        # (She accepts the token, then claims: what the wallet sends as
        # one transaction.)
        await refused_transfer('alice', 2, waiting('bob', 'alice', 2, 4), own('alice'), 4)
        await push('alice', 'accept', {'token_id': 2})
        await transfer('alice', 2, waiting('bob', 'alice', 2, 4), own('alice'), 4)
        # Bob asks again for the first token: what he is sent waits again.
        # And he rejects his own second token from others: it fails.
        await push('bob', 'setState', {**t, 'state': ASK})
        await transfer('alice', 1, own('alice'), own('bob'), 1, 'waits again')
        await push('bob', 'setState', {'token_id': 2, 'state': REJECT})
        await refused_transfer('alice', 2, own('alice'), own('bob'), 1)
        # The token itself: alice gives up taking from others' addresses,
        # and freezing, for good.
        await push('alice', 'setTokenConf', {**t, 'setting': UNRECALLABLE})
        await refused_transfer('alice', 1, own('bob'), retired('alice'), 1)
        # (Nothing turns a setting off: there is no such action. No bits
        # at all is no setting.)
        await refused('alice', 'setTokenConf', {**t, 'setting': 0})
        await push('alice', 'setTokenConf', {**t, 'setting': UNFREEZABLE})
        await refused('alice', 'freeze', {**t, 'address': own('bob'), 'frozen': True})
        # A third token, which bob creates letting its issuer see all (a
        # setting given at creation or never) and keeping his say over who
        # holds it (accept may be proxied: also given at creation or never).
        await push('bob', 'createWith', {'precision': 2, 'max_issued': 100, 'settings': ISSUER_SEES_ALL, 'may_proxy': PROXY_ACCEPT})
        a.wait(new_block())
        third = {'token_id': 3}
        await refused('alice', 'setTokenConf', {**t, 'setting': ISSUER_SEES_ALL})
        await refused('bob', 'setTokenConf', {**third, 'setting': ISSUER_SEES_ALL})
        # The issuer's say over who holds it. Only the issuer records it.
        # Rejected in advance, alice cannot accept the token.
        await refused('alice', 'allowHolder', {**third, 'account': 'alice'})
        await push('bob', 'denyHolder', {**third, 'account': 'alice'})
        await refused('alice', 'accept', third)
        # The record taken away, and the issuer choosing its holders: with
        # nothing recorded for her the issuer's service is asked, and bob
        # is an account with no service, so nobody is approved that way.
        await push('bob', 'forgetHolder', {**third, 'account': 'alice'})
        await push('bob', 'setProxies', {**third, 'proxies': PROXY_ACCEPT})
        await refused('alice', 'accept', third)
        # Approved in advance, she accepts; bob, who sees all of his
        # token, is told too.
        await push('bob', 'allowHolder', {**third, 'account': 'alice'})
        await push('alice', 'accept', third)
        # What an issuer reads. Of the third token: its holders and its
        # whole history, and what it recorded for an account. Of the
        # second, which was not created to let its issuer see all: neither,
        # and no balance but those he is a party of.
        def asked(user, text):
            return a.graphql(SERVICE, text, token=tokens[user])
        seen = asked('bob', '{ holders(user: "bob", tokenId: 3, first: 10) { edges { node { trustee amount } } pageInfo { hasNextPage } } }')
        self.assertEqual(sorted(e['node']['trustee'] for e in seen['holders']['edges']), ['alice', 'bob'])
        # A token's whole history is kept for its issuer only from the
        # moment the issuer turns it on (`setHistory`): refused before, in
        # these words; and then it lists what happened from then on.
        with self.assertRaises(Exception) as off:
            asked('bob', '{ tokenHistory(user: "bob", tokenId: 3, last: 10) { edges { node { seq } } } }')
        self.assertIn('this token keeps no history for its issuer: its issuer turns that on with setHistory',
                      str(off.exception))
        await push('bob', 'setHistory', {**third, 'on': True})
        listed = asked('bob', '{ tokenHistory(user: "bob", tokenId: 3, last: 10) { edges { cursor node { seq change { whatName by } transfer { amount } } } } }')
        # (The one entry so far: the change that turned it on.)
        self.assertEqual([(e['node']['change']['whatName'], e['node']['change']['by'], e['node']['transfer'])
                          for e in listed['tokenHistory']['edges']], [('historyOn', 'bob', None)])
        self.assertEqual(listed['tokenHistory']['edges'][0]['cursor'], listed['tokenHistory']['edges'][0]['node']['seq'])
        self.assertEqual(asked('bob', '{ holder(tokenId: 3, account: "alice") }')['holder'], HOLDER_APPROVED)
        self.assertEqual(asked('alice', '{ holder(tokenId: 3, account: "alice") }')['holder'], HOLDER_APPROVED)
        self.assertEqual(asked('bob', '{ address(tokenId: 3, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0") { amount } }')['address']['amount'], '0')
        for hidden in ('{ holders(user: "bob", tokenId: 2, first: 10) { edges { node { trustee } } } }',
                       '{ tokenHistory(user: "bob", tokenId: 2, last: 10) { edges { node { seq } } } }',
                       '{ address(tokenId: 2, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0") { amount } }'):
            with self.assertRaises(Exception):
                asked('bob', hidden)
        with self.assertRaises(Exception):
            asked('alice', '{ holders(user: "alice", tokenId: 3, first: 10) { edges { node { trustee } } } }')
        # The tokens an account issues are those it created, for good.
        def issued(user):
            answer = asked(user, '{ issuedTokens(user: "%s", first: 10) { edges { node { id issuer flags } } pageInfo { hasNextPage } } }' % user)
            return [(e['node']['id'], e['node']['issuer'], e['node']['flags']) for e in answer['issuedTokens']['edges']]
        self.assertEqual(issued('alice'), [(1, 'alice', 3)])
        self.assertEqual(issued('bob'), [(2, 'bob', 0), (3, 'bob', ISSUER_SEES_ALL | KEEPS_HISTORY)])
        with self.assertRaises(Exception):
            asked('bob', '{ issuedTokens(user: "alice", first: 10) { edges { node { id } } } }')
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
        # Every movement is one event, whatever it was (sent, accepted,
        # sent back, deposited, burned, taken by the issuer), sent to the
        # accounts of the two addresses it moved between. All but one here
        # were between an address of alice's and one of bob's (the retired
        # address is the issuer's, alice's), so both were sent each of
        # those; bob's mint of the second token was between two addresses
        # of his own and is his alone. Nobody else was sent any.
        moved = alice.events().count(TRANSFERRED)
        self.assertEqual(moved, 26)
        self.assertEqual(bob.events().count(TRANSFERRED), moved + 1)
        self.assertNotIn(TRANSFERRED, public.events())
        # An account's state for a token is its own business.
        self.assertEqual(bob.events().count(STATE), 3)
        self.assertNotIn(STATE, alice.events())
        # What an issuer records for an account is told to the two of
        # them: bob rejected alice, took that away, and approved her.
        self.assertEqual(alice.events().count(HOLDER), 3)
        self.assertEqual(bob.events().count(HOLDER), 3)
        self.assertNotIn(HOLDER, public.events())
        # An acceptance is told to the account, and to the issuer only of
        # a token created to let it see all. Bob: his own of the first
        # token, his two by creating the second and the third, and alice's
        # of the third. Alice: her own of the second and of the third
        # (bob, who issues the second, is not told of hers of it).
        self.assertEqual(bob.events().count(ACCEPTED), 4)
        self.assertEqual(alice.events().count(ACCEPTED), 2)
        self.assertNotIn(ACCEPTED, public.events())
        # What a trustee offers is public: set twice, withdrawn once.
        for reader in readers:
            self.assertEqual(reader.events().count(OFFER), 3)
        # A change of an address's orders is sent to the accounts of the
        # address. The escrow bob holds for alice had three (opened by
        # bob's order, alice's order set, bob's cleared): both were sent
        # them. Bob's balance was frozen and unfrozen: he was sent the two,
        # and alice, who did it, is no account of that address.
        self.assertEqual(alice.events().count(ORDERS), 3)
        self.assertEqual(bob.events().count(ORDERS), 5)
        self.assertNotIn(ORDERS, public.events())
        # Everybody is told a token's totals whenever they change (bob's
        # burn, the three alice destroyed, bob's mint), of a new token
        # (the second and the third), of a token's flags (the first
        # token's set twice) and of what a token proxies (event 11: the
        # third token's, at its creation with the right to proxy `accept`
        # and when bob turned that on).
        for reader in readers:
            self.assertEqual(reader.events().count(SUPPLY), 5)
            self.assertEqual(reader.events().count(CREATED), 2)
            self.assertEqual(reader.events().count(FLAGS), 3)
            self.assertEqual(reader.events().count(PROXIES), 2)
        # An account's query lists the rows it is the beneficiary of (its
        # own balances, what is held for it, what waits for it) and the
        # rows it is the trustee of for somebody else (what it holds for
        # others, what it sent that waits), each with its amount, terms
        # and orders. There are no totals: a reader sums the rows.
        def listed(reader, name):
            return sorted((e['tokenId'], e['trustee'], e['beneficiary'], e['kind'], e['amount'], e['terms'], e['orders'])
                          for e in rows(reader.last, name))
        # alice: 5000 - 300 - 700 - 10 (to bob) - 30 + 10 (trading) - 15 - 1
        # (locked) - 1 (waits); the 1 she took from savings she put back.
        # bob: 300 + 700 + 10 - 25 (waits) - 200 (savings) - 40 (vault) + 5
        # (trading) - 10 (burned) - 5 (taken by the issuer). He asks again
        # for the first token and rejects the second.
        held_for_alice = [
            (1, 'bob', 'alice', PENDING, '20', WAITING, 0),
            (1, 'bob', 'alice', SAVINGS, '195', DEFAULT, 0),
            (1, 'bob', 'alice', TRADING, '15', DEFAULT, 0),
            (1, 'bob', 'alice', LOCKED, '16', TRUSTEE_WITHDRAWS | ANYONE_DEPOSITS, 0),
            (1, 'bob', 'alice', VAULT, '40', DEFAULT | ALL_OR_NOTHING, BENEFICIARY_PROVES),
        ]
        held_for_bob = [(1, 'alice', 'bob', PENDING, '1', WAITING, 0)]
        self.assertEqual(listed(alice, 'mine'), sorted(held_for_alice + [
            (1, 'alice', 'alice', 0, '3953', OWN, 0),
            (2, 'alice', 'alice', 0, '4', OWN, 0),
            # Accepted, and empty: the row is the acceptance and stays.
            (3, 'alice', 'alice', 0, '0', OWN, 0),
        ]))
        self.assertEqual(listed(alice, 'heldByMe'), sorted(held_for_bob))
        self.assertEqual(listed(bob, 'mine'), sorted(held_for_bob + [
            (1, 'bob', 'bob', 0, '735', OWN, 0),
            (2, 'bob', 'bob', 0, '36', OWN | REFUSES, 0),
            # The issuer accepted its token by creating it.
            (3, 'bob', 'bob', 0, '0', OWN, 0),
        ]))
        self.assertEqual(listed(bob, 'heldByMe'), sorted(held_for_alice))
        # The token's own totals: what was destroyed is retired, and every
        # row of the first token together is issued less retired.
        (first_token,) = [e['token'] for e in rows(alice.last, 'mine') if e['kind'] == 0 and e['tokenId'] == 1]
        self.assertEqual((first_token['issued'], first_token['retired'], first_token['flags']), ('5000', '25', 3))
        self.assertEqual(sum(int(e[4]) for e in listed(alice, 'mine') + listed(bob, 'mine') if e[0] == 1), 5000 - 25)

        if RECORDING:
            with open(RECORDING, 'w') as f:
                json.dump({'readers': [reader.record() for reader in readers]}, f)
            print('recording written to', RECORDING)
        else:
            print('no recording written: TOKENS_RECORDING names no path')

if __name__ == '__main__':
    testutil.main()
