#!/usr/bin/python

from predicates import *
import testutil
import unittest
import os
import socket
import time
from psibase import *
from threading import Thread, Semaphore
from requests import ConnectionError
from http.server import *
import urllib3
import websockets

# These tests read the code psinode exits with: an error of a sanitizer
# is to be a signal, which no test takes for an exit code it expects.
# (It was set when a case here expected the node to end with code 1.)
ENV = {'ASAN_OPTIONS': 'abort_on_error=1'}

expected = "Lorem ipsum dolor sit amet"

def websocket_url(node, path='/', service=None):
    url = urllib3.util.parse_url(node.url)
    if service is not None:
        host = service + '.' + url.host
    else:
        host = url.host
    return urllib3.util.Url('ws', url.auth, host, url.port, path).url

async def echo(connection):
    try:
        async for msg in connection:
            await connection.send(msg)
    except websockets.exceptions.ConnectionClosedError:
        pass

class TestShutdown(unittest.TestCase):
    @testutil.psinode_test
    def test_incoming_request(self, cluster):
        (a,) = cluster.complete('a', env=ENV)
        a.boot(packages=['Minimal', 'Explorer'])
        a.install(packages=['KeepSocket'], sources=[testutil.test_packages()])
        a.wait(new_block())

        def long_query(api):
            try:
                api.get('/', service='s-keepsock')
            except ConnectionError:
                pass

        t = Thread(target=long_query, args=(a.new_api(),))
        t.start()
        self.do_shutdown(a)
        t.join()

    @testutil.psinode_test
    def test_proxy_request(self, cluster):
        (a,) = cluster.complete('a', env=ENV)
        a.boot(packages=['Minimal', 'Explorer'])
        a.install_local(['XProxy'])

        sem = Semaphore(0)
        class RequestHandler(BaseHTTPRequestHandler):
            def do_GET(self):
                sem.acquire()
                try:
                    body = expected.encode('utf-8')
                    self.send_response(200)
                    self.send_header('Content-Type', 'text/plain')
                    self.send_header('Content-Length', str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                except BrokenPipeError:
                    pass

        server = HTTPServer(('', 0), RequestHandler)
        t = Thread(target=server.serve_forever)
        t.start()
        try:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.server_address[1]}) as reply:
                reply.raise_for_status()

            def long_query(api):
                try:
                    api.get('/', service='x-proxy')
                except ConnectionError:
                    pass

            t2 = Thread(target=long_query, args=(a.new_api(),))
            t2.start()
            time.sleep(0.5)
            self.do_shutdown(a)
            t2.join()
        finally:
            sem.release()
            server.shutdown()
            t.join()
            server.server_close()

    @testutil.psinode_test
    async def test_proxy_websocket(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1), env=ENV)
        a.boot(packages=['Minimal', 'Explorer'])
        a.install_local(['XProxy'])

        async with websockets.serve(echo, host='127.0.0.1', port=0) as server:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.sockets[0].getsockname()[1]}) as reply:
                reply.raise_for_status()

            url = websocket_url(a, '/', service='x-proxy')
            try:
                async with websockets.unix_connect(a.socketpath, url, compression=None) as websocket:
                    # Send a round-trip message, to make sure that the connection
                    # is fully established
                    await websocket.send(expected)
                    self.assertEqual(await websocket.recv(), expected)

                    self.do_shutdown(a)
            except websockets.exceptions.ConnectionClosedError:
                # the connection is closed abnormally when the node exits
                pass

    @testutil.psinode_test
    def test_incoming_p2p(self, cluster):
        (a, b) = cluster.disconnected(*testutil.generate_names(2), env=ENV)
        a.boot(packages=['Minimal', 'Explorer'])
        b.connect(a)
        b.wait(new_block(), timeout=20)
        self.do_shutdown(a)

    @testutil.psinode_test
    def test_outgoing_p2p(self, cluster):
        (a, b) = cluster.disconnected(*testutil.generate_names(2), env=ENV)
        a.boot(packages=['Minimal', 'Explorer'])
        a.connect(b)
        b.wait(new_block(), timeout=20)
        self.do_shutdown(a)

    def do_shutdown(self, node):
        with node.post('/shutdown', service='x-admin', json={"force":False}):
            pass
        code = node.child.wait(timeout=20)
        self.assertEqual(code, 0)

class TestBlockCannotStart(TestShutdown):
    '''
    The five connections of TestShutdown, open while the node cannot start
    a block.

    The transact service is replaced with code whose startBlock fails. The
    node finishes the block that holds the change and can start none after
    it. It logs that and tries again at each block time: it stays up, its
    head does not move, it still answers its administrator, and when it is
    asked to stop it ends with code 0 as any node does. Its status says so
    while it lasts (doc/consensus/state-deltas.md, section 1, rule 6):
    blockStartFailure, null on a node that starts its blocks, holds the
    error, when the first attempt failed and how many have.

    (This class was TestExceptionExit. Until the node took an error of the
    start of a block that way, the exception left the handler of the block
    timer and the process ended with code 1, which is what the class
    expected.)
    '''
    # Seconds from the push to a head that is final: the block that holds
    # the change is made at its time, a second at most after the push
    SETTLE = 3
    # Seconds over which the head must then not move, and the node not end
    QUIET = 3

    def status(self, node):
        # Answered by the node itself, once its admin service has let the
        # request through: the transact service is not asked
        with node.get('/native/admin/rs/status', service='x-admin') as reply:
            reply.raise_for_status()
            return reply.json()

    def head(self, node):
        return self.status(node)['head']['blockNum']

    def start_failure(self, node):
        status = self.status(node)
        self.assertIn('blockStartFailure', status)
        return status['blockStartFailure']

    def do_shutdown(self, node):
        self.assertIsNone(self.start_failure(node), 'the node starts its blocks')
        pushed = time.time()
        # Break the chain: replace transact with code that cannot process a
        # transaction. Code is checked when it is stored and must export
        # start: (i64) -> () and called: (i64, i64, i64, i32, i32) -> ()
        # (doc/consensus/host-api.json), so this is the
        # smallest thing that is admitted and still fails whenever the node
        # calls it: both functions are a single `unreachable`.
        broken = (bytes.fromhex('0061736d01000000')
                  + bytes.fromhex('010d0260017e0060057e7e7e7f7f00')  # the two function types
                  + bytes.fromhex('0303020001')                # two functions
                  + bytes.fromhex('07120205') + b'start' + bytes.fromhex('000006') + b'called' + bytes.fromhex('0001')
                  + bytes.fromhex('0a09020300000b0300000b'))   # each body: unreachable
        # Not waited for. The node answers this push when it has taken the
        # transaction, before it applies it. A push that waits for its block
        # is answered by a callback that runs the transact service, and
        # after this transaction that fails: such a push is never answered.
        packed = node.pack_signed_transaction(Transaction(node.get_tapos(), actions=[
            Action('transact', 'setcode', 'setcode', {"service":"transact","vmType":0, "vmVersion":0, "code": broken.hex().upper()})],
            claims=[]), [])
        with node.post('/push_transaction?wait_for=none', service='transact',
                       headers={'Content-Type': 'application/octet-stream'}, data=packed) as accepted:
            accepted.raise_for_status()

        time.sleep(self.SETTLE)
        stopped = self.head(node)
        # The status has the failure: the error, when the first attempt
        # failed (seconds since 1970, by the clock of this machine) and
        # how many attempts have failed
        first = self.start_failure(node)
        self.assertIsNotNone(first, 'the status does not say that no block starts')
        self.assertEqual(sorted(first), ['attempts', 'error', 'since'])
        self.assertIsInstance(first['error'], str)
        self.assertNotEqual(first['error'], '')
        self.assertGreaterEqual(first['attempts'], 1)
        self.assertGreaterEqual(first['since'], int(pushed) - 1)
        self.assertLessEqual(first['since'], int(time.time()) + 1)
        last = first
        deadline = time.monotonic() + self.QUIET
        while time.monotonic() < deadline:
            time.sleep(0.5)
            self.assertIsNone(node.child.poll(), 'the node ended')
            self.assertEqual(self.head(node), stopped, 'the node made a block')
            failure = self.start_failure(node)
            self.assertIsNotNone(failure, 'the status no longer says that no block starts')
            self.assertEqual(failure['since'], first['since'])
            self.assertGreaterEqual(failure['attempts'], last['attempts'])
            last = failure
        # an attempt at each block time: the count grew while the head stood
        self.assertGreater(last['attempts'], first['attempts'])
        # It still answers its administrator
        with node.get('/native/admin/status', service='x-admin') as reply:
            self.assertEqual(reply.status_code, 200)
        # and ends when it is asked to, with each of the connections open
        super().do_shutdown(node)

STATUS_REQUEST = b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.psibase.localhost\r\n\r\n'

class TestIdleConnection(unittest.TestCase):
    '''
    A connection that is open and has no request to answer does not hold up
    the exit (gofractally/psibase#2280). The node's HTTP server used to run
    until the idle timer of every such connection had fired: http-timeout,
    which is 4 s in these tests.
    '''
    # Half of http-timeout: an exit that waited for the idle timer is over it
    LIMIT = 2

    def connect(self, node):
        s = socket.socket(socket.AF_UNIX)
        s.settimeout(10)
        s.connect(node.socketpath)
        return s

    def stop(self, node):
        start = time.monotonic()
        with node.post('/shutdown', service='x-admin', json={"force":False}):
            pass
        code = node.child.wait(timeout=20)
        elapsed = time.monotonic() - start
        self.assertEqual(code, 0)
        return elapsed

    @testutil.psinode_test
    def test_keep_alive(self, cluster):
        '''a connection that has had a request answered and is kept open'''
        a = cluster.make_node()
        with self.connect(a) as s:
            s.sendall(STATUS_REQUEST)
            self.assertTrue(s.recv(65536).startswith(b'HTTP/1.1 200'))
            self.assertLess(self.stop(a), self.LIMIT)
            # and the node closed it
            self.assertEqual(s.recv(65536), b'')

    @testutil.psinode_test
    def test_unused(self, cluster):
        '''a connection that has never sent anything'''
        a = cluster.make_node()
        with self.connect(a) as s:
            self.assertLess(self.stop(a), self.LIMIT)
            self.assertEqual(s.recv(65536), b'')

    @testutil.psinode_test
    def test_request_arriving(self, cluster):
        '''a request that has started to arrive when the node is told to stop is still answered'''
        a = cluster.make_node()
        with self.connect(a) as s:
            s.sendall(STATUS_REQUEST[:20])
            # The node has this part before it is told to stop
            time.sleep(0.5)
            with a.post('/shutdown', service='x-admin', json={"force":False}):
                pass
            time.sleep(0.5)
            self.assertIsNone(a.child.poll())
            start = time.monotonic()
            s.sendall(STATUS_REQUEST[20:])
            self.assertTrue(s.recv(65536).startswith(b'HTTP/1.1 200'))
            # Its reply was the last thing the connection owed
            self.assertEqual(a.child.wait(timeout=20), 0)
            self.assertLess(time.monotonic() - start, self.LIMIT)

if __name__ == '__main__':
    testutil.main()
