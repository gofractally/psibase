#!/usr/bin/python

# The one case in which the harness sends a request a second time
# (psinode.py, API.request and API._idle_close): the node closed a
# kept-alive connection at its idle timeout as the request was sent. And
# the cases next to it, which are faults of a node and must stay failures.
#
# No node is started: the server here is a script of what each connection
# does with each request it reads.

import os
import socket
import tempfile
import threading
import time
import unittest

import requests

import psinode

TIMEOUT = 1   # the idle timeout the server announces, seconds


class ScriptedServer:
    '''A unix-socket HTTP server. `script[i]` is what connection i does with
    its requests, in order:
      'reply'        200, "Keep-Alive: timeout=1"
      'reply-quiet'  200, kept alive, no timeout announced
      'reply-close'  200 as 'reply', then the socket is closed
      'drop'         the request is read and the socket closed, no reply
    A connection with no script, or at the end of it, replies.'''
    def __init__(self, script):
        self.dir = tempfile.TemporaryDirectory()
        self.path = os.path.join(self.dir.name, 'socket')
        self.script = script
        self.requests = []   # (connection, method, target, body)
        self.listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.listener.bind(self.path)
        self.listener.listen(16)
        self.thread = threading.Thread(target=self.accept, daemon=True)
        self.thread.start()

    def accept(self):
        index = 0
        while True:
            try:
                conn, _ = self.listener.accept()
            except OSError:
                return
            actions = list(self.script[index]) if index < len(self.script) else []
            threading.Thread(target=self.serve, args=(conn, index, actions), daemon=True).start()
            index += 1

    def serve(self, conn, index, actions):
        data = b''
        try:
            while True:
                while b'\r\n\r\n' not in data:
                    chunk = conn.recv(65536)
                    if not chunk:
                        return
                    data += chunk
                head, _, rest = data.partition(b'\r\n\r\n')
                lines = head.split(b'\r\n')
                method, target = lines[0].split(b' ')[:2]
                length = 0
                for line in lines[1:]:
                    name, _, value = line.partition(b':')
                    if name.strip().lower() == b'content-length':
                        length = int(value)
                while len(rest) < length:
                    chunk = conn.recv(65536)
                    if not chunk:
                        return
                    rest += chunk
                body, data = rest[:length], rest[length:]
                self.requests.append((index, method.decode(), target.decode(), body))
                action = actions.pop(0) if actions else 'reply'
                if action == 'drop':
                    return
                announce = '' if action == 'reply-quiet' else 'Keep-Alive: timeout=%d\r\n' % TIMEOUT
                conn.sendall(('HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: keep-alive\r\n%s\r\nok' % announce).encode())
                if action == 'reply-close':
                    return
        finally:
            conn.close()

    def close(self):
        self.listener.close()
        self.dir.cleanup()


class TestKeepAliveRetry(unittest.TestCase):
    def setUp(self):
        del psinode.keepalive_retries[:]

    def api(self, script):
        server = ScriptedServer(script)
        self.addCleanup(server.close)
        session = requests.Session()
        session.mount('http://', psinode._LocalAdapter(server.path))
        self.addCleanup(session.close)
        return server, psinode.API('http://psibase.localhost/', session)

    def test_idle_close_is_retried_once(self):
        for method, kw in (('GET', {}), ('POST', {'data': b'packed'})):
            del psinode.keepalive_retries[:]
            server, api = self.api([['reply', 'drop']])
            self.assertEqual(api.request('GET', '/first').text, 'ok')
            time.sleep(TIMEOUT)
            reply = api.request(method, '/second', **kw)
            self.assertEqual(reply.text, 'ok')
            # read and dropped by connection 0, answered by connection 1
            self.assertEqual([(r[0], r[1], r[2]) for r in server.requests],
                             [(0, 'GET', '/first'), (0, method, '/second'), (1, method, '/second')])
            self.assertEqual(len(psinode.keepalive_retries), 1)
            retry = psinode.keepalive_retries[0]
            self.assertEqual((retry['method'], retry['path'], retry['timeout']), (method, '/second', TIMEOUT))
            self.assertGreaterEqual(retry['idle'], TIMEOUT - psinode.KEEPALIVE_MARGIN)

    def test_the_retry_itself_is_not_retried(self):
        server, api = self.api([['reply', 'drop'], ['drop']])
        api.request('GET', '/first')
        time.sleep(TIMEOUT)
        with self.assertRaises(requests.exceptions.ConnectionError):
            api.request('POST', '/second', data=b'x')
        self.assertEqual(len(server.requests), 3)
        self.assertEqual(len(psinode.keepalive_retries), 1)

    def test_a_connection_dropped_before_the_timeout_is_a_failure(self):
        # reused at once, and after half the announced time
        for wait in (0, TIMEOUT - psinode.KEEPALIVE_MARGIN - 0.2):
            server, api = self.api([['reply', 'drop']])
            api.request('GET', '/first')
            time.sleep(wait)
            with self.assertRaises(requests.exceptions.ConnectionError):
                api.request('POST', '/second', data=b'x')
            self.assertEqual(len(server.requests), 2)
        self.assertEqual(psinode.keepalive_retries, [])

    def test_a_new_connection_that_is_dropped_is_a_failure(self):
        # the first request of a connection
        server, api = self.api([['drop']])
        with self.assertRaises(requests.exceptions.ConnectionError):
            api.request('GET', '/first')
        # the node closed the idle connection in time for the client to see
        # it: the next request goes out on a new socket, and a drop of that
        # is not the idle close, however long ago the last reply was
        server, api = self.api([['reply-close'], ['drop']])
        api.request('GET', '/first')
        time.sleep(TIMEOUT)
        with self.assertRaises(requests.exceptions.ConnectionError):
            api.request('GET', '/second')
        self.assertEqual([r[0] for r in server.requests], [0, 1])
        self.assertEqual(psinode.keepalive_retries, [])

    def test_no_timeout_announced_is_a_failure(self):
        server, api = self.api([['reply-quiet', 'drop']])
        api.request('GET', '/first')
        time.sleep(TIMEOUT)
        with self.assertRaises(requests.exceptions.ConnectionError):
            api.request('GET', '/second')
        self.assertEqual(psinode.keepalive_retries, [])

    def test_long_after_the_timeout_is_a_failure(self):
        # A node that kept the connection long past its timeout and then
        # dropped a request on it
        server, api = self.api([['reply', 'drop']])
        api.request('GET', '/first')
        time.sleep(TIMEOUT + psinode.KEEPALIVE_LATE + 0.2)
        with self.assertRaises(requests.exceptions.ConnectionError):
            api.request('GET', '/second')
        self.assertEqual(psinode.keepalive_retries, [])

    def test_there_is_a_bound(self):
        script = [['reply', 'drop']] + [['reply', 'drop']] * psinode.KEEPALIVE_RETRY_LIMIT
        server, api = self.api(script)
        api.request('GET', '/0')
        for i in range(psinode.KEEPALIVE_RETRY_LIMIT):
            time.sleep(TIMEOUT)
            # dropped by one connection, answered by the next
            self.assertEqual(api.request('GET', '/%d' % (i + 1)).text, 'ok')
        self.assertEqual(len(psinode.keepalive_retries), psinode.KEEPALIVE_RETRY_LIMIT)
        time.sleep(TIMEOUT)
        with self.assertRaises(requests.exceptions.ConnectionError):
            api.request('GET', '/last')
        self.assertEqual(len(psinode.keepalive_retries), psinode.KEEPALIVE_RETRY_LIMIT)


if __name__ == '__main__':
    unittest.main()
