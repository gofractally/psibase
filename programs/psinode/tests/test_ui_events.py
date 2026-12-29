#!/usr/bin/python

# Live UI events (gofractally/psibase#2311): a service emits, the node
# delivers to the WebSockets that subscribed and may see the event.

import asyncio
import base64
import hashlib
import hmac
import json
import socket
import struct
import time
import types
from dataclasses import dataclass
from typing import Optional
import psio
from psio import u8, u32, u64
import testutil
import unittest
import urllib3
import websockets
# (named for itself: `import websockets` alone does not load it in every
# version of the module, and a case run alone would not find it)
import websockets.exceptions
from name import account_to_number
from predicates import *
from services import AuthSig, Transact
from psinode import Action, PrivateKey, Transaction, TransactionError

SUBSCRIBED, EVENTS, RESET, RESULT, GAP = 0, 1, 2, 3, 4
# The type of an event: its kind in the top 8 bits, one bit each, and which
# of the service's events it is in the low 56
UI, HISTORY = 1, 2
# The kind is the two bits of the kinds there are. What is above them in
# the top byte is not a kind: the notify mark (gofractally/psibase#2853),
# which a UI event with named readers may carry.
KINDS = 3
def split(type_):
    return (type_ >> 56) & KINDS, type_ & ((1 << 56) - 1)
EMITTER = 'ui-emitter'
# Another service, which emits nothing while a test listens
SERVICE = 'tokens'
# How a socket is closed whose token the node does not take, or no longer
# takes (services/local/XEvents.hpp): the close frame's code and reason
INVALID_TOKEN = (4401, 'invalid_token')
# How a page of one app's host is answered when it asks another app's host
# (services/system/HttpServerRequest.hpp, betweenHostsRefusal): status 403,
# and a body in which these words are
REFUSED_BETWEEN_HOSTS = "a page may not ask another app's host"
# How a socket is closed whose message names, with no query, a service that
# rule refuses to the page that opened the socket (services/local/
# XEvents.hpp, betweenHostsCode): this code, and the body of that 403 as the
# reason
BETWEEN_HOSTS_CLOSE = 4403

def websocket_url(node, path='/', service=None):
    url = urllib3.util.parse_url(node.url)
    host = service + '.' + url.host if service is not None else url.host
    return urllib3.util.Url('ws', url.auth, host, url.port, path).url

def token_key(node):
    '''The node's key for sign-in tokens. It is answered on the node's own
    admin connection only, which a test's connection to its test node is,
    and never to a session.'''
    with node.get('/jwt_key', 'transact') as reply:
        reply.raise_for_status()
        return reply.content

def token_like(real, key, **changes):
    '''A sign-in token as r-transact writes one, made from `real`, a token the
    node gave out: its header, its payload with these members changed (None:
    the member is left out), signed with `key` as the node signs (HS256).
    Under the node's own key it is a token of the node's.'''
    def decoded(text):
        return base64.urlsafe_b64decode(text + '=' * (-len(text) % 4))
    def encoded(data):
        return base64.urlsafe_b64encode(data).rstrip(b'=').decode()
    head, payload, _ = real.split('.')
    claims = json.loads(decoded(payload))
    for name, value in changes.items():
        if value is None:
            claims.pop(name, None)
        else:
            # (a number stays in the form the node wrote it in)
            claims[name] = type(claims[name])(value) if name == 'exp' else value
    body = encoded(json.dumps(claims, separators=(',', ':')).encode())
    mac = hmac.new(key, (head + '.' + body).encode(), hashlib.sha256).digest()
    return head + '.' + body + '.' + encoded(mac)

def guests_token(real, key, id_, seconds=600):
    '''A guest's token, as r-transact writes one: no account, the guest's id,
    no number of an account's row. It expires `seconds` from now.'''
    return token_like(real, key, sub='', gst='guest-1', jti=id_, authSeq=None,
                      exp=int(time.time()) + seconds)

def open_socket(node, url, headers):
    '''A socket to `url` whose opening request carries `headers`'''
    # The argument is `additional_headers` in the websockets package's
    # newer client and `extra_headers` in its older one
    import inspect
    from websockets import connect as ws_connect
    name = ('additional_headers'
            if 'additional_headers' in inspect.signature(ws_connect).parameters
            else 'extra_headers')
    return websockets.unix_connect(node.socketpath, url, **{name: headers})

def guest_session(node):
    '''The session of a guest: a key that has no account, signed in as a browser's passkey
    is before its person has an account (POST /guest-login at the transaction service,
    with what the sign-in page sends). The chain has to hold the key's verifier: the
    AuthSig package brings it.'''
    key = PrivateKey()
    exp = int(time.time()) + 60
    said = 'psibase guest login\n%s\n%d' % (node.hostname, exp)
    proof = key.sign_prehashed(hashlib.sha256(said.encode()).digest())
    with node.post('/guest-login', 'transact', json={'key': key.spki_der().hex(), 'exp': exp, 'sig': proof.hex()}) as reply:
        reply.raise_for_status()
        return reply.json()['access_token']

# What a client sends: binary messages, the packed (pssz) EventSocketRequest
# of services/local/XEvents.hpp. Nothing on this socket is JSON.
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

def filters(items):
    return [Filter(account_to_number(f['service']), f.get('mask'), f.get('kinds')) for f in items]

def request(**members):
    return psio.to_pssz(Request(**members))

def parse(message):
    '''(kind, block, [(service, type, data)]) of a packed EventSocketMessage:
    which alternative, then that record. Every record starts with the size of
    its fixed part (it can gain members), which these readers step over.
    0 subscribed [u8 4][u32 block]; 1 events [u32 16][u32 block][u32 sub]
    [u32 where the list is][u32 the block's time][list of bodies];
    2 reset [u8 4][u32 block]; 3 and 4 are read where they are expected.
    (The time of an events message: frame_time.)'''
    assert isinstance(message, bytes), message
    kind = message[0]
    events = []
    if kind == EVENTS:
        (fixed, block, sub, at, time) = struct.unpack_from('<IIIII', message, 1)
        assert (fixed, at) == (16, 16)
        items = message[5 + at:]
        if items:
            # A list of variable-size items: where each begins, then the items
            (first,) = struct.unpack_from('<I', items, 0)
            n = first // 4
            starts = list(struct.unpack_from('<%dI' % n, items, 0)) + [len(items)]
            for k in range(n):
                body = items[starts[k]:starts[k + 1]]
                # A packed UiEventBody: [u16 18], service, type, where the
                # data starts (from the end of that first field), the data
                fixed, service, type_, offset = struct.unpack_from('<HQQH', body, 0)
                assert fixed == 18
                events.append((service, type_, bytes(body[2 + offset:])))
    else:
        assert kind in (SUBSCRIBED, RESET) and len(message) == 6, message
        (fixed, block) = struct.unpack_from('<BI', message, 1)
        assert fixed == 4
    return kind, block, events

def frame_time(message):
    '''The block's time in a packed EventsOfBlock: its last member, the
    header's time, seconds since 1970 (gofractally/psibase#2659).'''
    assert message[0] == EVENTS, message[0]
    (time,) = struct.unpack_from('<I', message, 1 + 4 + 4 + 4 + 4)
    return time

class Listener:
    def __init__(self, websocket):
        self.websocket = websocket
        self.after = None
        self.kinds = []
    async def sign_in(self, token):
        await self.websocket.send(request(token=token))
    async def subscribe(self, items):
        await self.websocket.send(request(subscribe=filters(items)))
        kind, block, _ = parse(await asyncio.wait_for(self.websocket.recv(), 10))
        assert kind == SUBSCRIBED, kind
        self.after = block
    async def texts(self, count, timeout=15):
        '''the data of the next `count` events, with the block of each'''
        result = []
        while len(result) < count:
            kind, block, events = parse(await asyncio.wait_for(self.websocket.recv(), timeout))
            assert kind == EVENTS, kind
            assert block > self.after
            for service, type_, data in events:
                assert service == account_to_number(EMITTER)
                kind, bit = split(type_)
                assert kind in (UI, HISTORY), kind
                self.kinds.append(kind)
                result.append((data.decode(), bit, block))
        return result
    async def quiet(self, seconds=3):
        try:
            message = await asyncio.wait_for(self.websocket.recv(), seconds)
        except asyncio.TimeoutError:
            return True
        raise AssertionError('unexpected message: %r' % (parse(message),))

async def closing(websocket, seconds=10):
    '''How a socket that is sent nothing more by the test ends, and the kinds
    of the messages that came first: ((code, reason), [kind]). 'not closed'
    in place of the pair where it is still open after `seconds`.'''
    before = []
    try:
        while True:
            before.append((await asyncio.wait_for(websocket.recv(), seconds))[0])
    except websockets.exceptions.ConnectionClosed as e:
        return ((e.rcvd.code, e.rcvd.reason) if e.rcvd is not None else None), before
    except asyncio.TimeoutError:
        return 'not closed', before

class TestUiEvents(unittest.TestCase):
    @testutil.psinode_test
    async def test_block_time_before_the_block_ends(self, cluster):
        '''The message with a transaction's events carries the time of its
        block (gofractally/psibase#2659), and it is sent before the block is
        finished: ahead of the block's own event, which is the last of the
        block and has the same time.'''
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        async with websockets.unix_connect(a.socketpath, url) as ws:
            # The emitter's events and every block's own event
            await ws.send(request(subscribe=[
                Filter(account_to_number(EMITTER), (1 << 56) - 1, UI),
                Filter(account_to_number('transact'), 1 << 55, UI)]))
            kind, _, _ = parse(await asyncio.wait_for(ws.recv(), 10))
            self.assertEqual(kind, SUBSCRIBED)
            pushed = asyncio.create_task(asyncio.to_thread(
                transact.push_action, 'alice', EMITTER, 'pub', {'bit': 0, 'text': 'timed'}))
            # In the order they arrive: (block, the message's time, what it
            # holds: the emitter's text or the block event's microseconds)
            arrived = []
            emitted = ended = None
            while ended is None:
                message = await asyncio.wait_for(ws.recv(), 15)
                kind, block, events = parse(message)
                self.assertEqual(kind, EVENTS)
                for service, type_, data in events:
                    if service == account_to_number(EMITTER):
                        self.assertEqual(data.decode(), 'timed')
                        emitted = len(arrived)
                        arrived.append((block, frame_time(message), 'timed'))
                    else:
                        # [u8 88], blockNum, time (microseconds), ...
                        fixed, num, micros = struct.unpack_from('<BIq', data, 0)
                        self.assertEqual((fixed, num), (88, block))
                        if emitted is not None and block == arrived[emitted][0]:
                            ended = len(arrived)
                        arrived.append((block, frame_time(message), micros))
            await pushed
            block, time, _ = arrived[emitted]
            # It came first, in a message of its own
            self.assertLess(emitted, ended)
            # Its time is the block's: what the block's own event says, and
            # what the block's header says
            self.assertNotEqual(time, 0)
            self.assertEqual(arrived[ended][2], time * 1000000)
            self.assertEqual(arrived[ended][1], time)
            header = a.get_block_header(block)
            self.assertEqual(header['blockNum'], block)
            stamp = header['time']
            if stamp.endswith('Z'):
                stamp = stamp[:-1] + '+00:00'
            import datetime
            self.assertEqual(int(datetime.datetime.fromisoformat(stamp).timestamp()), time)
            # Every message of a block says that block's time
            for block, time, micros in arrived:
                if micros != 'timed':
                    self.assertEqual(micros, time * 1000000)

    @testutil.psinode_test
    async def test_ui_events(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())

        transact = Transact(a)
        alice_token = transact.login('alice')
        bob_token = transact.login('bob')
        url = websocket_url(a, '/subscribe', service='x-events')
        def connect():
            return websockets.unix_connect(a.socketpath, url)
        def push(method, data, sender='alice'):
            return asyncio.to_thread(transact.push_action, sender, EMITTER, method, data)

        async with connect() as ws_anon, connect() as ws_alice, \
                   connect() as ws_bob, connect() as ws_other:
            anon, alice, bob, other = (Listener(w) for w in (ws_anon, ws_alice, ws_bob, ws_other))
            # Who a socket is, it says in a message: a socket opens as nobody
            await alice.sign_in(alice_token)
            await bob.sign_in(bob_token)
            await anon.subscribe([{'service': EMITTER}])
            await alice.subscribe([{'service': EMITTER}])
            # Only the events of type bit 1
            await bob.subscribe([{'service': EMITTER, 'mask': 2}])
            # Another service's events
            await other.subscribe([{'service': SERVICE}])
            # What the supervisor does: the token as the first message, then
            # a subscribe message as each app is queried
            ws_tok = await connect()
            tok = Listener(ws_tok)
            await tok.sign_in(alice_token)
            await tok.subscribe([{'service': SERVICE}])
            await tok.subscribe([{'service': EMITTER}])
            head = a.get_block_header()['blockNum']
            self.assertLessEqual(anon.after, head)

            # A public event: everybody who asked for its type
            await push('pub', {'bit': 0, 'text': 'hello'})
            self.assertEqual([t[:2] for t in await anon.texts(1)], [('hello', 1)])
            self.assertEqual([t[:2] for t in await alice.texts(1)], [('hello', 1)])

            # For alice only
            await push('priv', {'bit': 0, 'audience': ['alice'], 'text': 'for alice'})
            self.assertEqual([t[:2] for t in await alice.texts(1)], [('for alice', 1)])
            self.assertEqual([t[0] for t in await tok.texts(2)], ['hello', 'for alice'])

            # For bob, of the type he asked for and of one he did not
            await push('priv', {'bit': 0, 'audience': ['bob'], 'text': 'not this type'})
            await push('priv', {'bit': 1, 'audience': ['alice', 'bob'], 'text': 'both'})
            self.assertEqual([t[:2] for t in await bob.texts(1)], [('both', 2)])
            self.assertEqual([t[:2] for t in await alice.texts(1)], [('both', 2)])

            # A transaction that fails emitted nothing; neither did bytes
            # that are not an event
            with self.assertRaises(Exception):
                await push('fail', {'text': 'never'})
            await push('raw', {'event': '00ff00ff'})

            # Many in one transaction: one message, in order
            await push('many', {'count': 300, 'size': 100})
            got = await anon.texts(300)
            self.assertEqual({t[0] for t in got}, {'x' * 100})
            self.assertEqual(len({t[2] for t in got}), 1)
            self.assertEqual(len(await alice.texts(300)), 300)

            # Nothing else reached anybody: the anonymous socket saw only
            # public events, bob only his type, the other service nothing
            await push('pub', {'bit': 0, 'text': 'last'})
            self.assertEqual([t[:2] for t in await anon.texts(1)], [('last', 1)])
            self.assertEqual([t[:2] for t in await alice.texts(1)], [('last', 1)])
            await bob.quiet()
            await other.quiet(1)

            # History events come in the same stream, in the order emitted,
            # each marked with its kind
            del anon.kinds[:]
            await push('mixed', {})
            got = await anon.texts(4)
            self.assertEqual([t[:2] for t in got], [('a', 1), ('b', 1), ('c', 2), ('d', 2)])
            self.assertEqual(anon.kinds, [UI, HISTORY, UI, HISTORY])
            self.assertEqual(len({t[2] for t in got}), 1)
            # bob asked for type bit 1 of every kind
            self.assertEqual([t[:2] for t in await bob.texts(2)], [('c', 2), ('d', 2)])
            self.assertEqual([t[0] for t in await alice.texts(4)], ['a', 'b', 'c', 'd'])
            # A history event to nobody is not streamed; one to alice is
            await push('hist', {'bit': 0, 'audience': [], 'text': 'stored only'})
            await push('hist', {'bit': 0, 'audience': ['alice'], 'text': 'for alice'})
            self.assertEqual([t[:2] for t in await alice.texts(1)], [('for alice', 1)])

            # From here on, each step begins in a block of its own. A
            # subscription that starts in the middle of a block is given the
            # block from its start, and two transactions that are the same
            # to the last byte (the same action in the same second) are one.
            async def mixed():
                a.wait(new_block())
                await push('mixed', {})

            # By kind: history only
            async with connect() as ws_hist:
                hist = Listener(ws_hist)
                a.wait(new_block())
                await hist.subscribe([{'service': EMITTER, 'kinds': HISTORY}])
                await mixed()
                self.assertEqual([t[0] for t in await hist.texts(2)], ['b', 'd'])
                self.assertEqual(hist.kinds, [HISTORY, HISTORY])
                await hist.quiet(1)
            self.assertEqual([t[0] for t in await anon.texts(4)], ['a', 'b', 'c', 'd'])
            self.assertEqual([t[0] for t in await alice.texts(4)], ['a', 'b', 'c', 'd'])
            await bob.texts(2)

            await ws_tok.close()
            # A token that is no good ends the connection: it is not read
            # as nobody
            async with connect() as ws_bad:
                await ws_bad.send(request(token='not-a-token'))
                with self.assertRaises(websockets.exceptions.ConnectionClosed):
                    await asyncio.wait_for(ws_bad.recv(), 10)

            # Subscriptions add up, and a service can be dropped again
            async with connect() as ws_two:
                two = Listener(ws_two)
                a.wait(new_block())
                await two.subscribe([{'service': EMITTER, 'kinds': HISTORY}])
                a.wait(new_block())
                await two.subscribe([{'service': SERVICE}])
                await mixed()
                self.assertEqual([t[0] for t in await two.texts(2)], ['b', 'd'])
                # Naming a service again replaces what was asked of it
                a.wait(new_block())
                await two.subscribe([{'service': EMITTER, 'kinds': UI}])
                await mixed()
                self.assertEqual([t[0] for t in await two.texts(2)], ['a', 'c'])
                # Still subscribed to the other service: the node says from which block
                # what remains is in effect
                await ws_two.send(request(unsubscribe=[account_to_number(EMITTER)]))
                kind, _, _ = parse(await asyncio.wait_for(ws_two.recv(), 10))
                self.assertEqual(kind, SUBSCRIBED)
                await mixed()
                await two.quiet()
            for _ in range(3):
                self.assertEqual([t[0] for t in await anon.texts(4)], ['a', 'b', 'c', 'd'])
                self.assertEqual([t[0] for t in await alice.texts(4)], ['a', 'b', 'c', 'd'])
                await bob.texts(2)

            # Unsubscribing ends it
            await ws_anon.send(request(unsubscribe=[account_to_number(EMITTER)]))
            await asyncio.sleep(1)
            await push('pub', {'bit': 0, 'text': 'after'})
            self.assertEqual([t[:2] for t in await alice.texts(1)], [('after', 1)])
            await anon.quiet()

    @testutil.psinode_test
    async def test_query_then_exactly_what_follows(self, cluster):
        # A query over the socket is answered with the block B it was read
        # at, and its subscription is then sent exactly what came after B:
        # no events message of it has a block <= B, whether the query came
        # while B+1 was being built (it is given B+1 from its first event)
        # or B+1 was finished before the subscription was in place (it is
        # replayed, in order). So the answer at B and the events after B up
        # to a block N are what a query answered at N would say.
        #
        # The state here is the list of events so far: transactions are
        # pushed all the while, each emitting one numbered event, and one
        # socket that was there from the start says which block each was
        # in. A query on a new socket, many times, must then be sent exactly
        # the events of the blocks after its B, from the first, in order.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter, block_service = account_to_number(EMITTER), account_to_number('transact')
        stop = False
        # Pushed at the level speculative: the answer comes when the node
        # has run the transaction, not when its block is the head, so
        # several go into one block (a push at the level block waits a
        # block each time, and there would be one event to a block). They
        # are still pushed one after the other, so they go into blocks in
        # the order pushed.
        def push(n):
            trx = Transaction(a.get_tapos(), claims=[],
                              actions=[Action('alice', EMITTER, 'pub', {'bit': 0, 'text': 'n%d' % n})])
            transact.push_transaction(trx, wait_for='speculative')
        async def pusher():
            n = 0
            while not stop:
                await asyncio.to_thread(push, n)
                n += 1
                await asyncio.sleep(0.02)
            return n
        # Everything, from before the first transaction: (block, service, text)
        everything = []
        async def reference(ws):
            while True:
                kind, block, events = parse(await ws.recv())
                assert kind == EVENTS, kind
                for service, _, data in events:
                    everything.append((block, service, data.decode() if service == emitter else ''))
        rounds = []
        async def one(sub):
            async with websockets.unix_connect(a.socketpath, url) as ws:
                await ws.send(request(query=Query(sub, emitter, target='/common/tapos/head',
                                                  method='GET')))
                message = await asyncio.wait_for(ws.recv(), 15)
                kind, fixed, got, at, status, _ = struct.unpack_from('<BIIIHI', message, 0)
                self.assertEqual((kind, fixed, got, status), (RESULT, 14, sub, 200))
                seen = []
                end = asyncio.get_running_loop().time() + 1.3
                while True:
                    left = end - asyncio.get_running_loop().time()
                    if left <= 0:
                        break
                    try:
                        message = await asyncio.wait_for(ws.recv(), left)
                    except asyncio.TimeoutError:
                        break
                    kind, _, block, of = struct.unpack_from('<BIII', message, 0)
                    self.assertEqual((kind, of), (EVENTS, sub))
                    # Never a block the answer already has
                    self.assertGreater(block, at)
                    _, _, events = parse(message)
                    self.assertTrue(events)
                    for service, _, data in events:
                        self.assertEqual(service, emitter)
                        seen.append((block, data.decode()))
                rounds.append((at, seen))

        async with websockets.unix_connect(a.socketpath, url) as ws_ref:
            await Listener(ws_ref).subscribe([{'service': EMITTER}, {'service': 'transact'}])
            listening = asyncio.ensure_future(reference(ws_ref))
            pushing = asyncio.ensure_future(pusher())
            await asyncio.sleep(1)
            for sub in range(1, 25):
                await one(sub)
                # Not always at the same place in a block
                await asyncio.sleep(0.07 * (sub % 5))
            stop = True
            pushed = await pushing
            # Until the block after the last transaction's is finished
            a.wait(new_block())
            a.wait(new_block())
            await asyncio.sleep(0.5)
            listening.cancel()

        # The reference: every transaction's event once, in the order
        # pushed; blocks in order; each block's own event once and last
        mine = [(b, t) for b, s, t in everything if s == emitter]
        self.assertEqual([t for _, t in mine], ['n%d' % i for i in range(pushed)])
        self.assertEqual([b for b, _, _ in everything], sorted(b for b, _, _ in everything))
        closed = set()
        for block, service, _ in everything:
            self.assertNotIn(block, closed)
            if service == block_service:
                closed.add(block)
        # Several events to a block, or this shows nothing
        self.assertGreater(pushed, 2 * len({b for b, _ in mine}))
        # Each query: exactly the events of the blocks after its answer,
        # from the first of them, in order, none twice and none missing
        self.assertEqual(len(rounds), 24)
        for at, seen in rounds:
            expected = [e for e in mine if e[0] > at]
            self.assertTrue(seen, 'a query at %d saw nothing in 1.3 s' % at)
            self.assertEqual(seen, expected[:len(seen)])
        # Some of them arrived while the block after their answer was
        # already under way: its first events were sent before they asked
        self.assertTrue(any(seen and seen[0][0] == at + 1 for at, seen in rounds))

    @testutil.psinode_test
    async def test_first_subscriber_reads_again_once(self, cluster):
        # With no socket subscribed the node does not write UI events at
        # all. The first socket to subscribe while a block that has already
        # emitted some is being built cannot be given that block whole: it
        # is sent what the block emits from then on (gofractally/psibase#2451;
        # nothing here does) and, when the block ends, ONE EventsReset(that
        # block). From the next block on it is sent everything, exactly.
        # History events are always written (the indexer reads them), so a
        # block with only those is whole and brings no reset.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter = account_to_number(EMITTER)
        async def push(method, data, wait_for='block'):
            def go():
                trx = Transaction(a.get_tapos(), claims=[],
                                  actions=[Action('alice', EMITTER, method, data)])
                transact.push_transaction(trx, wait_for=wait_for)
            await asyncio.to_thread(go)
        async def attempt(n, method, data):
            # Nobody is subscribed, and has not been for longer than the
            # moment for which events are still written after the last
            # subscriber has gone. A transaction emits; a socket
            # subscribes at once, most often in the same block. (The push
            # is answered at the level speculative, when the node has run
            # the transaction: an answer at the level block comes when
            # the block is finished, and no subscription could fall in it.)
            await asyncio.sleep(2.6)
            await push(method, data, wait_for='speculative')
            async with websockets.unix_connect(a.socketpath, url) as ws:
                listener = Listener(ws)
                await listener.subscribe([{'service': EMITTER}])
                messages = []
                end = asyncio.get_running_loop().time() + 2.5
                while True:
                    left = end - asyncio.get_running_loop().time()
                    if left <= 0:
                        break
                    try:
                        messages.append(parse(await asyncio.wait_for(ws.recv(), left)))
                    except asyncio.TimeoutError:
                        break
                # Whatever it was told, it is exact from here on
                await push('pub', {'bit': 0, 'text': 'after %d' % n})
                (text, _, block), = await listener.texts(1)
                self.assertEqual(text, 'after %d' % n)
                if messages:
                    self.assertGreater(block, messages[-1][1])
                self.assertTrue(await listener.quiet(2))
                return listener.after, messages
        # Until a subscription has landed in the block of the event before it
        reset = None
        for n in range(8):
            after, messages = await attempt(n, 'pub', {'bit': 0, 'text': 'unseen %d' % n})
            # Nothing of what the incomplete block emitted before, and at
            # most one message: the reset
            self.assertLessEqual(len(messages), 1, messages)
            for kind, block, _ in messages:
                self.assertEqual((kind, block), (RESET, after + 1))
                reset = block
            if reset is not None:
                break
            await asyncio.sleep(0.13)
        self.assertIsNotNone(reset, 'no subscription landed in the block of the event before it')
        # A block that emitted only history before its first subscriber is
        # whole: no reset, however the subscription falls
        for n in range(3):
            _, messages = await attempt(100 + n, 'hist',
                                        {'bit': 0, 'audience': [], 'text': 'stored %d' % n})
            self.assertEqual([m for m in messages if m[0] == RESET], [])
            await asyncio.sleep(0.13)

    @testutil.psinode_test
    async def test_filter_made_before_the_service_has_code_carries_its_events(self, cluster):
        # A filter is a standing interest in an ACCOUNT's events, not in
        # code that happens to be there. One made while the account has no
        # code (here: while there is no such account at all, and again
        # while it is an account without code) is accepted like any other,
        # and what the service emits once it has code arrives on the same
        # connection, with nothing asked again.
        #
        # The browser host rests on this: it counts such a filter as heard
        # (nothing can come from a service that has no code) and does not
        # ask again when a chain later gets the service.
        #
        # Fails if a node drops a filter whose service had no code when the
        # filter was made (shown by a planted fault: such a filter is then
        # not acknowledged and `subscribe` times out), or keeps it and never
        # matches it (the event does not come and `texts` times out).
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install_local(['XEvents'])
        a.wait(new_block())

        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        def connect():
            return websockets.unix_connect(a.socketpath, url)

        async with connect() as ws_early, connect() as ws_bare:
            # No account of that name yet
            early = Listener(ws_early)
            await early.subscribe([{'service': EMITTER}])
            # The account without code, made as an install's own first
            # step makes it (owned by the one who installs: the install
            # below then takes it as it is). Mode 2: it must be new.
            await asyncio.to_thread(
                transact.push_action, 'root', 'auth-delg', 'newAccount',
                {'name': EMITTER, 'owner': 'root', 'mode': 2})
            bare = Listener(ws_bare)
            await bare.subscribe([{'service': EMITTER}])
            self.assertTrue(await early.quiet(2))
            self.assertTrue(await bare.quiet(1))

            # The service gets its code while both sockets stay open
            await asyncio.to_thread(
                a.install, sources=[testutil.test_packages()], packages=['UiEmitter'])
            await asyncio.to_thread(
                transact.push_action, 'alice', EMITTER, 'pub', {'bit': 0, 'text': 'after the code'})
            self.assertEqual([t[:2] for t in await early.texts(1)], [('after the code', 1)])
            self.assertEqual([t[:2] for t in await bare.texts(1)], [('after the code', 1)])

    @testutil.psinode_test
    async def test_subscriber_limit(self, cluster):
        # A node takes so many subscribed sockets (--max-websockets). One
        # more is closed, and told why; the ones that are subscribed go on,
        # and when one of them leaves there is room again.
        (a,) = cluster.complete(*testutil.generate_names(1), extra_args=['--max-websockets', '2'])
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        async def push(text):
            await asyncio.to_thread(transact.push_action, 'alice', EMITTER, 'pub',
                                    {'bit': 0, 'text': text})
        async def refused(ws):
            # Subscribes and is closed with the reason
            await ws.send(request(subscribe=filters([{'service': EMITTER}])))
            try:
                while True:
                    await asyncio.wait_for(ws.recv(), 10)
            except websockets.exceptions.ConnectionClosed as e:
                return (e.rcvd.code, e.rcvd.reason) if e.rcvd is not None else None
        async with websockets.unix_connect(a.socketpath, url) as one, \
                   websockets.unix_connect(a.socketpath, url) as two:
            first, second = Listener(one), Listener(two)
            await first.subscribe([{'service': EMITTER}])
            await second.subscribe([{'service': EMITTER}])
            async with websockets.unix_connect(a.socketpath, url) as three:
                # 1013: try again later
                self.assertEqual(await refused(three), (1013, 'too many subscribers'))
            # A socket that does not subscribe is not counted or refused
            async with websockets.unix_connect(a.socketpath, url) as idle:
                await push('both')
                self.assertEqual([t[0] for t in await first.texts(1)], ['both'])
                self.assertEqual([t[0] for t in await second.texts(1)], ['both'])
                await idle.ping()
        # Both have left: two more may come
        async with websockets.unix_connect(a.socketpath, url) as one, \
                   websockets.unix_connect(a.socketpath, url) as two:
            first, second = Listener(one), Listener(two)
            await first.subscribe([{'service': EMITTER}])
            await second.subscribe([{'service': EMITTER}])
            # (the first subscriber after nobody may be told to read again)
            await asyncio.sleep(1.5)
            await push('again')
            for listener in (first, second):
                while True:
                    kind, block, events = parse(await asyncio.wait_for(listener.websocket.recv(), 15))
                    # (and a block still being built is given from its start)
                    if kind == EVENTS:
                        texts = [e[2] for e in events]
                        self.assertTrue(set(texts) <= {b'both', b'again'}, texts)
                        if b'again' in texts:
                            break
                    else:
                        self.assertEqual(kind, RESET)

    @testutil.psinode_test
    async def test_slowest_is_shed(self, cluster):
        # When the thread that serves subscriptions is behind the chain by
        # its budget (--socket-lag-budget), the connections with the most
        # waiting are closed, "too slow", and the others go on. With a
        # budget of 0 it is behind whenever a transaction arrives, so the
        # test does not depend on how fast the machine is: a socket that
        # never reads is closed as soon as something waits for it in the
        # node; one that reads has nothing waiting and stays.
        (a,) = cluster.complete(*testutil.generate_names(1),
                                extra_args=['--socket-lag-budget', '0'])
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        alice_token = transact.login('alice')
        url = websocket_url(a, '/subscribe', service='x-events')
        def shed():
            with a.get('/native/admin/perf', service='x-admin') as reply:
                reply.raise_for_status()
                return reply.json()['events']['socketsShed']
        async def push(method, data):
            await asyncio.to_thread(transact.push_action, 'alice', EMITTER, method, data)
        # The one that never reads. Its side of the connection takes as
        # little as can be arranged, so that what the node sends it soon
        # waits in the node, whatever the system's buffers are: a small
        # receive buffer on its socket, and a queue of one message that
        # nobody takes, which stops the library from reading the socket.
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
        sock.connect(a.socketpath)
        sock.setblocking(False)
        stalled = await websockets.unix_connect(None, url, sock=sock, max_queue=1, max_size=None)
        await stalled.send(request(subscribe=filters([{'service': EMITTER}])))
        def counts():
            with a.get('/native/admin/perf', service='x-admin') as reply:
                reply.raise_for_status()
                events = reply.json()['events']
                return events['socketsShed'], events['subscribers']
        async with websockets.unix_connect(a.socketpath, url) as ws:
            # The one that reads asks for events of type bit 1 only: the
            # flood below (type bit 0) is not for it
            reader = Listener(ws)
            await reader.subscribe([{'service': EMITTER, 'mask': 2}])
            # (past the block they subscribed in)
            await asyncio.sleep(1.5)
            self.assertEqual(await asyncio.to_thread(counts), (0, 2))
            # About 2 MB of events a transaction, until they wait in the
            # node for the socket that does not read: then the next
            # transaction ends it. Bounded by bytes and by time.
            pushed, start = 0, asyncio.get_running_loop().time()
            while not await asyncio.to_thread(shed):
                self.assertLess(pushed, 80 * 1000 * 2000,
                                '%d bytes pushed, nothing shed' % pushed)
                self.assertLess(asyncio.get_running_loop().time() - start, 120,
                                '%d bytes pushed in two minutes, nothing shed' % pushed)
                await push('many', {'count': 1000, 'size': 2000})
                pushed += 1000 * 2000
            # The node's own account, while the client is STILL not
            # reading: one connection shed, and it is no subscriber
            self.assertEqual(await asyncio.to_thread(counts), (1, 1))
            # And the node does not wait for a peer that does not read to
            # take its close: within its deadline (1 s) the connection is
            # ended, whatever the peer does. So when the client reads at
            # last, what was in its buffers is followed by the end, in a
            # bounded time: a close frame (1008, "too slow") if that got
            # through, otherwise a connection that is simply gone.
            await asyncio.sleep(2.5)
            end = asyncio.get_running_loop().time() + 30
            ended = None
            try:
                while True:
                    self.assertLess(asyncio.get_running_loop().time(), end,
                                    'the node never ended the connection it shed')
                    await asyncio.wait_for(stalled.recv(), 15)
            except websockets.exceptions.ConnectionClosed as e:
                ended = (e.rcvd.code, e.rcvd.reason) if e.rcvd is not None else None
            self.assertIn(ended, (None, (1008, 'too slow')))
            # The one that reads was sent none of that, had nothing
            # waiting, and goes on
            await push('pub', {'bit': 1, 'text': 'still here'})
            texts = []
            while 'still here' not in texts:
                kind, _, events = parse(await asyncio.wait_for(ws.recv(), 15))
                self.assertIn(kind, (EVENTS, RESET))
                texts += [e[2].decode() for e in events]
            await push('pub', {'bit': 1, 'text': 'and here'})
            self.assertEqual([t[0] for t in await reader.texts(1)], ['and here'])
            self.assertEqual(await asyncio.to_thread(counts), (1, 1))

            # One that is behind but does read is told why: the close
            # frame reaches it. It reads all the while, but slowly: a
            # message a second, and the library holds one more (a small
            # receive buffer does not make a reader slow on every system:
            # Linux ignores it for this kind of socket, and a reader
            # that is as fast as it can be has nothing waiting in the
            # node). Transactions of 1.6 MB each are sent two at once, so
            # that one is still waiting for it when another arrives. Once
            # the node has ended it, it reads as fast as it can, to the
            # close frame.
            sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
            sock.connect(a.socketpath)
            sock.setblocking(False)
            slow = await websockets.unix_connect(None, url, sock=sock, max_queue=1, max_size=None)
            await slow.send(request(subscribe=filters([{'service': EMITTER}])))
            ended_by_node = asyncio.Event()
            async def read_to_the_end():
                try:
                    while True:
                        await asyncio.wait_for(slow.recv(), 30)
                        try:
                            await asyncio.wait_for(ended_by_node.wait(), 1)
                        except asyncio.TimeoutError:
                            pass
                except websockets.exceptions.ConnectionClosed as e:
                    return (e.rcvd.code, e.rcvd.reason) if e.rcvd is not None else None
            reading = asyncio.ensure_future(read_to_the_end())
            await asyncio.sleep(1.5)
            for attempt in range(10):
                await asyncio.gather(push('many', {'count': 800, 'size': 2000}),  # (not the same transaction twice)
                                     push('many', {'count': 801, 'size': 2000}))
                if (await asyncio.to_thread(shed)) == 2:
                    break
                await asyncio.sleep(0.3)
            ended_by_node.set()
            self.assertEqual(await asyncio.to_thread(shed), 2)
            self.assertEqual(await asyncio.wait_for(reading, 30), (1008, 'too slow'))
            self.assertEqual(await asyncio.to_thread(counts), (2, 1))

    @testutil.psinode_test
    async def test_block_in_parts(self, cluster):
        # A transaction's events are sent when the transaction has
        # succeeded. The block's own event is the last of its block, sent
        # when the block is finished: so a block can come in several
        # messages, in order, and its own event closes it.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter, block_service = account_to_number(EMITTER), account_to_number('transact')
        async with websockets.unix_connect(a.socketpath, url) as ws:
            listener = Listener(ws)
            await listener.subscribe([{'service': EMITTER}, {'service': 'transact'}])
            pushed = asyncio.ensure_future(asyncio.to_thread(
                transact.push_action, 'alice', EMITTER, 'many', {'count': 3, 'size': 10}))
            seen = []
            found = None
            while found is None or (found, block_service) not in seen:
                kind, block, events = parse(await asyncio.wait_for(ws.recv(), 15))
                self.assertEqual(kind, EVENTS)
                self.assertGreater(block, listener.after)
                for service, _, _ in events:
                    seen.append((block, service))
                    if service == emitter:
                        found = block
            await pushed
            # Blocks in order; within each, what its transactions emitted
            # and then, once, its own event
            self.assertEqual([b for b, _ in seen], sorted(b for b, _ in seen))
            for num in {b for b, _ in seen}:
                services = [s for b, s in seen if b == num]
                self.assertEqual(services[-1], block_service)
                self.assertEqual(services.count(block_service), 1)
            self.assertEqual([s for b, s in seen if b == found],
                             [emitter] * 3 + [block_service])

    @testutil.psinode_test
    async def test_query_over_socket(self, cluster):
        # The query goes over the socket and carries its subscription: it
        # is answered with the block it was read at, and the service's
        # events follow from the next block under the query's number.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        alice_token = transact.login('alice')
        bob_token = transact.login('bob')
        url = websocket_url(a, '/subscribe', service='x-events')
        def push(method, data):
            return asyncio.to_thread(transact.push_action, 'alice', EMITTER, method, data)
        async def recv(ws, timeout=15):
            return await asyncio.wait_for(ws.recv(), timeout)
        async def query(ws, sub):
            await ws.send(request(query=Query(sub, account_to_number(EMITTER),
                                              target='/common/tapos/head', method='GET')))
            message = await recv(ws)
            # A packed QueryResult: [u32 14], sub, block, status, where the body is
            kind, fixed, got, block, status, at = struct.unpack_from('<BIIIHI', message, 0)
            self.assertEqual((kind, fixed, got, status, at), (RESULT, 14, sub, 200, 14))
            # (the body: the packed head a signer reads, 67 bytes, the first its size)
            body = bytes(message[5 + at:])
            self.assertEqual((len(body), body[0]), (67, 66))
            return block
        async def events(ws):
            message = await recv(ws)
            kind, _, block, sub = struct.unpack_from('<BIII', message, 0)
            self.assertEqual(kind, EVENTS)
            _, _, parsed = parse(message)
            return block, sub, [data.decode() for _, _, data in parsed]
        async def quiet(ws, seconds=3):
            with self.assertRaises(asyncio.TimeoutError):
                await asyncio.wait_for(ws.recv(), seconds)

        async with websockets.unix_connect(a.socketpath, url) as ws:
            await ws.send(request(token=alice_token))
            at = await query(ws, 17)
            self.assertLessEqual(at, a.get_block_header()['blockNum'])
            await push('priv', {'bit': 0, 'audience': ['alice'], 'text': 'after the query'})
            block, sub, texts = await events(ws)
            self.assertEqual((sub, texts), (17, ['after the query']))
            self.assertGreater(block, at)

            # Asking again replaces the subscription: one stream per service.
            # The event came when its transaction succeeded, while its block
            # was still being built, so the answer can be from the block
            # before. The new subscription is then given that block from its
            # start: the event again, which the answer does not have yet.
            at2 = await query(ws, 18)
            self.assertGreaterEqual(at2, block - 1)
            if at2 < block:
                self.assertEqual(await events(ws), (block, 18, ['after the query']))
            await push('pub', {'bit': 0, 'text': 'second'})
            block, sub, texts = await events(ws)
            self.assertEqual((sub, texts), (18, ['second']))
            self.assertGreater(block, at2)
            await quiet(ws, 1)

            # The same service read as another account: what follows is
            # bob's, and nothing of alice's is sent any more. (Asked once
            # the block of 'second' is finished, so that it is not his.)
            a.wait(new_block())
            await ws.send(request(token=bob_token))
            await query(ws, 19)
            await push('priv', {'bit': 0, 'audience': ['alice'], 'text': 'not for bob'})
            await push('priv', {'bit': 0, 'audience': ['bob'], 'text': 'for bob'})
            block, sub, texts = await events(ws)
            self.assertEqual((sub, texts), (19, ['for bob']))
            await quiet(ws, 1)

        # Every block: the node's own public event, in the name of the
        # transaction service. Subscribing to it is the tick.
        async with websockets.unix_connect(a.socketpath, url) as ws:
            await ws.send(request(subscribe=[Filter(account_to_number('transact'), 1 << 55, UI)]))
            kind, after, _ = parse(await recv(ws))
            self.assertEqual(kind, SUBSCRIBED)
            seen = []
            for _ in range(3):
                message = await recv(ws)
                kind, block, parsed = parse(message)
                self.assertEqual((kind, len(parsed)), (EVENTS, 1))
                service, type_, data = parsed[0]
                self.assertEqual(service, account_to_number('transact'))
                self.assertEqual(split(type_), (UI, 1 << 55))
                # [u8 88], blockNum, time (microseconds), producer, commitNum, id, previous
                fixed, num, micros, producer, commit = struct.unpack_from('<BIqQI', data, 0)
                self.assertEqual((fixed, num), (88, block))
                self.assertEqual(len(data), 1 + 4 + 8 + 8 + 4 + 32 + 32)
                self.assertLessEqual(commit, num)
                seen.append(num)
            self.assertEqual(seen, [after + 1, after + 2, after + 3])

        # Text is not spoken here, and neither is anything that is not the
        # packed request: the socket closes, so the client knows at once
        for bad in (json.dumps({'subscribe': [{'service': EMITTER}]}), b'\x01\x02\x03'):
            async with websockets.unix_connect(a.socketpath, url) as ws:
                await ws.send(bad)
                with self.assertRaises(websockets.exceptions.ConnectionClosed):
                    await recv(ws)

        # So is a query that is not a small request
        for big in (Query(9, account_to_number(EMITTER), target='/proxy/' + SERVICE + '/graphql', method='GET'),
                    Query(9, account_to_number(EMITTER), target='/' + 'a' * 2048, method='GET'),
                    Query(9, account_to_number(EMITTER), body='a' * (64 * 1024 + 1))):
            async with websockets.unix_connect(a.socketpath, url) as ws:
                await ws.send(request(query=big))
                with self.assertRaises(websockets.exceptions.ConnectionClosed):
                    await recv(ws)

        # Signing out on the same socket: an empty token, and what is
        # asked next is read as nobody
        async with websockets.unix_connect(a.socketpath, url) as ws:
            await ws.send(request(token=alice_token))
            await query(ws, 30)
            await push('priv', {'bit': 0, 'audience': ['alice'], 'text': 'signed in'})
            self.assertEqual((await events(ws))[1:], (30, ['signed in']))
            await ws.send(request(token=''))
            await query(ws, 31)
            await push('priv', {'bit': 0, 'audience': ['alice'], 'text': 'signed out'})
            await push('pub', {'bit': 0, 'text': 'public'})
            self.assertEqual((await events(ws))[1:], (31, ['public']))

        # With no token the query is anonymous, and so is what follows
        async with websockets.unix_connect(a.socketpath, url) as ws:
            await query(ws, 5)
            await push('priv', {'bit': 0, 'audience': ['alice'], 'text': 'private'})
            await push('pub', {'bit': 0, 'text': 'public'})
            block, sub, texts = await events(ws)
            self.assertEqual((sub, texts), (5, ['public']))

    @testutil.psinode_test
    async def test_identity_gate(self, cluster):
        # A node that answers only whom it can bill holds the socket to the
        # same rule as a request: nobody is told nothing, not even what is
        # public
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        alice_token = transact.login('alice')
        url = websocket_url(a, '/subscribe', service='x-events')
        def connect():
            return websockets.unix_connect(a.socketpath, url)

        # Not required: anybody may subscribe to what is public
        async with connect() as ws:
            await Listener(ws).subscribe([{'service': EMITTER}])

        with a.put('/identity_gate', service='x-http', json={'required': True}) as reply:
            reply.raise_for_status()

        async with connect() as ws:
            await ws.send(request(subscribe=filters([{'service': EMITTER}])))
            with self.assertRaises(websockets.exceptions.ConnectionClosed):
                await asyncio.wait_for(ws.recv(), 10)
        async with connect() as ws:
            await ws.send(request(query=Query(3, account_to_number(EMITTER),
                                              target='/common/tapos/head', method='GET')))
            with self.assertRaises(websockets.exceptions.ConnectionClosed):
                await asyncio.wait_for(ws.recv(), 10)
        # An account, with its token, is served: any service, since a token
        # is the account's and not one app's
        async with connect() as ws:
            alice = Listener(ws)
            await alice.sign_in(alice_token)
            await alice.subscribe([{'service': EMITTER}])
            await alice.subscribe([{'service': 'transact'}])
        # A token that is no good is not somebody the node knows
        async with connect() as ws:
            await ws.send(request(token='not-a-token', subscribe=filters([{'service': EMITTER}])))
            with self.assertRaises(websockets.exceptions.ConnectionClosed):
                await asyncio.wait_for(ws.recv(), 10)

    # WHO A SOCKET IS (gofractally/psibase#3386, gofractally/psibase#2817).
    # NOTHING OF THE OPENING REQUEST SAYS IT: x-events reads no session
    # there, neither a cookie nor a token in the Authorization header, and
    # every socket opens as nobody. The one road to being somebody is a
    # `token` message on the socket. So a socket that reads as somebody
    # holds that somebody's token, and the token is looked at again when
    # the socket asks for more (the cases after these). And a cookie, which
    # a browser sends with a socket that a page of any host of the same
    # network opens (whether a cookie is sent goes by the registrable
    # domain, so `SameSite=Strict` does not keep it back: by the
    # specification; no browser is run here), is never the person
    # speaking. Three cases share what follows.
    def socket_owners(self, cluster):
        '''A node with the emitter and x-events, and what the cases ask with: a session
        of alice's and one of bob's, the origin of a host's page, a socket subscribed to
        the emitter, three events, and what a socket was sent of them.'''
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        def page_of(label):
            return {'Origin': 'https://%s.%s' % (label, a.hostname)}
        def cookie(token):
            return {'Cookie': '__Host-SESSION=' + token}
        def bearer(token):
            return {'Authorization': 'Bearer ' + token}
        async def listen(ws, token=None):
            # Says who it is first, if it is given a token to say it with
            listener = Listener(ws)
            if token is not None:
                await listener.sign_in(token)
            await listener.subscribe([{'service': EMITTER}])
            return listener
        async def emit():
            # One event for alice, one for bob, one for everybody, in that order
            for method, data in (('priv', {'bit': 0, 'audience': ['alice'], 'text': 'for alice'}),
                                 ('priv', {'bit': 0, 'audience': ['bob'], 'text': 'for bob'}),
                                 ('pub', {'bit': 0, 'text': 'for all'})):
                await asyncio.to_thread(transact.push_action, 'alice', EMITTER, method, data)
        async def sent(listener):
            # Up to the public one, which every socket is sent and is the last
            texts = []
            while 'for all' not in texts:
                texts += [text for text, _, _ in await listener.texts(1)]
            return texts
        return types.SimpleNamespace(
            a=a, url=websocket_url(a, '/subscribe', service='x-events'),
            alice=transact.login('alice'), bob=transact.login('bob'),
            page_of=page_of, cookie=cookie, bearer=bearer, listen=listen, emit=emit, sent=sent)

    @testutil.psinode_test
    async def test_cookie_at_the_handshake_is_nobody(self, cluster):
        # A session cookie on the opening request is nobody, WHATEVER ORIGIN
        # the request names: the page of an app (the fault of
        # gofractally/psibase#3386: a browser sends x-events' own cookie
        # with that page's socket), a page at x-events' own host, and no
        # origin at all (a client that is no browser). Each of the three
        # sockets is sent what is public and nothing addressed to alice,
        # whom the cookie names. (The app's page is the emitter's own: a
        # page of another app's host is refused the emitter's events
        # whoever it is, gofractally/psibase#3424, and would say nothing of
        # the cookie.)
        #
        # Fails if x-events reads the opening request's session: taken as it
        # comes, all three are sent 'for alice'; judged as other requests'
        # sessions are (`sessionUser`), the last two are.
        t = self.socket_owners(cluster)
        cookie = t.cookie(t.alice)
        async with open_socket(t.a, t.url, {}) as ws_known, \
                   open_socket(t.a, t.url, {**cookie, **t.page_of(EMITTER)}) as ws_page, \
                   open_socket(t.a, t.url, {**cookie, **t.page_of('x-events')}) as ws_own, \
                   open_socket(t.a, t.url, cookie) as ws_none:
            known = await t.listen(ws_known, t.alice)
            others = [await t.listen(ws) for ws in (ws_page, ws_own, ws_none)]
            await t.emit()
            # (the event for alice was sent: a socket that is alice has it)
            self.assertEqual(await t.sent(known), ['for alice', 'for all'])
            for other in others:
                self.assertEqual(await t.sent(other), ['for all'])

    @testutil.psinode_test
    async def test_origin_null_opens_no_socket(self, cluster):
        # `Origin: null` is what a browser sends for a page that has no
        # origin of its own to name: a frame that is sandboxed, a page
        # opened from a file. It NAMES an origin, and not one of this
        # network's hosts, so it is held as a page of another site is: no
        # socket is opened for it (400), with nothing more, with a cookie
        # of alice's, and with a token of hers in the header. It is not the
        # client that names no origin at all, which opens a socket as
        # nobody (the case above, and the last step here).
        #
        # Fails if `null` is taken for no origin (the socket opens), and if
        # the check of the origin goes with the read of the session, which
        # the opening request no longer gets.
        t = self.socket_owners(cluster)
        async def refused(headers):
            '''The status an opening request is refused with'''
            with self.assertRaises(websockets.exceptions.InvalidHandshake) as refusal:
                async with open_socket(t.a, t.url, headers):
                    pass
            # (the exception's shape depends on the version of the module)
            response = getattr(refusal.exception, 'response', None)
            return response.status_code if response is not None else refusal.exception.status_code
        null = {'Origin': 'null'}
        for headers in (null, {**null, **t.cookie(t.alice)}, {**null, **t.bearer(t.alice)}):
            self.assertEqual(await refused(headers), 400, headers)
        # (no origin named: a socket, and it is nobody's)
        async with open_socket(t.a, t.url, t.cookie(t.alice)) as ws:
            listener = await t.listen(ws)
            await t.emit()
            self.assertEqual(await t.sent(listener), ['for all'])

    @testutil.psinode_test
    async def test_origin_is_one_host_to_the_handshake_and_to_the_rule_between_hosts(
            self, cluster):
        # THE ORIGIN IS READ IN ONE WAY (gofractally/psibase#3424). The
        # opening request's Origin is read at two places: at the handshake,
        # which opens no socket for a page of another site, and by the rule
        # between two apps' hosts, which holds what the socket then asks to
        # what that page may ask. Both read the host out of it by one
        # function, so that no text is a host of this network to the one
        # and something else to the other.
        #
        # `Origin: https://other.example/.<the network's host>` was such a
        # text. No browser writes it (an origin is a scheme, a host and a
        # port: no path); a program can. The handshake took all that
        # follows `://` for the host, and that ends in the network's host:
        # a socket was opened. The rule cuts the host at the first `/`:
        # `other.example`, no host of the network, so the socket was no
        # page's and was let through at every service. The text names
        # another site: no socket, 400, as for `Origin: null`. The same
        # where the path spells the supervisor's host, whose page may ask
        # every app's service.
        #
        # What that leaves as it is: an app's page opens a socket, also
        # where its origin names a port (both places cut it), and is that
        # app's page: it listens to its own service.
        #
        # Fails if the handshake reads the host out of an Origin otherwise
        # than the rule does (101 for the first two: the socket opened),
        # and if it refuses a page of the network (not 101, or the last
        # socket is closed where it listens).
        t = self.socket_owners(cluster)
        async def answered(origin):
            '''The status an opening request that names this origin is answered with:
            101 where a socket opens'''
            try:
                async with open_socket(t.a, t.url, {'Origin': origin}):
                    return 101
            except websockets.exceptions.InvalidHandshake as refusal:
                # (the exception's shape depends on the version of the module)
                response = getattr(refusal, 'response', None)
                return response.status_code if response is not None else refusal.status_code
        own = t.page_of(EMITTER)['Origin']
        origins = ['https://other.example/.' + t.a.hostname,
                   'https://other.example/supervisor.' + t.a.hostname,
                   own,
                   own + ':1234']
        self.assertEqual([await answered(origin) for origin in origins], [400, 400, 101, 101])
        # (an app's page whose origin names a port is that app's page)
        async with open_socket(t.a, t.url, {'Origin': own + ':1234'}) as ws:
            listener = await t.listen(ws)
            await t.emit()
            self.assertEqual(await t.sent(listener), ['for all'])

    @testutil.psinode_test
    async def test_bearer_header_at_the_handshake_is_nobody(self, cluster):
        # A token in the Authorization header of the opening request is not
        # read either, from a page of a host that is not x-events' (the
        # emitter's own, which may ask for the emitter's events:
        # gofractally/psibase#3424) or from a client that names no origin:
        # the socket is nobody. Whoever holds a token says it in a message,
        # where the socket keeps it.
        #
        # Fails if x-events reads the opening request's session, as it comes
        # or through `sessionUser`, which takes a token in a header for the
        # account from wherever it is sent: both sockets are then sent
        # 'for alice'.
        t = self.socket_owners(cluster)
        header = t.bearer(t.alice)
        async with open_socket(t.a, t.url, {}) as ws_known, \
                   open_socket(t.a, t.url, {**header, **t.page_of(EMITTER)}) as ws_page, \
                   open_socket(t.a, t.url, header) as ws_none:
            known = await t.listen(ws_known, t.alice)
            others = [await t.listen(ws) for ws in (ws_page, ws_none)]
            await t.emit()
            self.assertEqual(await t.sent(known), ['for alice', 'for all'])
            for other in others:
                self.assertEqual(await t.sent(other), ['for all'])

    @testutil.psinode_test
    async def test_token_message_is_the_account_whatever_the_handshake_carried(self, cluster):
        # THE TOKEN MESSAGE IS THE ACCOUNT, whatever the opening request
        # carried: from a page of a host that is not x-events' with nothing
        # (what the supervisor's page does), with a cookie of alice's, and
        # with a token of alice's in the header. Each of the three then
        # says bob's token and is bob: not nobody, and not alice. The page
        # is the emitter's own, which may ask for the emitter's events:
        # WHO the socket is goes by the token and not by the handshake;
        # WHAT a page may ask goes by the page (gofractally/psibase#3424,
        # the cases of a page of another app's host).
        #
        # Fails if the token message is refused or not taken on such a
        # socket (sent 'for all' alone), or if something of the opening
        # request is kept over it (sent 'for alice').
        t = self.socket_owners(cluster)
        page = t.page_of(EMITTER)
        async with open_socket(t.a, t.url, page) as ws_page, \
                   open_socket(t.a, t.url, {**t.cookie(t.alice), **page}) as ws_cookie, \
                   open_socket(t.a, t.url, {**t.bearer(t.alice), **page}) as ws_header:
            bobs = [await t.listen(ws, t.bob) for ws in (ws_page, ws_cookie, ws_header)]
            await t.emit()
            for bob in bobs:
                self.assertEqual(await t.sent(bob), ['for bob', 'for all'])

    @testutil.psinode_test
    async def test_guests_cookie_or_header_at_the_handshake_is_nobody(self, cluster):
        # A GUEST is who it is by a token message too. On a node that
        # answers only whom it can bill, a guest (a passkey with no account
        # yet) is told of the chain's blocks and nothing else, and nobody is
        # told nothing. A guest's session on the opening request, as a
        # cookie or as a token in the header, from any origin or none, is
        # not read: such a socket is nobody, and is refused what nobody is
        # refused. A page of any app would otherwise have a guest's standing
        # for the asking. The same token in a message is the guest.
        #
        # Fails if the guest is read from the opening request's session: as
        # it comes, every socket below is told of blocks; judged as the
        # account of a session is, all but the last.
        #
        # (The page of another host is the supervisor's, which may ask
        # every app's service. A page of an app's own host is refused the
        # blocks, another app's events, whoever it is:
        # gofractally/psibase#3424. It would say nothing of the guest.)
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        guest = guest_session(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        cookie = {'Cookie': '__Host-SESSION=' + guest}
        header = {'Authorization': 'Bearer ' + guest}
        def page_of(label):
            return {'Origin': 'https://%s.%s' % (label, a.hostname)}
        with a.put('/identity_gate', service='x-http', json={'required': True}) as reply:
            reply.raise_for_status()
        async def told_of_blocks(headers, token=None):
            '''Whether a socket that opens with these headers (and then says this token,
            if any) may listen to the chain's blocks: if not, the node closes it.'''
            async with open_socket(a, url, headers) as ws:
                if token is not None:
                    await ws.send(request(token=token))
                await ws.send(request(subscribe=filters([{'service': 'transact'}])))
                try:
                    kind, _, _ = parse(await asyncio.wait_for(ws.recv(), 10))
                except websockets.exceptions.ConnectionClosed:
                    return False
                self.assertEqual(kind, SUBSCRIBED)
                return True

        # Nobody is told nothing on this node, wherever the socket is opened from
        self.assertFalse(await told_of_blocks({}))
        self.assertFalse(await told_of_blocks(page_of('supervisor')))
        # The guest by a token message, from wherever the socket is opened
        self.assertTrue(await told_of_blocks({}, token=guest))
        self.assertTrue(await told_of_blocks(page_of('supervisor'), token=guest))
        # The guest's token in the header of the opening request: nobody
        self.assertFalse(await told_of_blocks(header))
        self.assertFalse(await told_of_blocks({**header, **page_of('supervisor')}))
        # The guest's cookie on the opening request: nobody, whatever the origin
        self.assertFalse(await told_of_blocks(cookie))
        self.assertFalse(await told_of_blocks({**cookie, **page_of('x-events')}))
        self.assertFalse(await told_of_blocks({**cookie, **page_of('supervisor')}))

    # WHAT A PAGE MAY ASK OVER ITS SOCKET (gofractally/psibase#3424). A
    # query on the socket is a request to the service it names, and it is
    # to be held to what a request of the page that opened the socket is
    # held to. A page of one app's host that asks another app's host is
    # refused, 403, whatever token the request carries (`betweenHosts`,
    # services/system/HttpServerRequest.hpp): what it wants of another
    # service it asks through its own host, and is answered there as
    # nobody. A socket that such a page opened is to be refused the same
    # where it asks another app's service, also where it has said a token
    # the node takes: a token said on a socket is otherwise read as its
    # account at every service, for a page whose own requests are refused
    # at every app's host but its own. The page that opened a socket is
    # known by the Origin of the opening request, which a browser writes
    # and a page cannot. Two cases share what follows: the refusal, and
    # what the refusal is to leave as it is.
    def page_queries(self, t):
        '''What the two cases ask with, on the node of `socket_owners`: one query of the
        token service, which that service answers to alice and to nobody else, as a request
        of its own and as a message on a socket; the row in an answer to it; a query of the
        emitter on a socket; and what a socket was sent of the emitter's three events.'''
        tokens, emitter = account_to_number(SERVICE), account_to_number(EMITTER)
        # The row at alice's own address of the chain's first token, which
        # she made and holds from the boot (TestUsers). The token service
        # reads an address to its trustee, to its beneficiary and to an
        # issuer that sees all, alice each time here, and refuses everybody
        # else, nobody among them: "permission denied"
        own_row = ('{ address(tokenId: 1, trustee: "alice", beneficiary: "alice",'
                   ' kind: 0, tag: "0") { trustee } }')
        def direct(headers):
            # (status, body) of that query as a request of its own to the
            # token service's host, with these headers, from a client that
            # keeps no cookie
            with t.a.new_api().post('/graphql', SERVICE, data=own_row, headers={
                    'Content-Type': 'application/graphql', **headers}) as reply:
                return reply.status_code, reply.text
        async def result(ws, sub):
            # The next message, a packed QueryResult under `sub`: (status, body)
            message = await asyncio.wait_for(ws.recv(), 15)
            kind, fixed, got, _, status, at = struct.unpack_from('<BIIIHI', message, 0)
            self.assertEqual((kind, fixed, got, at), (RESULT, 14, sub, 14))
            return status, bytes(message[5 + at:])
        def refusal(page, service):
            # What a request of its own from that page to the service's host
            # is refused with: 403, and this body
            with t.a.new_api().get('/common/tapos/head', service, headers=page) as reply:
                self.assertEqual(reply.status_code, 403, reply.text)
                self.assertIn(REFUSED_BETWEEN_HOSTS, reply.text)
                return reply.text
        async def of_tokens(ws, sub, token=None, **also):
            # ONE message: that query of the token service under `sub`, and
            # with it the token where one is given, and whatever other
            # members are given. (status, body)
            await ws.send(request(token=token, query=Query(sub, tokens, body=own_row), **also))
            status, body = await result(ws, sub)
            return status, body.decode(errors='replace')
        async def of_emitter(ws, sub, token=None):
            # The same of the emitter, for the chain's head, which this
            # file's other cases ask of it: the status
            await ws.send(request(token=token, query=Query(
                sub, emitter, target='/common/tapos/head', method='GET')))
            return (await result(ws, sub))[0]
        def row(answer):
            # The row in an answer to the query of the token service: the
            # answer is 200, a GraphQL response with no error in it
            status, body = answer
            self.assertEqual(status, 200, body)
            reply = json.loads(body)
            self.assertNotIn('errors', reply, body)
            return reply['data']['address']
        async def told(ws):
            # What the socket is sent of the emitter's three events (`emit`
            # of `socket_owners`), up to the public one, which is the last
            # and which every socket that listens to the emitter is sent:
            # [(the number it came under, its text)]
            got = []
            while 'for all' not in [text for _, text in got]:
                message = await asyncio.wait_for(ws.recv(), 15)
                self.assertEqual(message[0], EVENTS)
                _, _, _, sub = struct.unpack_from('<BIII', message, 0)
                got += [(sub, data.decode()) for service, _, data in parse(message)[2]
                        if service == emitter]
            return got
        async def sent_before_the_answer(ws, sub):
            # What the socket is sent of the emitter before the answer under
            # `sub` comes: [(the number it came under, its text)]
            got = []
            while True:
                message = await asyncio.wait_for(ws.recv(), 15)
                if message[0] == RESULT:
                    self.assertEqual(struct.unpack_from('<BII', message, 0)[2], sub)
                    return got
                if message[0] != EVENTS:
                    self.assertIn(message[0], (SUBSCRIBED, GAP))
                    continue
                _, _, _, under = struct.unpack_from('<BIII', message, 0)
                got += [(under, data.decode()) for service, _, data in parse(message)[2]
                        if service == emitter]
        return types.SimpleNamespace(direct=direct, of_tokens=of_tokens, of_emitter=of_emitter,
                                     row=row, told=told, refusal=refusal, own_row=own_row,
                                     sent_before_the_answer=sent_before_the_answer)

    @testutil.psinode_test
    async def test_query_from_one_apps_page_to_another_apps_service_is_answered_403(
            self, cluster):
        # A page of the emitter's host asks the token service for what that
        # service answers to alice alone, with a token of alice's that the
        # node takes. As a request of its own it is refused: 403 and the
        # words of `betweenHosts`, the token notwithstanding. The same
        # query on a socket that the same page opened is to be refused the
        # same, in the ordinary answer frame and under its own number:
        # where the token was said alone, as the socket's first message
        # (as the supervisor's one socket says it), and where it comes
        # with the query, in one message (as a feed of many apps says each
        # app's).
        #
        # (Before the mend of gofractally/psibase#3424 the query over the
        # socket was answered, 200 and alice's row: x-events built the
        # request with no Origin, and `HttpServer::query` did not ask
        # `betweenHosts`.)
        #
        # A socket of such a page that has said no token: the case after
        # the next. That a refused query leaves the socket no filter, and
        # what becomes of a `subscribe` from such a page: the four cases
        # after that one.
        #
        # Fails if a query from a page of one app's host to another app's
        # service is answered (any status but 403; today 200), if it is
        # refused in other words than the request of its own is, and if
        # the socket is closed for it instead (the read of the answer ends
        # with the close).
        t = self.socket_owners(cluster)
        q = self.page_queries(t)
        page = t.page_of(EMITTER)

        # As a request of its own
        status, body = q.direct({**page, **t.bearer(t.alice)})
        self.assertEqual(status, 403, body)
        self.assertIn(REFUSED_BETWEEN_HOSTS, body)

        # On a socket that the same page opened
        async with open_socket(t.a, t.url, page) as ws_first, \
                   open_socket(t.a, t.url, page) as ws_with:
            await ws_first.send(request(token=t.alice))
            for ws, token in ((ws_first, None), (ws_with, t.alice)):
                status, body = await q.of_tokens(ws, 5, token=token)
                self.assertEqual(status, 403, body)
                self.assertIn(REFUSED_BETWEEN_HOSTS, body)

    @testutil.psinode_test
    async def test_query_from_the_services_page_or_the_supervisors_is_the_account(
            self, cluster):
        # WHAT THE REFUSAL OF THE CASE ABOVE IS TO LEAVE AS IT IS, so that
        # it is not made by refusing every socket that a page opened, or by
        # reading such a socket as nobody. Three sockets, each opened by a
        # page and each with alice's token:
        #
        # - a page of the token service's OWN host asks the token service
        #   the query of the case above, and is answered alice's row. Only
        #   the page that opened the socket differs from that case;
        # - a page of the emitter's host asks the EMITTER, its own service:
        #   answered, and read as alice (what the emitter emits for alice
        #   alone comes under the query's number);
        # - the SUPERVISOR's page, which acts for the person at every app,
        #   says the token once, as the socket's first message, and asks
        #   one service after another under it: the token service answers
        #   alice's row, and the query of the emitter is read as alice.
        #   Plugins of many apps ask their own services under that one
        #   token, so a rule made by the opening page's host has to leave
        #   the supervisor's host this.
        #
        # (That the row is alice's alone is held first: asked with no token,
        # the token service refuses.)
        #
        # Fails if the refusal is made for every socket that a page opened,
        # or for every query of the token service (the first socket is
        # refused); if a socket that an app's page opened is read as nobody
        # (the token service refuses the first socket, and the second is
        # sent 'for all' alone); if the supervisor's page is held as an
        # app's page is (its query of the token service is refused); and if
        # a socket's token is taken at one service only (the third
        # socket's second query is refused, or is sent 'for all' alone).
        t = self.socket_owners(cluster)
        q = self.page_queries(t)
        alices = {'trustee': 'alice'}

        # As a request of its own, from a client that names no page:
        # alice's row with alice's token, a refusal by the service with none
        self.assertEqual(q.row(q.direct(t.bearer(t.alice))), alices)
        self.assertIn('permission denied', q.direct({})[1])

        async with open_socket(t.a, t.url, t.page_of(SERVICE)) as ws_own, \
                   open_socket(t.a, t.url, t.page_of(EMITTER)) as ws_page, \
                   open_socket(t.a, t.url, t.page_of('supervisor')) as ws_host:
            # The token service's own page asks the token service
            self.assertEqual(q.row(await q.of_tokens(ws_own, 5, token=t.alice)), alices)
            # A page of the emitter's host asks the emitter
            self.assertEqual(await q.of_emitter(ws_page, 6, token=t.alice), 200)
            # The supervisor's page: the token, then one service after another
            await ws_host.send(request(token=t.alice))
            self.assertEqual(q.row(await q.of_tokens(ws_host, 7)), alices)
            self.assertEqual(await q.of_emitter(ws_host, 8), 200)

            # The two queries of the emitter were read as alice: each of the
            # two sockets is sent, under its query's number, what is for
            # alice alone and what is for everybody
            await t.emit()
            self.assertEqual(await q.told(ws_page), [(6, 'for alice'), (6, 'for all')])
            self.assertEqual(await q.told(ws_host), [(8, 'for alice'), (8, 'for all')])

    @testutil.psinode_test
    async def test_query_from_one_apps_page_to_another_apps_service_is_refused_with_no_token_too(
            self, cluster):
        # THE REFUSAL DOES NOT GO BY THE TOKEN (gofractally/psibase#3424). A
        # page of one app's host that asks another app's host is refused
        # whatever its request carries, with no token as with one: it is
        # the page that may not ask there, not somebody it speaks for. So a
        # socket that such a page opened and that has said NO token is
        # refused the same where it asks another app's service: 403 and
        # the words of `betweenHosts`, in the ordinary answer frame, as the
        # same page's own request is. (It was answered as nobody is.) The
        # socket stays open, and what the page asks of its OWN service on
        # it is answered, with no token too.
        #
        # And a socket that names NO page (a client that is no browser: the
        # command line tool, another node) is held to no page's rule, as
        # its request is not: with alice's token it is answered alice's row
        # at the token service.
        #
        # Fails if a page's query to another app's service is refused only
        # where the socket is somebody (the first status from the socket is
        # not 403: it is the token service's own answer to nobody), if the
        # refusal closes the socket or is made for every query of a socket
        # that a page opened (the query of its own service is not answered
        # 200), and if a socket that names no page is refused (no row).
        t = self.socket_owners(cluster)
        q = self.page_queries(t)
        page = t.page_of(EMITTER)

        # As a request of its own, with no token
        status, body = q.direct(page)
        self.assertEqual(status, 403, body)
        self.assertIn(REFUSED_BETWEEN_HOSTS, body)

        async with open_socket(t.a, t.url, page) as ws_page, \
                   open_socket(t.a, t.url, {}) as ws_none:
            # On a socket that the same page opened, which has said no token
            status, body = await q.of_tokens(ws_page, 5)
            self.assertEqual(status, 403, body)
            self.assertIn(REFUSED_BETWEEN_HOSTS, body)
            # ... and its own service answers it on the same socket
            self.assertEqual(await q.of_emitter(ws_page, 6), 200)
            # A socket that names no page, with alice's token
            self.assertEqual(q.row(await q.of_tokens(ws_none, 7, token=t.alice)),
                             {'trustee': 'alice'})

    @testutil.psinode_test
    async def test_subscribe_from_one_apps_page_to_another_apps_service_closes_the_socket(
            self, cluster):
        # A FILTER IS HELD TO THE RULE BETWEEN TWO APPS' HOSTS AS A QUERY IS
        # (gofractally/psibase#3424). What a socket is sent of a service's
        # events for an account is that service's data for the account, and
        # a page of another app's host is not to have it for a token: its
        # own request to that service's host is refused. A message that
        # names such a service in its `subscribe` is REFUSED WHOLE, in the
        # one shape this socket refuses a message in. It carries no query
        # to answer, so the socket is closed: with a close code of its own
        # (4403; not 4401, which tells a page to sign in again) and, as the
        # reason, the words the page's own request is refused with. Nothing
        # is said on the socket first: no `subscribed`, no event.
        #
        # A page of the token service's host, with a token of alice's that
        # the node takes, asks for the EMITTER's events: where the token
        # was said first, alone, and where it comes with the subscribe in
        # one message. (Both were subscribed, and sent what is for alice.)
        #
        # Fails if such a socket is subscribed ('not closed', and the kinds
        # of what it was sent), if it is quietly read as nobody instead (the
        # same, one event fewer), and if it is closed in other words or
        # under the code of an ended token.
        t = self.socket_owners(cluster)
        q = self.page_queries(t)
        page = t.page_of(SERVICE)
        closed = (BETWEEN_HOSTS_CLOSE, q.refusal(page, EMITTER))
        subscribe = filters([{'service': EMITTER}])
        async with open_socket(t.a, t.url, page) as ws_first, \
                   open_socket(t.a, t.url, page) as ws_with:
            # The token alone, which is taken; then the subscribe alone
            await ws_first.send(request(token=t.alice))
            await ws_first.send(request(subscribe=subscribe))
            # The token and the subscribe in one message
            await ws_with.send(request(token=t.alice, subscribe=subscribe))
            await t.emit()
            self.assertEqual(await closing(ws_first), (closed, []))
            self.assertEqual(await closing(ws_with), (closed, []))

    @testutil.psinode_test
    async def test_subscribe_from_one_apps_page_with_no_token_closes_the_socket_too(
            self, cluster):
        # THE SAME WITH NO TOKEN (gofractally/psibase#3424): the rule does
        # not go by the token. A page of the token service's host that has
        # said no token asks for the emitter's events: the socket is closed
        # as in the case above, and is not read as nobody (it was: it was
        # subscribed, and sent what is public).
        #
        # What the refusal leaves as it is: a page of the EMITTER's own
        # host that has said no token listens to the emitter, and is sent
        # what is public.
        #
        # Fails if a page's socket without a token is subscribed to another
        # app's service ('not closed', and the kinds of what it was sent),
        # and if every socket that a page opened is refused a subscribe (the
        # emitter's own page is sent nothing: that read fails on a closed
        # socket).
        t = self.socket_owners(cluster)
        q = self.page_queries(t)
        page = t.page_of(SERVICE)
        closed = (BETWEEN_HOSTS_CLOSE, q.refusal(page, EMITTER))
        async with open_socket(t.a, t.url, page) as ws, \
                   open_socket(t.a, t.url, t.page_of(EMITTER)) as ws_own:
            own = await t.listen(ws_own)
            await ws.send(request(subscribe=filters([{'service': EMITTER}])))
            await t.emit()
            self.assertEqual(await t.sent(own), ['for all'])
            self.assertEqual(await closing(ws), (closed, []))

    @testutil.psinode_test
    async def test_a_message_refused_between_hosts_is_refused_whole_and_leaves_no_filter(
            self, cluster):
        # REFUSED WHOLE (gofractally/psibase#3424): nothing of a message
        # that the rule between two apps' hosts refuses is applied. No
        # filter is made or replaced for it, an `unsubscribe` in it is not
        # done, and a token in it is not taken. Its query is answered 403
        # and the socket stays open.
        #
        # 1. A REFUSED QUERY LEAVES NO FILTER. A page of the token
        #    service's host says alice's token and asks the EMITTER under
        #    the number 6: refused, 403. The emitter then emits for alice
        #    and for everybody: the socket is sent neither. (The query was
        #    answered, and both came under 6.)
        # 2. NOTHING ELSE OF THE MESSAGE IS DONE. A page of the emitter's
        #    host says alice's token with a query of its own service under
        #    5. Then ONE message brings bob's token, unsubscribes from the
        #    emitter, and asks the TOKEN service: refused, 403. The socket
        #    is alice still and listens to the emitter still: it is sent
        #    what is for alice and what is for everybody, under 5. (The
        #    message was applied: the socket was bob, and was sent nothing
        #    of the emitter.)
        #
        # What each socket was sent of the emitter is read up to the answer
        # to a later query of that page's own service, which comes after
        # the events: a socket of alice's that names no page was sent them
        # first.
        #
        # Fails, in one line of four parts, if either query is answered
        # (200), if the refused query leaves the socket its filter (events
        # under 6), and if the refused message's token or unsubscribe is
        # applied (no event under 5, or bob's).
        t = self.socket_owners(cluster)
        q = self.page_queries(t)
        emitter = account_to_number(EMITTER)
        async with open_socket(t.a, t.url, t.page_of(SERVICE)) as ws_none, \
                   open_socket(t.a, t.url, t.page_of(EMITTER)) as ws_kept, \
                   open_socket(t.a, t.url, {}) as ws_witness:
            witness = await t.listen(ws_witness, t.alice)
            # 1
            await ws_none.send(request(token=t.alice))
            refused = await q.of_emitter(ws_none, 6)
            # 2
            self.assertEqual(await q.of_emitter(ws_kept, 5, token=t.alice), 200)
            whole, _ = await q.of_tokens(ws_kept, 7, token=t.bob, unsubscribe=[emitter])

            await t.emit()
            self.assertEqual(await t.sent(witness), ['for alice', 'for all'])
            # Each page asks its own service once more: what came before that answer
            await ws_none.send(request(query=Query(8, account_to_number(SERVICE), body=q.own_row)))
            none_sent = await q.sent_before_the_answer(ws_none, 8)
            await ws_kept.send(request(query=Query(
                9, emitter, target='/common/tapos/head', method='GET')))
            kept_sent = await q.sent_before_the_answer(ws_kept, 9)
            self.assertEqual(
                (refused, none_sent, whole, kept_sent),
                (403, [], 403, [(5, 'for alice'), (5, 'for all')]))

    @testutil.psinode_test
    async def test_a_message_that_names_an_allowed_service_and_a_refused_one_is_refused_whole(
            self, cluster):
        # ONE MESSAGE THAT NAMES TWO SERVICES, ONE OF WHICH THE RULE REFUSES
        # (gofractally/psibase#3424). The rule between two apps' hosts is
        # asked of every service a message names, in its `query` and in its
        # `subscribe` alike, before anything of the message is done. One
        # that is refused refuses the whole message, also where the other
        # is the page's own service: the answer is 403 under the query's
        # number, whichever of the two was refused, nothing of the message
        # is applied, and the socket stays open.
        #
        # Two sockets of the EMITTER's own page, each with alice's token,
        # said first and taken:
        #
        # 1. AN ALLOWED QUERY WITH A REFUSED SUBSCRIBE. One message asks
        #    the emitter, the page's own service, under 6, and subscribes
        #    to the TOKEN service. Refused: 403 under 6 in the rule's
        #    words, and no `subscribed`. The query left no filter: of what
        #    the emitter then emits for alice and for everybody the socket
        #    is sent nothing. The same query ALONE, under 7, is then
        #    answered, 200: it was the subscribe that refused the message.
        #    (Before the mend: 200, then `subscribed`, and both events
        #    under 6.)
        # 2. THE MIRROR, A REFUSED QUERY WITH AN ALLOWED SUBSCRIBE. One
        #    message asks the token service under 5, and subscribes to the
        #    emitter. Refused: 403 under 5, and no `subscribed`. The
        #    subscribe left no filter: nothing of the emitter is sent.
        #    (Before the mend: 200 and alice's row, then `subscribed`, and
        #    both events.)
        #
        # What each socket was sent is read up to the answer to a later
        # query of the page's own service, which comes after the events: a
        # socket of alice's that names no page was sent them first.
        #
        # Fails, in one line of four parts, if the rule is asked of the
        # query's service alone where a message has a query (1: answered
        # 200, and events under 6), if the subscribe is asked after the
        # query was answered (1: 200), if a refused query leaves the
        # message's subscribe applied (2: `subscribed`, and events), and
        # if a refusal closes the socket (the later read ends with the
        # close).
        t = self.socket_owners(cluster)
        q = self.page_queries(t)
        tokens, emitter = account_to_number(SERVICE), account_to_number(EMITTER)
        page = t.page_of(EMITTER)
        words = q.refusal(page, SERVICE)
        def of_emitter(sub, **also):
            # A query of the emitter under `sub`, and whatever other
            # members are given, as one message
            return request(query=Query(sub, emitter, target='/common/tapos/head', method='GET'),
                           **also)
        async def up_to_the_answer(ws, sub):
            # What the socket is sent up to the answer under `sub`:
            # ((status, body) of that answer, [(number, text)] of the
            # emitter's events before it, [kind] of whatever else came
            # before it)
            events, others = [], []
            while True:
                message = await asyncio.wait_for(ws.recv(), 15)
                if message[0] == RESULT:
                    _, fixed, got, _, status, at = struct.unpack_from('<BIIIHI', message, 0)
                    self.assertEqual((fixed, got, at), (14, sub, 14))
                    body = bytes(message[5 + at:]).decode(errors='replace')
                    return (status, body), events, others
                if message[0] != EVENTS:
                    others.append(message[0])
                    continue
                _, _, _, under = struct.unpack_from('<BIII', message, 0)
                events += [(under, data.decode()) for service, _, data in parse(message)[2]
                           if service == emitter]
        def refusal_of(read):
            # (the status, whether the body is the rule's words, the rest)
            (status, body), events, others = read
            return status, body == words, events, others
        def status_of(read):
            # (the body of an answer the emitter gives is the chain's head)
            (status, _), events, others = read
            return status, events, others
        async with open_socket(t.a, t.url, page) as ws_query, \
                   open_socket(t.a, t.url, page) as ws_subscribe, \
                   open_socket(t.a, t.url, {}) as ws_witness:
            witness = await t.listen(ws_witness, t.alice)
            for ws in (ws_query, ws_subscribe):
                await ws.send(request(token=t.alice))
            # 1: the page's own service asked, another app's subscribed to
            await ws_query.send(of_emitter(6, subscribe=filters([{'service': SERVICE}])))
            first = refusal_of(await up_to_the_answer(ws_query, 6))
            # 2: another app's service asked, the page's own subscribed to
            await ws_subscribe.send(request(query=Query(5, tokens, body=q.own_row),
                                            subscribe=filters([{'service': EMITTER}])))
            second = refusal_of(await up_to_the_answer(ws_subscribe, 5))

            await t.emit()
            self.assertEqual(await t.sent(witness), ['for alice', 'for all'])
            # Each socket asks the page's own service, alone: what came before that answer
            await ws_query.send(of_emitter(7))
            first_after = status_of(await up_to_the_answer(ws_query, 7))
            await ws_subscribe.send(of_emitter(8))
            second_after = status_of(await up_to_the_answer(ws_subscribe, 8))
            self.assertEqual(
                (first, first_after, second, second_after),
                ((403, True, [], []), (200, [], []), (403, True, [], []), (200, [], [])))

    @testutil.psinode_test
    async def test_query_on_a_socket_whose_token_has_ended_closes_it(self, cluster):
        # A socket is signed in by a `token` message, and what it asks from
        # then on is read as that token's account. A sign-in ends: the
        # account's keys change (gofractally/psibase#2817), or its holder
        # gives the token up. The next QUERY on a socket whose token has
        # ended closes the socket, with a code and a word of its own
        # (4401, "invalid_token"): the client signs in again. The query is
        # not answered as nobody instead, which the client, believing it
        # reads as an account, could not tell from the account's own answer.
        #
        # Before this: the query was answered, read as nobody, and the
        # socket stayed open.
        #
        # The look at a query is what ends a socket that holds NO filter
        # (here alice's: it said who it is and asked nothing). One that
        # holds a filter does not wait for its next query: it is closed
        # when its token ends (gofractally/psibase#3381; here bob's, whose
        # token is given up, and the cases below).
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter = account_to_number(EMITTER)
        def connect():
            return websockets.unix_connect(a.socketpath, url)
        def whoami(token):
            with a.get('/common/whoami', 'explorer',
                       headers={'Authorization': 'Bearer ' + token}) as reply:
                reply.raise_for_status()
                return reply.json()['account']
        def head_query(sub):
            return request(query=Query(sub, emitter, target='/common/tapos/head', method='GET'))
        async def answered(ws, sub):
            # The query is answered: a packed QueryResult under its number, 200
            await ws.send(head_query(sub))
            message = await asyncio.wait_for(ws.recv(), 15)
            kind, fixed, got, _, status, _ = struct.unpack_from('<BIIIHI', message, 0)
            self.assertEqual((kind, fixed, got, status), (RESULT, 14, sub, 200))
        async def asked(ws, sub):
            # How the socket ended after a query, and the kinds of the
            # messages that came first
            await ws.send(head_query(sub))
            before = []
            try:
                while True:
                    before.append((await asyncio.wait_for(ws.recv(), 5))[0])
            except websockets.exceptions.ConnectionClosed as e:
                return ((e.rcvd.code, e.rcvd.reason) if e.rcvd is not None else None), before
            except asyncio.TimeoutError:
                return 'not closed', before

        # alice's account gets a key and she signs in under it; bob signs in
        # twice
        first = PrivateKey()
        AuthSig(a).set_key('alice', first)
        a.wait(new_block())
        alice_token = transact.login('alice', keys=[first])
        bob_given_up = transact.login('bob')
        bob_kept = transact.login('bob')

        async with connect() as ws_moved, connect() as ws_given_up, \
                   connect() as ws_good, connect() as ws_asked:
            # While each token is a session, a query on its socket is answered
            for ws, token in ((ws_asked, alice_token), (ws_given_up, bob_given_up),
                              (ws_good, bob_kept)):
                await ws.send(request(token=token))
                await answered(ws, 1)
            # One more of alice's, which says who it is and asks nothing yet
            await ws_moved.send(request(token=alice_token))

            # alice's owner key gives her account another active key, and bob
            # gives one of his two tokens up
            second = PrivateKey()
            await asyncio.to_thread(
                a.push_action, 'alice', 'auth-sig', 'setActive',
                {'active': {'key': second.spki_der(), 'seq': 0, 'verifier': None}}, keys=[first])
            with a.post('/logout', 'transact',
                        headers={'Authorization': 'Bearer ' + bob_given_up}) as reply:
                reply.raise_for_status()
            a.wait(new_block())
            self.assertIsNone(whoami(alice_token))
            self.assertIsNone(whoami(bob_given_up))
            self.assertEqual(whoami(bob_kept), 'bob')

            # A query on a socket whose token has ended: the socket is
            # closed and told why, and no answer is given first
            ended, before = await asked(ws_moved, 2)
            self.assertEqual(ended, INVALID_TOKEN)
            self.assertNotIn(RESULT, before)
            # The socket whose token was given up held a filter (its
            # query's): it was closed when the token was given up, and is
            # not asked first
            self.assertEqual(await closing(ws_given_up), (INVALID_TOKEN, []))
            # A query on the socket whose token is still a session is answered
            await answered(ws_good, 2)
            # ... and so is alice's, once she has signed in again under her
            # new key, on a socket of its own
            async with connect() as ws_again:
                await ws_again.send(request(token=transact.login('alice', keys=[second])))
                await answered(ws_again, 1)

    @testutil.psinode_test
    async def test_subscribe_on_a_socket_whose_token_has_ended_closes_it(self, cluster):
        # A socket that holds a token reads as that token's account, and a
        # sign-in can end while its socket is open: here the account's keys
        # change (gofractally/psibase#2817). The kept token is LOOKED AT
        # AGAIN before a message that brings no token and asks a
        # `subscribe` is applied, as it is before one that asks a query.
        # Where it is no session any more the socket is closed, 4401
        # "invalid_token", and nothing of the message is applied: nothing
        # is said on the socket first, so no `subscribed`, and no filter was
        # made in the name of an account whose sign-in is over.
        #
        # An `unsubscribe` ALONE asks to be sent less. It is applied with no
        # look, and the socket stays open.
        #
        # Fails if the kept token is looked at again only where a message
        # asks a query (the subscribe is applied: `subscribed` comes and the
        # socket stays open, reading as alice), or if it is looked at for a
        # message that only unsubscribes (that socket is closed instead).
        #
        # alice's sockets hold NO filter when her keys change: one that
        # holds a filter is closed then and sends no next message
        # (gofractally/psibase#3381, the cases below).
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter = account_to_number(EMITTER)
        def connect():
            return websockets.unix_connect(a.socketpath, url)
        def whoami(token):
            with a.get('/common/whoami', 'explorer',
                       headers={'Authorization': 'Bearer ' + token}) as reply:
                reply.raise_for_status()
                return reply.json()['account']
        async def ended(ws, message):
            # How the socket ended after this message, and the kinds of the
            # messages that came first
            await ws.send(message)
            before = []
            try:
                while True:
                    before.append((await asyncio.wait_for(ws.recv(), 5))[0])
            except websockets.exceptions.ConnectionClosed as e:
                return ((e.rcvd.code, e.rcvd.reason) if e.rcvd is not None else None), before
            except asyncio.TimeoutError:
                return 'not closed', before

        # alice's account gets a key and she signs in under it
        first = PrivateKey()
        AuthSig(a).set_key('alice', first)
        a.wait(new_block())
        alice_token = transact.login('alice', keys=[first])
        more = request(subscribe=filters([{'service': SERVICE}]))

        async with connect() as ws_more, connect() as ws_both, \
                   connect() as ws_less, connect() as ws_good:
            # Three sockets of alice's, which say who they are and ask
            # nothing yet, and one of bob's, subscribed to the emitter
            for ws in (ws_more, ws_both, ws_less):
                await ws.send(request(token=alice_token))
            less, good = Listener(ws_less), Listener(ws_good)
            await good.sign_in(transact.login('bob'))
            await good.subscribe([{'service': EMITTER}])

            # alice's owner key gives her account another active key
            await asyncio.to_thread(
                a.push_action, 'alice', 'auth-sig', 'setActive',
                {'active': {'key': PrivateKey().spki_der(), 'seq': 0, 'verifier': None}},
                keys=[first])
            a.wait(new_block())
            self.assertIsNone(whoami(alice_token))

            # A subscribe without a token, on a socket whose token has
            # ended: closed and told why, and nothing is said first
            self.assertEqual(await ended(ws_more, more), (INVALID_TOKEN, []))
            # The same where the message unsubscribes as well: it asks a
            # subscribe, so the token is looked at
            self.assertEqual(
                await ended(ws_both, request(unsubscribe=[emitter],
                                             subscribe=filters([{'service': SERVICE}]))),
                (INVALID_TOKEN, []))

            # An unsubscribe alone gets no look: the socket stays open (a
            # block later, by an event that reaches bob's socket, nothing
            # was said on it and it was not closed)
            await ws_less.send(request(unsubscribe=[emitter]))
            await asyncio.to_thread(transact.push_action, 'bob', EMITTER, 'priv',
                                    {'bit': 0, 'audience': ['alice', 'bob'], 'text': 'not wanted'})
            self.assertEqual([t[0] for t in await good.texts(1)], ['not wanted'])
            await less.quiet(1)

            # A subscribe on the socket whose token is still a session is applied
            await good.subscribe([{'service': SERVICE}])
            # ... and the socket that was let unsubscribe is closed when it
            # asks for more
            self.assertEqual(await ended(ws_less, more), (INVALID_TOKEN, []))

    @testutil.psinode_test
    async def test_token_message_the_node_does_not_take_closes_with_invalid_token(self, cluster):
        # A `token` message that carries a value the node does not take as a
        # session, and no query, closes the socket (it is not read as nobody
        # instead). The close says which close it is, by the same code and
        # word as the close at a query on a socket whose token has ended:
        # 4401, "invalid_token". Nothing else is said on the socket first:
        # no `subscribed` for a subscription asked in the same message.
        #
        # (Where such a message carries a QUERY the socket is not closed:
        # the query is answered 401. The next case holds that.)
        #
        # Before this: the socket was closed as any socket is (1000, no
        # reason), which a client could not tell from a close for any other
        # cause.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter = account_to_number(EMITTER)
        def connect():
            return websockets.unix_connect(a.socketpath, url)
        async def sent(message):
            # How a new socket ended after this one message, and the kinds
            # of the messages that came first
            async with connect() as ws:
                await ws.send(message)
                before = []
                try:
                    while True:
                        before.append((await asyncio.wait_for(ws.recv(), 5))[0])
                except websockets.exceptions.ConnectionClosed as e:
                    return ((e.rcvd.code, e.rcvd.reason) if e.rcvd is not None else None), before
                except asyncio.TimeoutError:
                    return 'not closed', before

        # A token of alice's that has ended: her key was replaced after it
        # was made
        first = PrivateKey()
        AuthSig(a).set_key('alice', first)
        a.wait(new_block())
        ended = transact.login('alice', keys=[first])
        a.push_action('alice', 'auth-sig', 'setActive',
                      {'active': {'key': PrivateKey().spki_der(), 'seq': 0, 'verifier': None}},
                      keys=[first])
        a.wait(new_block())

        subscribe = filters([{'service': EMITTER}])
        # A value that is no token at all, and the token that has ended
        for token in ('not-a-token', ended):
            self.assertEqual(await sent(request(token=token)), (INVALID_TOKEN, []))
            # With a subscription asked in the same message: nothing is said of it
            self.assertEqual(await sent(request(token=token, subscribe=subscribe)),
                             (INVALID_TOKEN, []))

        # A token the node takes: the socket stays, and is told `subscribed`
        async with connect() as ws:
            listener = Listener(ws)
            await listener.sign_in(transact.login('bob'))
            await listener.subscribe([{'service': EMITTER}])
        # An empty token signs the socket out. It is no refusal
        async with connect() as ws:
            await ws.send(request(token=''))
            await Listener(ws).subscribe([{'service': EMITTER}])

    @testutil.psinode_test
    async def test_query_with_a_token_the_node_does_not_take_is_answered_401(self, cluster):
        # One socket serves every app of a page: each app's own token is
        # sent before that app's query. A message whose `token` the node
        # does not take is REFUSED WHOLE, and where it carries a QUERY the
        # socket is not closed for it: the query is answered in the
        # ordinary answer frame, under its own number, read at the head,
        # with status 401 and the body `invalid_token`. Nothing of the
        # message is applied. The socket keeps whom it was signed in as
        # and what it was subscribed to (an `unsubscribe` in the message is
        # not done), and no subscription is made for the query. So one
        # app's ended token does not take the other apps' feed with it.
        #
        # The values not taken here: text that is no token, an account's
        # token its holder gave up, and a guest's token that has expired.
        #
        # Before this: such a message closed the socket (4401).
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter = account_to_number(EMITTER)
        def connect():
            return websockets.unix_connect(a.socketpath, url)
        def push(method, data):
            return asyncio.to_thread(transact.push_action, 'bob', EMITTER, method, data)
        async def result(ws):
            # The next message, a packed QueryResult: (sub, block, status, body)
            message = await asyncio.wait_for(ws.recv(), 15)
            kind, fixed, sub, block, status, at = struct.unpack_from('<BIIIHI', message, 0)
            self.assertEqual((kind, fixed, at), (RESULT, 14, 14))
            return sub, block, status, bytes(message[5 + at:])
        async def events(ws):
            # The next message, a packed EventsOfBlock: (sub, [text]). (Its
            # fixed part is 16 bytes: the block's time is its last member.)
            message = await asyncio.wait_for(ws.recv(), 15)
            kind, fixed, _, sub, at = struct.unpack_from('<BIIII', message, 0)
            self.assertEqual((kind, fixed, at), (EVENTS, 16, 16))
            return sub, [data.decode() for _, _, data in parse(message)[2]]
        async def head():
            # The block an answer is read at now: what a query that is
            # answered says, on a socket of its own
            async with connect() as ws:
                await ws.send(request(
                    query=Query(1, emitter, target='/common/tapos/head', method='GET')))
                _, block, status, _ = await result(ws)
                self.assertEqual(status, 200)
                return block
        async def refused(ws, token):
            # One message: this token, an unsubscribe of the emitter, and a
            # query under the number 7. It is answered under 7, with the
            # block any answer has, 401 and `invalid_token`
            low = await head()
            await ws.send(request(
                token=token, unsubscribe=[emitter],
                query=Query(7, emitter, target='/common/tapos/head', method='GET')))
            sub, block, status, body = await result(ws)
            self.assertEqual((sub, status, body), (7, 401, b'invalid_token'))
            self.assertTrue(0 < low <= block <= await head(), block)
        async def answered(ws, sub):
            # A query WITHOUT a token on this socket, of the emitter and
            # for the chain's head: the next frame is its answer, 200,
            # under its number. From the next block on the socket is sent
            # the emitter's events under that number, those that whoever
            # the query was read as may be sent
            await ws.send(request(
                query=Query(sub, emitter, target='/common/tapos/head', method='GET')))
            got, _, status, _ = await result(ws)
            self.assertEqual((got, status), (sub, 200))

        alice_token = transact.login('alice')
        given_up = transact.login('bob')
        with a.post('/logout', 'transact',
                    headers={'Authorization': 'Bearer ' + given_up}) as reply:
            reply.raise_for_status()
        expired_guests = guests_token(alice_token, token_key(a), 'g1', seconds=-600)
        not_taken = ('not-a-token', given_up, expired_guests)

        # ON A SOCKET THAT IS SIGNED IN AND SUBSCRIBED: alice's, to the
        # emitter's events
        async with connect() as ws:
            alice = Listener(ws)
            await alice.sign_in(alice_token)
            await alice.subscribe([{'service': EMITTER}])
            for n, token in enumerate(not_taken):
                await refused(ws, token)
                # ONE frame, and the socket is open and as it was. The next
                # thing on it is an event for alice alone, under the
                # subscription the socket had (number 0): the unsubscribe
                # was not done, the socket is alice's still, and nothing
                # comes under the query's number
                text = 'still told %d' % n
                await push('priv', {'bit': 0, 'audience': ['alice'], 'text': text})
                self.assertEqual(await events(ws), (0, [text]))
            # A query WITHOUT a token is read as alice, as before: what
            # the emitter emits for alice alone comes under the query's
            # number. (And under that number alone, no longer under 0: a
            # query of a service takes the place of the socket's earlier
            # filter for it. XEvents.cpp, the filter of a query.)
            await answered(ws, 8)
            await push('priv', {'bit': 0, 'audience': ['alice'], 'text': 'alice alone'})
            self.assertEqual(await events(ws), (8, ['alice alone']))

        # AS THE FIRST MESSAGE OF A CONNECTION, which is nobody's yet
        for n, token in enumerate(not_taken):
            async with connect() as ws:
                await refused(ws, token)
                # No subscription was made for the query: a public event of
                # the emitter brings this socket nothing, and the next
                # thing on it is the answer to its next query
                await push('pub', {'bit': 0, 'text': 'public %d' % n})
                await answered(ws, 8)
                # which is read as nobody: what the emitter emits for bob
                # alone and for alice alone brings the socket nothing, and
                # what it emits for everybody after them comes, under the
                # query's number, so the silence is not a dead socket's
                await push('priv', {'bit': 0, 'audience': ['bob'], 'text': 'bob alone %d' % n})
                await push('priv', {'bit': 0, 'audience': ['alice'], 'text': 'alice alone %d' % n})
                await push('pub', {'bit': 0, 'text': 'for all %d' % n})
                self.assertEqual(await events(ws), (8, ['for all %d' % n]))

    @testutil.psinode_test
    async def test_a_guests_token_the_node_does_not_take_closes_its_socket_like_an_accounts(
            self, cluster):
        # A guest's token names no account. Where the node does not take
        # one, its socket is told as an account's is: a `token` message
        # with a guest's token that has expired, or that another key than
        # this node's signed, closes the socket with 4401 "invalid_token",
        # and nothing is said first. And a socket signed in with a guest's
        # token that was a session and no longer is, is closed in the same
        # way when the token is given up (gofractally/psibase#3381).
        #
        # The guest's tokens are written here, under the node's own key, in
        # the form r-transact writes them (the first step holds that the
        # node takes one). The token that ENDS while its socket is open is
        # given up by its holder (`POST /logout`). An expiry while the
        # socket is open is played for an account's token
        # (test_expired_token_ends_its_socket_at_the_next_delivery).
        #
        # It fails where a guest's token is taken without being looked at
        # at the `token` message, and where giving a guest's token up
        # leaves its socket open.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter = account_to_number(EMITTER)
        def connect():
            return websockets.unix_connect(a.socketpath, url)
        def head_query(sub):
            return request(query=Query(sub, emitter, target='/common/tapos/head', method='GET'))
        async def answered(ws, sub):
            # The query is answered: a packed QueryResult under its number, 200
            await ws.send(head_query(sub))
            message = await asyncio.wait_for(ws.recv(), 15)
            kind, fixed, got, _, status, _ = struct.unpack_from('<BIIIHI', message, 0)
            self.assertEqual((kind, fixed, got, status), (RESULT, 14, sub, 200))
        async def ended(ws, message):
            # How the socket ended after this message, and the kinds of the
            # messages that came first
            await ws.send(message)
            before = []
            try:
                while True:
                    before.append((await asyncio.wait_for(ws.recv(), 5))[0])
            except websockets.exceptions.ConnectionClosed as e:
                return ((e.rcvd.code, e.rcvd.reason) if e.rcvd is not None else None), before
            except asyncio.TimeoutError:
                return 'not closed', before

        key = token_key(a)
        real = transact.login('bob')
        good = guests_token(real, key, 'g1')
        given_up = guests_token(real, key, 'g2')
        expired = guests_token(real, key, 'g3', seconds=-600)
        another_keys = guests_token(real, bytes(len(key)), 'g4')
        subscribe = filters([{'service': EMITTER}])

        async with connect() as ws_good, connect() as ws_given_up:
            # While a guest's token is a session its socket is served
            for ws, token in ((ws_good, good), (ws_given_up, given_up)):
                await ws.send(request(token=token))
                await answered(ws, 1)

            # A `token` message with a guest's token the node does not take:
            # closed and told why, alone and with a subscription asked in
            # the same message, of which nothing is said
            for token in (expired, another_keys):
                async with connect() as ws:
                    self.assertEqual(await ended(ws, request(token=token)), (INVALID_TOKEN, []))
                async with connect() as ws:
                    self.assertEqual(
                        await ended(ws, request(token=token, subscribe=subscribe)),
                        (INVALID_TOKEN, []))

            # The guest gives one token up. Its socket is closed and told
            # why: it is not asked first, and nothing is said on it before
            with a.post('/logout', 'transact',
                        headers={'Authorization': 'Bearer ' + given_up}) as reply:
                reply.raise_for_status()
            self.assertEqual(await closing(ws_given_up), (INVALID_TOKEN, []))
            # The other guest's token is what it was
            await answered(ws_good, 2)

    # A SOCKET'S SIGN-IN ENDS WHEN ITS TOKEN ENDS (gofractally/psibase#3381).
    # A socket that holds a filter was sent that filter's events for as
    # long as it stayed open, whatever became of the token it was made
    # under: only its own next subscribe or query had the token looked at.
    # The node now closes it, 4401 "invalid_token", when the token it is
    # held to ends: given up from elsewhere, the account's keys replaced,
    # or expired. Each of the four cases below ends a token in one way and
    # then has bob's account emit an event for alice and bob: the socket
    # whose token ended is closed and was sent nothing first, and bob's
    # socket, and a socket of alice's whose token has not ended, are sent
    # the event.
    def sign_in_enders(self, t):
        '''What the four cases do with, on the node of `socket_owners`.'''
        transact = Transact(t.a)
        def socket():
            return open_socket(t.a, t.url, {})
        def log_out(token):
            # From elsewhere: a request of its own, not the socket's
            with t.a.post('/logout', 'transact', headers=t.bearer(token)) as reply:
                reply.raise_for_status()
        async def tell(text):
            await asyncio.to_thread(transact.push_action, 'bob', EMITTER, 'priv',
                                    {'bit': 0, 'audience': ['alice', 'bob'], 'text': text})
        async def told(listener):
            return [text for text, _, _ in await listener.texts(1)]
        return types.SimpleNamespace(transact=transact, socket=socket, log_out=log_out,
                                     tell=tell, told=told)

    @testutil.psinode_test
    async def test_log_out_elsewhere_closes_the_tokens_sockets_and_no_event_follows(self, cluster):
        # alice is signed in twice (two tokens). Two sockets are held to
        # the first token: one subscribed, one whose filter a query made.
        # A third is held to her second token. The first token is given up
        # by a request of its own (`POST /logout`), as another tab or
        # another device does it.
        #
        # Fails where giving a token up leaves a socket held to it open
        # (it is sent the event: 'not closed', and one message came), and
        # where it closes more than that token's sockets (her other
        # socket, or bob's, is sent nothing: that read runs out of time).
        t = self.socket_owners(cluster)
        e = self.sign_in_enders(t)
        f = self.feed_readers(t)
        second = e.transact.login('alice')
        self.assertNotEqual(second, t.alice)
        async with e.socket() as ws_alice, e.socket() as ws_asked, \
                   e.socket() as ws_second, e.socket() as ws_bob:
            await t.listen(ws_alice, t.alice)
            await f.ask(ws_asked, 7, EMITTER, token=t.alice)
            other = await t.listen(ws_second, second)
            bob = await t.listen(ws_bob, t.bob)

            e.log_out(t.alice)
            await e.tell('after')
            self.assertEqual(await e.told(bob), ['after'])
            self.assertEqual(await closing(ws_alice), (INVALID_TOKEN, []))
            self.assertEqual(await closing(ws_asked), (INVALID_TOKEN, []))
            self.assertEqual(await e.told(other), ['after'])

    @testutil.psinode_test
    async def test_replaced_key_closes_the_accounts_sockets_and_no_event_follows(self, cluster):
        # alice's account has a key and she signs in under it. Two sockets
        # are held to that token: one subscribed, one whose filter a query
        # made. Her owner key gives the account another active key: the
        # number her sign-ins are held to moves, and every token made
        # under the old one ends (gofractally/psibase#2817). She signs in
        # again under the new key, on a socket of its own.
        #
        # Fails where the sockets bound before the key was replaced stay
        # open ('not closed', and the event came), and where the socket
        # bound AFTER it is closed with them (it is held to the number as
        # it is now: its read of the event fails on a closed socket).
        t = self.socket_owners(cluster)
        e = self.sign_in_enders(t)
        f = self.feed_readers(t)
        a = t.a
        first, second = PrivateKey(), PrivateKey()
        AuthSig(a).set_key('alice', first)
        a.wait(new_block())
        token = e.transact.login('alice', keys=[first])
        async with e.socket() as ws_alice, e.socket() as ws_asked, e.socket() as ws_bob, \
                   e.socket() as ws_again:
            await t.listen(ws_alice, token)
            await f.ask(ws_asked, 7, EMITTER, token=token)
            bob = await t.listen(ws_bob, t.bob)

            await asyncio.to_thread(
                a.push_action, 'alice', 'auth-sig', 'setActive',
                {'active': {'key': second.spki_der(), 'seq': 0, 'verifier': None}}, keys=[first])
            a.wait(new_block())
            again = await t.listen(ws_again, e.transact.login('alice', keys=[second]))

            await e.tell('after')
            self.assertEqual(await e.told(bob), ['after'])
            self.assertEqual(await closing(ws_alice), (INVALID_TOKEN, []))
            self.assertEqual(await closing(ws_asked), (INVALID_TOKEN, []))
            self.assertEqual(await e.told(again), ['after'])

    @testutil.psinode_test
    async def test_a_close_speaks_of_the_token_the_socket_was_last_given(self, cluster):
        # A socket is held to ONE token: the one of its first `token`
        # message, then of each later one the node took. A client renews
        # its token on the living connection by sending the new one alone
        # (the same account: nothing is dropped). From then on the socket
        # is held to the renewed token, and a close with 4401 speaks of
        # that one. A token the node refuses leaves the socket's own in
        # place (here one that has expired, with a query: answered 401).
        #
        # So: the FIRST token is given up, and the socket stays open and is
        # sent what is for alice. Then the RENEWED token is given up, and
        # the socket is closed.
        #
        # Fails where the socket is held to the token it was first given
        # (it is closed when that one is given up: the read of 'kept'
        # fails on a closed socket), and where it is held to none after
        # the renewal ('not closed', and the event came).
        t = self.socket_owners(cluster)
        e = self.sign_in_enders(t)
        emitter = account_to_number(EMITTER)
        renewed = e.transact.login('alice')
        self.assertNotEqual(renewed, t.alice)
        stale = token_like(renewed, token_key(t.a), exp=int(time.time()) - 600, jti='stale')
        async with e.socket() as ws, e.socket() as ws_bob:
            alice = await t.listen(ws, t.alice)
            bob = await t.listen(ws_bob, t.bob)
            await alice.sign_in(renewed)
            await ws.send(request(token=stale, query=Query(
                9, emitter, target='/common/tapos/head', method='GET')))
            # (a node may first say `subscribed` again, for the renewed token)
            message = await asyncio.wait_for(ws.recv(), 15)
            while message[0] == SUBSCRIBED:
                message = await asyncio.wait_for(ws.recv(), 15)
            kind, _, sub, _, status, _ = struct.unpack_from('<BIIIHI', message, 0)
            self.assertEqual((kind, sub, status), (RESULT, 9, 401))

            e.log_out(t.alice)
            await e.tell('kept')
            self.assertEqual(await e.told(bob), ['kept'])
            self.assertEqual(await e.told(alice), ['kept'])

            e.log_out(renewed)
            await e.tell('after')
            self.assertEqual(await e.told(bob), ['after'])
            self.assertEqual(await closing(ws), (INVALID_TOKEN, []))

    @testutil.psinode_test
    async def test_expired_token_ends_its_socket_at_the_next_delivery(self, cluster):
        # A token says when it expires, so the node knows the bound when
        # the socket is bound and needs no look to hold it: the socket is
        # closed when the node next has something to send it, past the
        # bound. Nothing closes it on a timer: past the bound and with
        # nothing to be sent, it is open still.
        #
        # The token is one of alice's, written here under the node's own
        # key with a few seconds to live (the node gives none out that
        # short); the case waits those seconds out, by the clock.
        #
        # Fails where a socket whose token has expired is sent the event
        # ('not closed', and one message came), where it is closed before
        # anything is to be sent (the quiet second fails on a closed
        # socket), and where expiry closes a socket whose token has time
        # left (that read runs out of time).
        t = self.socket_owners(cluster)
        e = self.sign_in_enders(t)
        expires = int(time.time()) + 6
        short = token_like(t.alice, token_key(t.a), exp=expires, jti='short')
        async with e.socket() as ws_short, e.socket() as ws_long, e.socket() as ws_bob:
            brief = await t.listen(ws_short, short)
            # (it was a session when the socket was bound)
            self.assertLess(time.time(), expires)
            lasting = await t.listen(ws_long, t.alice)
            bob = await t.listen(ws_bob, t.bob)

            await asyncio.sleep(max(0, expires + 2 - time.time()))
            await brief.quiet(1)

            await e.tell('late')
            self.assertEqual(await e.told(bob), ['late'])
            self.assertEqual(await closing(ws_short), (INVALID_TOKEN, []))
            self.assertEqual(await e.told(lasting), ['late'])

    # WHAT A SOCKET KEEPS WHERE WHO IT IS CHANGES (gofractally/psibase#2817,
    # gofractally/psibase#3381). A FILTER LIVES ONLY AS LONG AS THE SOCKET
    # IS THE ACCOUNT THAT MADE IT. A filter reads as the account the socket
    # was when the filter was made. The moment a message makes the socket
    # stop being that account (it brings the empty token, a token of
    # another account, or a guest's), every filter made as that account is
    # dropped, WHATEVER ELSE THE MESSAGE CARRIES: a query, a subscribe, an
    # unsubscribe, an empty one too. What the message itself asks is then
    # read as whom its token said.
    #
    # Before, only a token that came ALONE dropped anything. One message
    # with the empty token and an empty `unsubscribe` left a socket that
    # read as the old account and was held to no token at all: nothing
    # that ends a sign-in could close it.
    #
    # What goes on:
    # - a token of the SAME account (a renewed one) drops nothing;
    # - what a socket asked as nobody stays where it becomes an account.
    #   That is the road of the feed of a page of many apps: it opens as
    #   nobody or as a guest and asks for the event of every block, and
    #   then sends each app's query WITH the person's token for that app,
    #   in one message. The tokens are of one account.
    # - a token that comes ALONE (no `query`, no `subscribe`, no
    #   `unsubscribe`) and makes the socket somebody else drops everything
    #   the socket had, as it did: a page's own events send the new token
    #   so and then ask again.
    # The cases after this share what follows.
    def feed_readers(self, t):
        '''What the two cases ask and read with, on the node of `socket_owners`. Every
        socket they look at is also sent the node's own event of every block, in
        the name of `transact`: by it a case knows that a block is over, and
        so that what the socket was not sent of that block was not for it.'''
        emitter, transact = account_to_number(EMITTER), account_to_number('transact')
        every_block = dict(mask=1 << 55, kinds=UI)
        async def ask(ws, sub, service, token=None):
            # ONE message: a query under `sub`, and with it the token where
            # one is given. It is answered 200; the block it was read at is
            # returned. (Asked of `transact`, it subscribes to the event of
            # every block alone. What the socket is subscribed to already
            # may come before the answer.)
            only = every_block if service == 'transact' else {}
            await ws.send(request(token=token, query=Query(
                sub, account_to_number(service), target='/common/tapos/head', method='GET',
                **only)))
            while True:
                message = await asyncio.wait_for(ws.recv(), 15)
                if message[0] == RESULT:
                    break
            _, fixed, got, block, status, at = struct.unpack_from('<BIIIHI', message, 0)
            self.assertEqual((fixed, got, status, at), (14, sub, 200, 14))
            return block
        async def emitted(witness):
            # The three events of `emit`, and the block of the last: as a
            # socket of alice's that listens to the emitter all along was
            # sent them
            await t.emit()
            got = []
            while 'for all' not in [text for text, _, _ in got]:
                got += await witness.texts(1)
            self.assertEqual([text for text, _, _ in got], ['for alice', 'for all'])
            return got[-1][2]
        async def told(ws, last):
            # What the socket is sent of the emitter, by the number it comes
            # under, up to the socket's first block event of a block AFTER
            # `last`, and the number that one comes under:
            # ({number: [text]}, number). The three events are in blocks up
            # to `last`, so whatever of them is this socket's has come.
            texts = {}
            while True:
                message = await asyncio.wait_for(ws.recv(), 15)
                if message[0] != EVENTS:
                    # (a socket whose filters change is told again from
                    # which block what it has under the number 0 holds)
                    self.assertIn(message[0], (SUBSCRIBED, GAP))
                    continue
                _, _, block, sub = struct.unpack_from('<BIII', message, 0)
                for service, _, data in parse(message)[2]:
                    if service == emitter:
                        texts.setdefault(sub, []).append(data.decode())
                    elif service == transact and block > last:
                        return texts, sub
        return types.SimpleNamespace(
            ask=ask, emitted=emitted, told=told,
            every_block=Filter(transact, every_block['mask'], every_block['kinds']))

    @testutil.psinode_test
    async def test_token_alone_that_changes_who_the_socket_is_drops_its_filters(self, cluster):
        # A socket of alice's is sent the emitter's events under the number
        # 17, hers among them. Then it says ANOTHER token and nothing else in
        # that message: an empty one (nobody), or bob's. From there nothing
        # more comes under 17, and nothing of the emitter at all: not what
        # is for alice alone, and not what is public either. The socket
        # stays open, and what it asks next is read as whom the token said.
        #
        # (Between the token and the three events the socket asks for the
        # event of every block again, under 18. It is answered, so the token
        # message before it has been applied by then; and it is of another
        # service, so it replaces nothing of the emitter's.)
        #
        # Fails if a token that comes alone leaves the socket's filters as
        # they were: 'for alice' and 'for all' still come under 17.
        t = self.socket_owners(cluster)
        f = self.feed_readers(t)
        async with open_socket(t.a, t.url, {}) as ws_witness:
            witness = await t.listen(ws_witness, t.alice)
            for token, then_sent in (('', ['for all']), (t.bob, ['for bob', 'for all'])):
                async with open_socket(t.a, t.url, {}) as ws:
                    await f.ask(ws, 16, 'transact', token=t.alice)
                    await f.ask(ws, 17, EMITTER)
                    last = await f.emitted(witness)
                    self.assertEqual(await f.told(ws, last),
                                     ({17: ['for alice', 'for all']}, 16))

                    await ws.send(request(token=token))
                    await f.ask(ws, 18, 'transact')
                    last = await f.emitted(witness)
                    self.assertEqual(await f.told(ws, last), ({}, 18))

                    # What the page does next: its query again, under a new
                    # number, read as whom the token said
                    await f.ask(ws, 19, EMITTER)
                    last = await f.emitted(witness)
                    self.assertEqual(await f.told(ws, last), ({19: then_sent}, 18))

    @testutil.psinode_test
    async def test_token_of_another_account_drops_the_filters_of_the_last_whatever_comes_with_it(
            self, cluster):
        # WHAT STAYS, AND WHAT GOES, WHERE A TOKEN COMES WITH SOMETHING.
        #
        # The road of the feed of a page of many apps: the socket opens as
        # nobody and asks for the event of every block, under the number 0;
        # then each app's query comes with the person's token for that app,
        # in one message. Here the query, of the emitter under 18, comes
        # with a token of bob's: the event of every block, asked as nobody,
        # goes on coming under 0, and the emitter's events come under 18 as
        # bob. Then a subscribe of one more service with ANOTHER token of
        # bob's (a second sign-in): the same account, and nothing is
        # dropped.
        #
        # Then alice's token WITH an unsubscribe of that service: the socket
        # is bob no more, and what it made as bob is dropped, the emitter's
        # filter under 18 too, which the message does not name. What it
        # asked as nobody, the event of every block, goes on.
        #
        # On a second socket, a token that comes ALONE and leaves the
        # socket who it was: the token the socket has, said again, and
        # another token of the same account. What the socket was sent under
        # 17 it is sent still. Then bob's token WITH a query of another
        # service: the socket is alice no more, and nothing more comes
        # under 17.
        #
        # Fails if a token of another account that comes with an
        # unsubscribe, or with a query, leaves what the socket made as the
        # account it was (the emitter's events still come, under 18 at the
        # third step and under 17 at the last: this is what the node did);
        # if what the socket asked as nobody is dropped where it becomes an
        # account, or where the account changes (no more block events: the
        # read of them runs out of time); and if a token of the same account
        # drops anything, with a subscribe or alone (nothing more comes
        # under 18, or under 17).
        t = self.socket_owners(cluster)
        f = self.feed_readers(t)
        bob_again, alice_again = Transact(t.a).login('bob'), Transact(t.a).login('alice')
        self.assertNotEqual(bob_again, t.bob)
        self.assertNotEqual(alice_again, t.alice)
        async with open_socket(t.a, t.url, {}) as ws_witness:
            witness = await t.listen(ws_witness, t.alice)

            async with open_socket(t.a, t.url, {}) as ws:
                await ws.send(request(subscribe=[f.every_block]))
                kind, _, _ = parse(await asyncio.wait_for(ws.recv(), 10))
                self.assertEqual(kind, SUBSCRIBED)
                await f.ask(ws, 18, EMITTER, token=t.bob)
                last = await f.emitted(witness)
                self.assertEqual(await f.told(ws, last), ({18: ['for bob', 'for all']}, 0))

                # (answered `subscribed`: the message has been applied)
                await ws.send(request(token=bob_again, subscribe=filters([{'service': SERVICE}])))
                while (await asyncio.wait_for(ws.recv(), 15))[0] != SUBSCRIBED:
                    pass
                last = await f.emitted(witness)
                self.assertEqual(await f.told(ws, last), ({18: ['for bob', 'for all']}, 0))

                # alice's token WITH an unsubscribe of the service just
                # subscribed to (answered `subscribed`, as every change of
                # what is under 0 is)
                await ws.send(request(token=t.alice, unsubscribe=[account_to_number(SERVICE)]))
                while (await asyncio.wait_for(ws.recv(), 15))[0] != SUBSCRIBED:
                    pass
                last = await f.emitted(witness)
                self.assertEqual(await f.told(ws, last), ({}, 0))

            async with open_socket(t.a, t.url, {}) as ws:
                await f.ask(ws, 17, EMITTER, token=t.alice)
                await ws.send(request(token=t.alice))
                await ws.send(request(token=alice_again))
                # (answered, so the two messages before it have been applied)
                await f.ask(ws, 18, 'transact')
                last = await f.emitted(witness)
                self.assertEqual(await f.told(ws, last), ({17: ['for alice', 'for all']}, 18))

                # bob's token WITH a query, of the event of every block
                # under another number
                await f.ask(ws, 20, 'transact', token=t.bob)
                last = await f.emitted(witness)
                self.assertEqual(await f.told(ws, last), ({}, 20))

    # A SOCKET THAT STOPS BEING AN ACCOUNT KEEPS NOTHING IT MADE AS THAT
    # ACCOUNT (gofractally/psibase#3381). The person the issue is about is
    # the holder of a sign-in that is over, who only listens. Such a holder
    # had one message to stay for ever: while the token is a session still,
    # send the empty token (or a token of one's own) WITH an `unsubscribe`
    # that names nothing. The node took the socket for somebody else, kept
    # every filter it had (the message was not a token alone), and held the
    # socket to no token of the old account: giving that token up, replacing
    # the account's key or the token's expiry closed nothing, and what was
    # for the old account alone went on being sent. Three cases share what
    # follows.
    def account_leavers(self, t, e):
        '''What the cases do with, on the node of `socket_owners` and with `sign_in_enders`.'''
        a = t.a
        first, second = PrivateKey(), PrivateKey()
        def signed_in_under_a_key():
            # alice's account has a key, and she signs in under it
            AuthSig(a).set_key('alice', first)
            a.wait(new_block())
            return e.transact.login('alice', keys=[first])
        async def replace_key():
            # Her owner key gives the account another active key: every
            # sign-in made under the number before ends
            await asyncio.to_thread(
                a.push_action, 'alice', 'auth-sig', 'setActive',
                {'active': {'key': second.spki_der(), 'seq': 0, 'verifier': None}}, keys=[first])
            a.wait(new_block())
        async def applied(ws, sub):
            # A query of another service than the emitter, for an event that
            # service does not have. It is answered, so the message before
            # it has been applied; and the filter it makes is sent nothing.
            await ws.send(request(query=Query(
                sub, account_to_number('transact'), target='/common/tapos/head', method='GET',
                mask=1 << 40, kinds=UI)))
            while True:
                message = await asyncio.wait_for(ws.recv(), 15)
                if message[0] == RESULT:
                    break
            _, _, got, _, status, _ = struct.unpack_from('<BIIIHI', message, 0)
            self.assertEqual((got, status), (sub, 200))
        async def events_since(ws, seconds=5):
            # Whether the socket is open still, and the frames of events it
            # was sent (one `EVENTS` each)
            ended, kinds = await closing(ws, seconds)
            return ended, [kind for kind in kinds if kind == EVENTS]
        return types.SimpleNamespace(signed_in_under_a_key=signed_in_under_a_key,
                                     replace_key=replace_key, applied=applied,
                                     events_since=events_since)

    @testutil.psinode_test
    async def test_a_socket_made_nobody_keeps_no_filter_of_the_account_it_was(self, cluster):
        # A socket of alice's listens to the emitter. It sends the empty
        # token WITH an unsubscribe that names nothing. Then alice's key is
        # replaced (every sign-in of hers made before ends), and bob's
        # account emits an event for alice and bob.
        #
        # The socket is nobody from that message on: it stays open, and it
        # is sent nothing of what is for alice.
        #
        # Fails where the socket keeps the filter it made as alice: the
        # event comes (one frame of events, where none is expected). This
        # is what the node did.
        t = self.socket_owners(cluster)
        e = self.sign_in_enders(t)
        k = self.account_leavers(t, e)
        token = k.signed_in_under_a_key()
        async with e.socket() as ws, e.socket() as ws_bob:
            await t.listen(ws, token)
            bob = await t.listen(ws_bob, t.bob)

            await ws.send(request(token='', unsubscribe=[]))
            await k.applied(ws, 9)
            await k.replace_key()
            await e.tell('after')
            self.assertEqual(await e.told(bob), ['after'])
            self.assertEqual(await k.events_since(ws), ('not closed', []))

    @testutil.psinode_test
    async def test_a_socket_made_another_account_keeps_no_filter_of_the_account_it_was(
            self, cluster):
        # The same with a token of ANOTHER account in place of the empty
        # one (bob's: the holder's own second account, or anybody's whose
        # token the holder has). Before, the socket was then held to that
        # token alone, which its holder renews, and went on reading as
        # alice.
        #
        # The socket is bob from that message on and has asked nothing as
        # bob: it stays open and is sent nothing, neither what is for alice
        # nor what is for bob.
        #
        # Fails where the socket keeps the filter it made as alice: the
        # event comes. This is what the node did.
        t = self.socket_owners(cluster)
        e = self.sign_in_enders(t)
        k = self.account_leavers(t, e)
        token = k.signed_in_under_a_key()
        async with e.socket() as ws, e.socket() as ws_bob:
            await t.listen(ws, token)
            bob = await t.listen(ws_bob, t.bob)

            await ws.send(request(token=t.bob, unsubscribe=[]))
            await k.applied(ws, 9)
            await k.replace_key()
            await e.tell('after')
            self.assertEqual(await e.told(bob), ['after'])
            self.assertEqual(await k.events_since(ws), ('not closed', []))

    @testutil.psinode_test
    async def test_a_guest_made_nobody_keeps_no_filter_on_a_node_that_answers_the_identified(
            self, cluster):
        # On a node that answers only whom it can bill, nobody is told
        # nothing and a guest is told of the chain's blocks. A guest's
        # socket listens to them. It sends the empty token WITH an
        # unsubscribe that names nothing: it is nobody from there on, and
        # is told of no more blocks.
        #
        # (No answer is owed to that message. Whatever was on its way to
        # the socket when the node applied it has come two seconds later;
        # the four seconds after those are the ones looked at.)
        #
        # Fails where the socket keeps the filter it made as the guest: the
        # blocks' events go on coming, to nobody, on a node that tells
        # nobody nothing. This is what the node did.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        guest = guest_session(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        with a.put('/identity_gate', service='x-http', json={'required': True}) as reply:
            reply.raise_for_status()
        async def kinds_for(ws, seconds):
            # The kinds of the messages that come in the next `seconds`
            until, kinds = time.monotonic() + seconds, []
            while True:
                left = until - time.monotonic()
                if left <= 0:
                    return kinds
                try:
                    kinds.append((await asyncio.wait_for(ws.recv(), left))[0])
                except asyncio.TimeoutError:
                    return kinds
        async with open_socket(a, url, {}) as ws:
            await ws.send(request(token=guest))
            await ws.send(request(subscribe=filters([{'service': 'transact'}])))
            kind, _, _ = parse(await asyncio.wait_for(ws.recv(), 10))
            self.assertEqual(kind, SUBSCRIBED)
            # (it is told of a block)
            self.assertEqual((await asyncio.wait_for(ws.recv(), 10))[0], EVENTS)

            await ws.send(request(token='', unsubscribe=[]))
            await kinds_for(ws, 2)
            self.assertEqual(await kinds_for(ws, 4), [])

    @testutil.psinode_test
    async def test_limits(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')

        a.push_action('transact', 'transact', 'setMaxUiEvents', {'count': 10})
        a.wait(new_block())
        a.wait(new_block())
        async with websockets.unix_connect(a.socketpath, url) as ws:
            listener = Listener(ws)
            await listener.subscribe([{'service': EMITTER}])
            # Fits
            await asyncio.to_thread(transact.push_action, 'alice', EMITTER, 'many', {'count': 10, 'size': 10})
            self.assertEqual(len(await listener.texts(10)), 10)
            # Does not, in any block
            with self.assertRaises(Exception):
                await asyncio.to_thread(transact.push_action, 'alice', EMITTER, 'many', {'count': 11, 'size': 10})
            # The largest arguments an event may carry, and one byte more
            await asyncio.to_thread(transact.push_action, 'alice', EMITTER, 'many', {'count': 1, 'size': 2048})
            self.assertEqual(len((await listener.texts(1))[0][0]), 2048)
            with self.assertRaises(Exception):
                await asyncio.to_thread(transact.push_action, 'alice', EMITTER, 'many', {'count': 1, 'size': 2049})
            # History events have their own limit, which cannot be set
            # so low that the system's own (a block's start, a
            # transaction's `applied`, what it consumed) no longer fit:
            # then nothing could raise it again
            with self.assertRaises(Exception):
                a.push_action('transact', 'transact', 'setMaxHistoryEvents', {'count': 8})
            a.push_action('transact', 'transact', 'setMaxHistoryEvents', {'count': 64})
            a.wait(new_block())
            a.wait(new_block())
            await asyncio.to_thread(transact.push_action, 'alice', EMITTER, 'hist',
                                    {'bit': 0, 'audience': [], 'text': 'one'})
            # The node refuses limits it cannot index
            with self.assertRaises(Exception):
                a.push_action('transact', 'transact', 'setMaxUiEvents', {'count': 2000000})

    @testutil.psinode_test
    async def test_block_without_room(self, cluster):
        # A block has room for so many events of each kind (maxUiEvents,
        # maxHistoryEvents). A transaction that comes to a block which the
        # transactions before it have filled is not failed: the producer
        # puts it off, and it is applied in a later block, before whatever
        # was pushed after it; whoever pushed it is answered then
        # (gofractally/psibase#2423). Only a transaction that has more
        # events than an empty block has room for is refused.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        alice_token = transact.login('alice')
        url = websocket_url(a, '/subscribe', service='x-events')
        no_room = "Transaction deferred: the block has no room for the transaction's events"
        too_many = 'transaction exceeds the events a block may emit'
        def deferred():
            with a.log() as f:
                return f.read().count(no_room)
        def transaction(actions):
            return Transaction(a.get_tapos(),
                               actions=[Action('alice', EMITTER, method, data) for method, data in actions],
                               claims=[])
        async def crowd(listener, count, each, action, most):
            # `count` transactions of `each` events, sent 50 ms apart: as
            # good as at once for a block, and in a known order. `most`:
            # how many of them a block has room for.
            trxs = [transaction([action('%d.%d' % (i, j)) for j in range(each)]) for i in range(count)]
            before = deferred()
            pushes = []
            for trx in trxs:
                pushes.append(asyncio.ensure_future(asyncio.to_thread(transact.push_transaction, trx)))
                await asyncio.sleep(0.05)
            # Every one of them was applied: nobody was refused
            for trace in await asyncio.gather(*pushes):
                self.assertIsNone(trace['error'])
            got = await listener.texts(count * each)
            # In the order pushed, the events of each in the order emitted
            self.assertEqual([t[0] for t in got],
                             ['%d.%d' % (i, j) for i in range(count) for j in range(each)])
            blocks = [t[2] for t in got]
            self.assertEqual(blocks, sorted(blocks))
            for i in range(count):
                # A transaction is in one block
                self.assertEqual(len(set(blocks[i * each:(i + 1) * each])), 1)
            # No block took more than it has room for, so they did not all
            # fit the block they came to; what did not is in the blocks
            # that follow, and the producer says it put them off
            for block in set(blocks):
                self.assertLessEqual(blocks.count(block), most * each)
            self.assertGreaterEqual(len(set(blocks)), -(-count // most))
            self.assertGreater(deferred(), before)
            self.assertTrue(await listener.quiet(2))
        async def refused(actions):
            with self.assertRaises(TransactionError) as failure:
                await asyncio.to_thread(transact.push_transaction, transaction(actions))
            self.assertIn(too_many, str(failure.exception))

        a.push_action('transact', 'transact', 'setMaxUiEvents', {'count': 10})
        a.push_action('transact', 'transact', 'setMaxHistoryEvents', {'count': 64})
        a.wait(new_block())
        a.wait(new_block())
        async with websockets.unix_connect(a.socketpath, url) as ws:
            listener = Listener(ws)
            await listener.sign_in(alice_token)
            await listener.subscribe([{'service': EMITTER}])
            # UI events: 6 transactions of 4, a block has room for 10
            pub = lambda text: ('pub', {'bit': 0, 'text': text})
            await crowd(listener, 6, 4, pub, 2)
            # One that is over the limit by itself fits no block: refused
            await refused([pub('never %d' % j) for j in range(11)])
            # and one that is exactly at the limit is taken
            await asyncio.to_thread(transact.push_transaction, transaction([pub('all %d' % j) for j in range(10)]))
            self.assertEqual(len({t[2] for t in await listener.texts(10)}), 1)

            # History events, the same. A block has room for 64, and the
            # system emits some of its own with every block and every
            # transaction: 3 transactions of 20 fit, 4 cannot
            hist = lambda text: ('hist', {'bit': 0, 'audience': ['alice'], 'text': text})
            await crowd(listener, 7, 20, hist, 3)
            await refused([hist('never %d' % j) for j in range(65)])
            await asyncio.to_thread(transact.push_transaction, transaction([hist('last')]))
            self.assertEqual([t[0] for t in await listener.texts(1)], ['last'])

if __name__ == '__main__':
    testutil.main()
