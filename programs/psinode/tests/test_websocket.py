#!/usr/bin/python

import asyncio
import contextlib
import struct
import testutil
import unittest
import urllib3
import os
import threading
from services import XAdmin
import websockets

def websocket_url(node, path='/', service=None):
    url = urllib3.util.parse_url(node.url)
    if service is not None:
        host = service + '.' + url.host
    else:
        host = url.host
    return urllib3.util.Url('ws', url.auth, host, url.port, path).url

async def echo(connection):
    async for msg in connection:
        await connection.send(msg)

async def send_some(connection):
    for msg in ["lorem", "ipsum", "dolor", "sit", "amet"]:
        await connection.send(msg)

def decode(arg):
    if isinstance(arg, bytes):
        return arg.decode()
    else:
        return arg

class TestWebSocket(unittest.TestCase):
    @testutil.psinode_test
    async def test_echo(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))

        XAdmin(a).install(os.path.join(testutil.test_packages(), "WSEcho.psi"))
        url = websocket_url(a, '/echo', service='x-echo')

        async with websockets.unix_connect(a.socketpath, url) as websocket:
            for message in ['lorem', 'ipsum', 'dolor', 'sit', 'amet']:
                await websocket.send(message)
                self.assertEqual(decode(await websocket.recv()), message)

    @testutil.psinode_test
    async def test_close_frame_payload(self, cluster):
        # A service says what the frame that closes its socket carries: a
        # code of 4000 to 4999 and a reason of at most 123 bytes of UTF-8
        # (psibase/WebSocket.hpp, WebSocketFlags::close). The client is sent
        # what the socket had accepted, then the close frame with that code
        # and reason. A payload the node does not take is refused in words
        # of its own: the service's call fails with them, and the socket is
        # not closed by it.
        #
        # The socket of the test service's `/closing` answers each message
        # with the text "closing" and then gives the node a close payload: a
        # binary message itself, as it came; for a text message two in turn,
        # (4000, "first") and (4999, the text).
        #
        # Before this: the node took no close payload from a service, and a
        # service could close a socket with code 1000 and no reason only.
        (a,) = cluster.complete(*testutil.generate_names(1))

        XAdmin(a).install(os.path.join(testutil.test_packages(), "WSEcho.psi"))
        url = websocket_url(a, '/closing', service='x-echo')
        def connect():
            return websockets.unix_connect(a.socketpath, url)
        def payload(code, reason=b''):
            return struct.pack('>H', code) + reason
        async def ended(websocket):
            # What the socket is sent until it is closed, and how it is closed
            got = []
            try:
                while True:
                    got.append(decode(await asyncio.wait_for(websocket.recv(), 5)))
            except websockets.exceptions.ConnectionClosed as e:
                return got, ((e.rcvd.code, e.rcvd.reason) if e.rcvd is not None else None)
            except asyncio.TimeoutError:
                return got, 'not closed'

        # The code and the reason the service gave, after the message the
        # socket had accepted: both ends of the range, no reason, the
        # longest reason, a reason that is not ASCII
        for code, reason in ((4401, b'invalid_token'), (4000, b''), (4999, b'x' * 123),
                             (4321, 'gr\u00fc\u00dfe'.encode())):
            async with connect() as websocket:
                await websocket.send(payload(code, reason))
                self.assertEqual(await ended(websocket), (['closing'], (code, reason.decode())))

        # A second payload replaces the first
        async with connect() as websocket:
            await websocket.send('second')
            self.assertEqual(await ended(websocket), (['closing'], (4999, 'second')))

        # What the node does not take. Each is refused in its own words,
        # which the node's log has: the sentence of the first check the
        # payload fails, in the order length, code, reason, and no other.
        # The socket is not closed by it.
        #
        # ONE refused payload per socket, and nothing after it: the refusal
        # fails the service's handling of that message, and a socket whose
        # service failed on a message takes no further message. What a node
        # does with such a socket is not this case's matter, and the two
        # node programs do not do the same
        # (https://github.com/gofractally/psibase/issues/3392: the one
        # written in C++ leaves it open and reads nothing more from it,
        # the one written in Rust closes it at its next message). So that
        # the refused payload was not kept is shown by the socket staying
        # open, not by a payload that follows.
        no_code = "a close frame's payload starts with its 2-byte code"
        not_a_services = "a service's close code is 4000 to 4999"
        not_text = "a close frame's reason is at most 123 bytes of UTF-8"
        sentences = (no_code, not_a_services, not_text)
        def said():
            # How often the node's log has each of the three sentences
            with a.log() as f:
                log = f.read()
            return [log.count(words) for words in sentences]
        refused = [
            (b'', no_code),
            (b'\x11', no_code),
            (payload(3999), not_a_services),
            (payload(5000), not_a_services),
            # (the codes a protocol keeps for itself, the node's own among them)
            (payload(1000), not_a_services),
            (payload(1008, b'too slow'), not_a_services),
            (payload(4401, b'x' * 124), not_text),
            (payload(4401, b'\xff\xfe'), not_text),
            # Two rules broken at once: the earlier check is the one said.
            # A code that is not a service's with a reason that is too long,
            # and with one that is not UTF-8:
            (payload(999, b'x' * 124), not_a_services),
            (payload(999, b'\xff\xfe'), not_a_services),
            # one byte is too short whatever code it would begin (0x03
            # begins none of a service's; 0x11, above, begins 4401)
            (b'\x03', no_code),
        ]
        async def newly_said(before):
            # Which of the three sentences the log has gained since
            # `before`, once it has gained any (the node writes its log
            # after the client has its message)
            for _ in range(100):
                now = said()
                if now != before:
                    break
                await asyncio.sleep(0.1)
            return [more > was for was, more in zip(before, now)]
        async with contextlib.AsyncExitStack() as sockets:
            opened = []
            for bad, words in refused:
                before = said()
                websocket = await sockets.enter_async_context(connect())
                opened.append(websocket)
                await websocket.send(bad)
                # The message the socket had accepted reaches the client
                got = decode(await asyncio.wait_for(websocket.recv(), 5))
                self.assertEqual(got, 'closing', bad)
                # ... and the node says why it took no payload: this
                # payload's sentence, and neither of the other two
                self.assertEqual(await newly_said(before),
                                 [words == each for each in sentences], bad)
            # No socket was closed by its payload: every one is open still,
            # and was sent nothing more
            self.assertEqual(await asyncio.gather(*(ended(websocket) for websocket in opened)),
                             [([], 'not closed')] * len(refused))

    @testutil.psinode_test
    async def test_fast_recv(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))

        a.install_local(['XProxy'])

        async with websockets.serve(send_some, host='127.0.0.1', port=0) as server:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.sockets[0].getsockname()[1]}) as reply:
                reply.raise_for_status()

            url = websocket_url(a, '/', service='x-proxy')
            async with websockets.unix_connect(a.socketpath, url) as websocket:
                for message in ['lorem', 'ipsum', 'dolor', 'sit', 'amet']:
                    self.assertEqual(decode(await websocket.recv()), message)

    @testutil.psinode_test
    async def test_proxy(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))

        a.install_local(['XProxy'])
        XAdmin(a).install(os.path.join(testutil.test_packages(), "XSocketList.psi"))

        async with websockets.serve(echo, host='127.0.0.1', port=0) as server:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.sockets[0].getsockname()[1]}) as reply:
                reply.raise_for_status()

            url = websocket_url(a, '/', service='x-proxy')
            async with websockets.unix_connect(a.socketpath, url, compression=None) as websocket:
                for message in ['lorem', 'ipsum', 'dolor', 'sit', 'amet']:
                    await websocket.send(message)
                    self.assertEqual(decode(await websocket.recv()), message)

                # There should be one unix and one http websocket

                sockets = a.graphql(service='x-socklist', query='''
                query {
                    sockets {
                        edges {
                            node {
                                fd
                                info {
                                    ... on WebSocketInfo {
                                        endpoint
                                    }
                                }
                            }
                        }
                    }
                }
                ''')

            sockets = [edge['node']['info'].get('endpoint') for edge in sockets['sockets']['edges']]
            sockets = [socket for socket in sockets if socket is not None]
            expected = ['', "127.0.0.1:%d" % server.sockets[0].getsockname()[1]]
            self.assertCountEqual(sockets, expected)

    @testutil.psinode_test
    async def test_deflate(self, cluster):
        '''
        This checks that the permessage-deflate extension can be requested from
        the server. If the implementation does not support this extension, it
        should be ignored.
        '''
        (a,) = cluster.complete(*testutil.generate_names(1))

        a.install_local(['XProxy'])

        async with websockets.serve(echo, host='127.0.0.1', port=0) as server:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.sockets[0].getsockname()[1]}) as reply:
                reply.raise_for_status()

            url = websocket_url(a, '/', service='x-proxy')
            async with websockets.unix_connect(a.socketpath, url, compression='deflate') as websocket:
                for message in ['lorem', 'ipsum', 'dolor', 'sit', 'amet']:
                    await websocket.send(message)
                    self.assertEqual(decode(await websocket.recv()), message)

if __name__ == '__main__':
    testutil.main()
