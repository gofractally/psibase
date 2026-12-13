#!/usr/bin/python

import testutil
import unittest
import os
import re
import socket
import ssl
import struct
import time
from threading import Thread

VARIABLE = 'PSIBASE_ADMIN_ENROLL_PASSWORD'
PASSWORD = 'correct horse battery staple'

# A node serves nothing over plain HTTP on a port (rust/node/psinode/VAULT.md,
# section 8): the listener of the reset storm is https, with the development
# CA's certificate for psibase.localhost (PSIBASE_CA names the CA's
# directory; ~/.psibase-dev-ca if it is not set). The test is of the
# listener's sockets, not of TLS: nothing checks the certificate.
DEV_CA = os.environ.get('PSIBASE_CA') or os.path.expanduser('~/.psibase-dev-ca')
TLS = ['--tls-cert', os.path.join(DEV_CA, 'psibase.localhost.pem'),
       '--tls-key', os.path.join(DEV_CA, 'psibase.localhost.key')]

def free_port():
    with socket.socket() as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]

class TestDisconnect(unittest.TestCase):
    @testutil.psinode_test
    def test_reset_connections(self, cluster):
        # Clients that go away at once, with a reset: some before the node
        # has taken the connection, some after sending a request whose
        # reply they never read. The system then no longer says who the
        # peer of such a socket is, and the node, which asked, ended with
        # an uncaught exception (gofractally/psibase#2440).
        if not all(os.path.exists(path) for path in TLS[1::2]):
            self.skipTest('no development certificate for psibase.localhost in ' + DEV_CA)
        port = free_port()
        (a,) = cluster.complete('a', env={VARIABLE: PASSWORD}, listen=['https://127.0.0.1:%d' % port], extra_args=TLS)
        # (sent in the clear to the https listener: bytes the node has to
        # read before the peer is gone, which is all the storm needs)
        request = b'GET /native/admin/status HTTP/1.1\r\nHost: localhost\r\n\r\n'
        def storm(count, send):
            for _ in range(count):
                try:
                    with socket.socket() as s:
                        # Closing sends a reset
                        s.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack('ii', 1, 0))
                        s.connect(('127.0.0.1', port))
                        if send:
                            s.sendall(request)
                except OSError:
                    pass
        threads = [Thread(target=storm, args=(1500, i % 2 == 1)) for i in range(16)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        time.sleep(1)
        self.assertIsNone(a.child.poll(), 'the node ended')
        # And it still answers, on the same listener
        context = ssl.create_default_context()
        context.check_hostname = False
        context.verify_mode = ssl.CERT_NONE
        with socket.create_connection(('127.0.0.1', port), 10) as raw:
            with context.wrap_socket(raw, server_hostname='psibase.localhost') as s:
                s.sendall(b'GET /native/admin/status HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n')
                self.assertTrue(s.recv(64).startswith(b'HTTP/1.1 '))

    @testutil.psinode_test
    def test_slow_reader(self, cluster):
        # A reply that takes longer to send than the idle time, to a client
        # that reads all the while, arrives whole. The idle timer used to
        # run over the whole of a reply and cut it off
        # (gofractally/psibase#2440).
        (a,) = cluster.complete('a')
        timeout = a.get('/config', service='x-admin').json()['http_timeout']
        if isinstance(timeout, str):
            timeout = int(timeout)
        self.assertEqual(timeout, 4000000)
        # Something large the node serves before there is a chain
        page = a.get('/', service='x-admin').text
        sizes = {}
        for asset in re.findall(r'/assets/[^"\']+\.js', page):
            reply = a.get(asset, service='x-admin', headers={'Accept-Encoding': 'identity'})
            sizes[asset] = int(reply.headers['Content-Length'])
        path = max(sizes, key=sizes.get)
        size = sizes[path]
        self.assertGreater(size, 1000000)

        def fetch(pause):
            with socket.socket(socket.AF_UNIX) as s:
                s.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
                s.connect(a.socketpath)
                s.sendall(('GET %s HTTP/1.1\r\nHost: x-admin.%s\r\nAccept-Encoding: identity\r\n\r\n'
                           % (path, a.hostname)).encode())
                started = time.monotonic()
                received = b''
                while b'\r\n\r\n' not in received:
                    part = s.recv(4096)
                    if not part:
                        return (0, 0, time.monotonic() - started)
                    received += part
                head, _, body = received.partition(b'\r\n\r\n')
                length = int(re.search(rb'(?i)content-length: *(\d+)', head).group(1))
                got = len(body)
                while got < length:
                    time.sleep(pause)
                    part = s.recv(16384)
                    if not part:
                        break
                    got += len(part)
                return (got, length, time.monotonic() - started)

        # Read so that the reply takes about one and a half idle times
        pause = 1.5 * (timeout / 1000000) / (size / 16384)
        got, length, seconds = fetch(pause)
        self.assertGreater(seconds, timeout / 1000000)
        self.assertEqual(got, length)

        # A client that takes nothing for the idle time is still dropped
        with socket.socket(socket.AF_UNIX) as s:
            s.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
            s.connect(a.socketpath)
            s.sendall(('GET %s HTTP/1.1\r\nHost: x-admin.%s\r\nAccept-Encoding: identity\r\n\r\n'
                       % (path, a.hostname)).encode())
            time.sleep(timeout / 1000000 + 2)
            got = 0
            s.settimeout(10)
            while True:
                part = s.recv(65536)
                if not part:
                    break
                got += len(part)
            self.assertLess(got, size)

if __name__ == '__main__':
    testutil.main()
