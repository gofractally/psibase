#!/usr/bin/python

# Live UI events (gofractally/psibase#2311): a service emits, the node
# delivers to the WebSockets that subscribed and may see the event.

import asyncio
import json
import socket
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
# The type of an event: its kind in the top 8 bits, one bit each, and which
# of the service's events it is in the low 56
UI, HISTORY = 1, 2
def split(type_):
    return type_ >> 56, type_ & ((1 << 56) - 1)
EMITTER = 'ui-emitter'

def websocket_url(node, path='/', service=None):
    url = urllib3.util.parse_url(node.url)
    host = service + '.' + url.host if service is not None else url.host
    return urllib3.util.Url('ws', url.auth, host, url.port, path).url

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
    0 subscribed [u8 4][u32 block]; 1 events [u32 12][u32 block][u32 sub]
    [u32 where the list is][list of bodies]; 2 reset [u8 4][u32 block];
    3 and 4 are read where they are expected.'''
    assert isinstance(message, bytes), message
    kind = message[0]
    events = []
    if kind == EVENTS:
        (fixed, block, sub, at) = struct.unpack_from('<IIII', message, 1)
        assert (fixed, at) == (12, 12)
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

class TestUiEvents(unittest.TestCase):
    @testutil.psinode_test
    async def test_ui_events(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())

        transact = Transact(a)
        alice_token = transact.login('alice')
        bob_token = transact.login('bob')
        url = websocket_url(a, '/subscribe', service='x-events')
        def connect(token=None):
            if not token:
                return websockets.unix_connect(a.socketpath, url)
            headers = {'Authorization': 'Bearer ' + token}
            # The argument is `additional_headers` in the websockets
            # package's newer client and `extra_headers` in its older one
            import inspect
            from websockets import connect as ws_connect
            name = ('additional_headers'
                    if 'additional_headers' in inspect.signature(ws_connect).parameters
                    else 'extra_headers')
            return websockets.unix_connect(a.socketpath, url, **{name: headers})
        def push(method, data, sender='alice'):
            return asyncio.to_thread(transact.push_action, sender, EMITTER, method, data)

        async with connect() as ws_anon, connect(alice_token) as ws_alice, \
                   connect(bob_token) as ws_bob, connect() as ws_other:
            anon, alice, bob, other = (Listener(w) for w in (ws_anon, ws_alice, ws_bob, ws_other))
            await anon.subscribe([{'service': EMITTER}])
            await alice.subscribe([{'service': EMITTER}])
            # Only the events of type bit 1
            await bob.subscribe([{'service': EMITTER, 'mask': 2}])
            # Another service's events
            await other.subscribe([{'service': 'tokens'}])
            # What the supervisor does: a socket opened with no credential
            # (a browser cannot send one), the token as the first message,
            # then a subscribe message as each app is queried
            ws_tok = await connect()
            tok = Listener(ws_tok)
            await tok.sign_in(alice_token)
            await tok.subscribe([{'service': 'tokens'}])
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
                await two.subscribe([{'service': 'tokens'}])
                await mixed()
                self.assertEqual([t[0] for t in await two.texts(2)], ['b', 'd'])
                # Naming a service again replaces what was asked of it
                a.wait(new_block())
                await two.subscribe([{'service': EMITTER, 'kinds': UI}])
                await mixed()
                self.assertEqual([t[0] for t in await two.texts(2)], ['a', 'c'])
                # Still subscribed to tokens: the node says from which block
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
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter, block_service = account_to_number(EMITTER), account_to_number('transact')
        stop = False
        async def pusher():
            n = 0
            while not stop:
                await asyncio.to_thread(transact.push_action, 'alice', EMITTER, 'pub',
                                        {'bit': 0, 'text': 'n%d' % n})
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
        # emitted some is being built cannot be given that block: it is
        # sent nothing of it and, when the block ends, ONE EventsReset(that
        # block). From the next block on it is sent everything, exactly.
        # History events are always written (the indexer reads them), so a
        # block with only those is whole and brings no reset.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter = account_to_number(EMITTER)
        async def push(method, data):
            await asyncio.to_thread(transact.push_action, 'alice', EMITTER, method, data)
        async def attempt(n, method, data):
            # Nobody is subscribed, and has not been for longer than the
            # moment for which events are still written after the last
            # subscriber has gone. A transaction emits; a socket
            # subscribes at once, most often in the same block.
            await asyncio.sleep(2.6)
            await push(method, data)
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
            # Nothing of the incomplete block, and at most one message: the reset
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
    async def test_subscriber_limit(self, cluster):
        # A node takes so many subscribed sockets (--max-websockets). One
        # more is closed, and told why; the ones that are subscribed go on,
        # and when one of them leaves there is room again.
        (a,) = cluster.complete(*testutil.generate_names(1), extra_args=['--max-websockets', '2'])
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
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
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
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
        stalled = await websockets.unix_connect(None, url, sock=sock, max_queue=1)
        await stalled.send(request(subscribe=filters([{'service': EMITTER}])))
        async with websockets.unix_connect(a.socketpath, url) as ws:
            # The one that reads asks for events of type bit 1 only: the
            # flood below (type bit 0) is not for it
            reader = Listener(ws)
            await reader.subscribe([{'service': EMITTER, 'mask': 2}])
            # (past the block they subscribed in)
            await asyncio.sleep(1.5)
            self.assertEqual(await asyncio.to_thread(shed), 0)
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
            self.assertEqual(await asyncio.to_thread(shed), 1)
            # It is told why, once it reads
            reason = None
            try:
                while True:
                    await asyncio.wait_for(stalled.recv(), 10)
            except websockets.exceptions.ConnectionClosed as e:
                reason = (e.rcvd.code, e.rcvd.reason) if e.rcvd is not None else None
            self.assertEqual(reason, (1008, 'too slow'))
            # The one that reads was sent none of that, had nothing
            # waiting, and goes on
            await asyncio.sleep(0.5)
            await push('pub', {'bit': 1, 'text': 'still here'})
            texts = []
            while 'still here' not in texts:
                kind, _, events = parse(await asyncio.wait_for(ws.recv(), 15))
                self.assertIn(kind, (EVENTS, RESET))
                texts += [e[2].decode() for e in events]
            await push('pub', {'bit': 1, 'text': 'and here'})
            self.assertEqual([t[0] for t in await reader.texts(1)], ['and here'])
            self.assertEqual(await asyncio.to_thread(shed), 1)

    @testutil.psinode_test
    async def test_subscriber_limit_room_again(self, cluster):
        # What is counted against --max-websockets is the sockets that are
        # subscribed NOW: when one ends, however it ends, the next one is
        # admitted. Twenty rounds at a limit of one, each ending the
        # subscribed socket another way (the peer vanishes without a close
        # frame; a clean close; an unsubscribe), subscribed by a query (it
        # is then sent nothing until an event comes) or plainly, with a
        # socket over the limit in every round: neither count may drift.
        (a,) = cluster.complete(*testutil.generate_names(1), extra_args=['--max-websockets', '1'])
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter = account_to_number(EMITTER)
        def gauges():
            # (subscribed, answer-only): what the node counts now
            with a.get('/native/admin/perf', service='x-admin') as reply:
                reply.raise_for_status()
                events = reply.json()['events']
                return events['subscribers'], events['answerOnly']
        def metrics():
            # The same numbers in the OpenMetrics output
            found = {}
            with a.get('/native/admin/metrics', service='x-admin') as reply:
                reply.raise_for_status()
                for line in reply.text.splitlines():
                    for name in ('psinode_events_subscribers', 'psinode_events_answer_only_sockets'):
                        if line.startswith(name + ' '):
                            found[name] = int(line.split()[1])
            return found['psinode_events_subscribers'], found['psinode_events_answer_only_sockets']
        async def counted(want):
            # The counts are what they should be within a bounded time (a
            # socket that was cut is noticed by the node a moment later)
            end = asyncio.get_running_loop().time() + 10
            while True:
                got = await asyncio.to_thread(gauges)
                if got == want:
                    return
                self.assertLess(asyncio.get_running_loop().time(), end, (got, want))
                await asyncio.sleep(0.1)
        async def subscribe(ws, by_query, sub):
            if by_query:
                await ws.send(request(query=Query(sub, emitter, target='/common/tapos/head',
                                                  method='GET')))
                message = await asyncio.wait_for(ws.recv(), 10)
                kind, fixed, got, at, status, _ = struct.unpack_from('<BIIIHI', message, 0)
                # Answered, whether or not there is room for it
                self.assertEqual((kind, got, status), (RESULT, sub, 200))
            else:
                await ws.send(request(subscribe=filters([{'service': EMITTER}])))
        async def closed(ws):
            # How the node closed it: sent nothing more, then (code, reason)
            try:
                while True:
                    message = await asyncio.wait_for(ws.recv(), 15)
                    self.fail('a socket over the limit was sent %r' % (message[:1],))
            except websockets.exceptions.ConnectionClosed as e:
                self.assertIsNotNone(e.rcvd)
                return e.rcvd.code, e.rcvd.reason
        sub = 0
        for n in range(20):
            by_query = n % 2 == 0
            sub += 1
            # There is room: within a bounded time of the last one ending
            holder = await websockets.unix_connect(a.socketpath, url)
            await subscribe(holder, by_query, sub)
            if not by_query:
                kind, _, _ = parse(await asyncio.wait_for(holder.recv(), 10))
                self.assertEqual(kind, SUBSCRIBED)
            await counted((1, 0))
            # At the limit: one more is not subscribed and not counted as
            # a subscriber; it is closed, 1013, a moment later
            async with websockets.unix_connect(a.socketpath, url) as extra:
                sub += 1
                await subscribe(extra, n % 4 < 2, sub)
                await counted((1, 1))
                self.assertEqual(await closed(extra), (1013, 'too many subscribers'))
            await counted((1, 0))
            how = n % 3
            if how == 0:
                # The peer vanishes: no close frame, the connection is cut
                holder.transport.abort()
            elif how == 1:
                await holder.close()
            else:
                # Unsubscribes and stays connected
                await holder.send(request(unsubscribe=[emitter]))
            await counted((0, 0))
        self.assertEqual(await asyncio.to_thread(metrics), (0, 0))

    @testutil.psinode_test
    async def test_over_the_limit_answers_only(self, cluster):
        # A socket whose subscription is one too many is not subscribed,
        # but a page's first view comes over it: its queries are answered.
        # The node closes it, 1013 "too many subscribers", when it has
        # asked nothing for 2 s, and in any case 10 s after its
        # subscription was refused.
        (a,) = cluster.complete(*testutil.generate_names(1), extra_args=['--max-websockets', '1'])
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
        a.install(sources=[testutil.test_packages()], packages=['UiEmitter'])
        a.install_local(['XEvents'])
        a.wait(new_block())
        transact = Transact(a)
        url = websocket_url(a, '/subscribe', service='x-events')
        emitter = account_to_number(EMITTER)
        now = lambda: asyncio.get_running_loop().time()
        async def query(ws, sub):
            await ws.send(request(query=Query(sub, emitter, target='/common/tapos/head',
                                              method='GET')))
        async def read(ws, results):
            # Everything it is sent until the node closes it: (code, reason)
            try:
                while True:
                    message = await asyncio.wait_for(ws.recv(), 20)
                    # Never told it is subscribed, never sent an event
                    self.assertEqual(message[0], RESULT)
                    kind, fixed, got, at, status, _ = struct.unpack_from('<BIIIHI', message, 0)
                    self.assertEqual(status, 200)
                    results.append(got)
            except websockets.exceptions.ConnectionClosed as e:
                self.assertIsNotNone(e.rcvd)
                return e.rcvd.code, e.rcvd.reason, now()
        async with websockets.unix_connect(a.socketpath, url) as one:
            first = Listener(one)
            await first.subscribe([{'service': EMITTER}])
            # As a page does: a subscription alone, then a query per app
            async with websockets.unix_connect(a.socketpath, url) as two:
                await two.send(request(subscribe=filters([{'service': EMITTER}])))
                results = []
                reading = asyncio.ensure_future(read(two, results))
                await asyncio.sleep(0.3)
                await query(two, 11)
                await asyncio.sleep(0.3)
                await query(two, 12)
                last = now()
                # Events go by meanwhile: none of them is for it
                await asyncio.to_thread(transact.push_action, 'alice', EMITTER, 'pub',
                                        {'bit': 0, 'text': 'for the subscriber'})
                code, reason, at = await reading
                self.assertEqual((code, reason), (1013, 'too many subscribers'))
                self.assertEqual(results, [11, 12])
                # About 2 s after its last request
                self.assertGreater(at - last, 1.5)
                self.assertLess(at - last, 4.0)
            self.assertEqual([t[0] for t in await first.texts(1)], ['for the subscriber'])
            # One that keeps asking is closed all the same, at 10 s
            async with websockets.unix_connect(a.socketpath, url) as three:
                await three.send(request(subscribe=filters([{'service': EMITTER}])))
                start = now()
                results = []
                reading = asyncio.ensure_future(read(three, results))
                sub = 100
                while not reading.done():
                    sub += 1
                    try:
                        await query(three, sub)
                    except websockets.exceptions.ConnectionClosed:
                        break
                    await asyncio.sleep(0.5)
                code, reason, at = await reading
                self.assertEqual((code, reason), (1013, 'too many subscribers'))
                self.assertGreater(at - start, 9.0)
                self.assertLess(at - start, 13.0)
                self.assertGreater(len(results), 10)
                self.assertEqual(results, list(range(101, 101 + len(results))))
        # The subscriber has left: a new client subscribes as usual
        async with websockets.unix_connect(a.socketpath, url) as four:
            await Listener(four).subscribe([{'service': EMITTER}])

    @testutil.psinode_test
    async def test_block_in_parts(self, cluster):
        # A transaction's events are sent when the transaction has
        # succeeded. The block's own event is the last of its block, sent
        # when the block is finished: so a block can come in several
        # messages, in order, and its own event closes it.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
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
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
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
            self.assertIn('refBlockSuffix', json.loads(bytes(message[5 + at:])))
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
        for big in (Query(9, account_to_number(EMITTER), target='/proxy/tokens/graphql', method='GET'),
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
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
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

    @testutil.psinode_test
    async def test_limits(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TokenUsers'])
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

if __name__ == '__main__':
    testutil.main()
