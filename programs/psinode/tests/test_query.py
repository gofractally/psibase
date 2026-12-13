#!/usr/bin/python

import testutil
import unittest
from predicates import *
import time
import psinode
from threading import Thread, Event
from services import XAdmin
import os

def parallel(api, *args):
    threads = []
    result = [None]*len(args)
    def tfn(f, a, i):
        result[i] = f(a)
    for (i,f) in enumerate(args):
        threads.append(Thread(target=tfn, args=(f,api.new_api(),i)))
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    return result

def do_post(api, target, data):
    with api.post(target, service='as-query', json=data) as reply:
        if reply.status_code == 200:
            return reply.json()
        else:
            return '%d: %s' % (reply.status_code, reply.text)

def post_parallel(api, *targets):
    def fn(t, d):
        return lambda a: do_post(a, t, d)
    return parallel(api, *(fn(t, d) for (t,d) in targets))

class TestQuery(unittest.TestCase):
    @testutil.psinode_test
    def test_(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.install(sources=[testutil.test_packages()], packages=['AsyncQuery'])
        a.wait(new_block())

        # Basic normal usage
        with a.post('/send', service='as-query', json={"t":"send"}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), {"t":"send"})
        with a.post('/send_async', service='as-query', json={"t":"async"}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), {"t":"async"})
        with a.post('/undefined', service='as-query', json={"t":"404"}) as reply:
            self.assertEqual(reply.status_code, 404)
            self.assertEqual(reply.text, "The resource '/undefined' was not found")

        # Check that native and wasm maintain a consistent view of the socket's availability
        with a.post('/send_async_and_abort', service='as-query', json={"i":0}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), {"i":0})
        with a.post('/send?delay=1', service='as-query', json={"i":1}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), {"i":1})

        # Check that the abort message is preserved. The run of serve that
        # aborts is answered by the node with the refusal
        # (doc/consensus/host-api.md, section 16): who failed it, and the
        # service's words as bytes and as text, with nothing before them.
        with a.post('/abort', service='as-query', json={"i":2}) as reply:
            self.assertEqual(reply.status_code, 500)
            self.assertEqual(reply.headers['Content-Type'], 'application/json')
            self.assertEqual(reply.json(), {
                "cause": "service",
                "error": {"trxId": "", "actionIndex": None, "service": None, "method": None,
                          "bytes": b"test abort".hex()},
                "text": "test abort"})
        # An abort in a later run (the request was left with the service
        # by its own run of serve, which did not fail) closes the request
        # with the words
        with a.post('/send_and_abort_async', service='as-query', json={"i":3}) as reply:
            self.assertEqual(reply.status_code, 500)
            self.assertEqual(reply.text, "test send and abort async")

        # Both of those answers are the node's own, and a page on another
        # host of the network that asked can read them: the answer names
        # that page, with credentials (the rule of a service's answers to
        # a sibling page). Nobody else is named: a page of elsewhere and a
        # request with no Origin get no such header, and never "*".
        sibling = 'http://supervisor.%s' % a.hostname
        for (path, body, content_type) in (('/abort', {"i":2}, 'application/json'),
                                           ('/send_and_abort_async', {"i":3}, 'text/html')):
            with a.post(path, service='as-query', json=body, headers={'Origin': sibling}) as reply:
                self.assertEqual(reply.status_code, 500)
                self.assertEqual(reply.headers['Content-Type'], content_type)
                self.assertEqual(reply.headers.get('Access-Control-Allow-Origin'), sibling)
                self.assertEqual(reply.headers.get('Access-Control-Allow-Credentials'), 'true')
                self.assertIn('Origin', reply.headers.get('Vary', ''))
            for headers in ({'Origin': 'http://supervisor.elsewhere.example'}, {}):
                with a.post(path, service='as-query', json=body, headers=headers) as reply:
                    self.assertEqual(reply.status_code, 500)
                    self.assertNotIn('Access-Control-Allow-Origin', reply.headers)
                    self.assertNotIn('Access-Control-Allow-Credentials', reply.headers)

        # A response takes precedence over abort
        with a.post('/send_and_abort', service='as-query', json={"t":"send-abort"}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), {"t":"send-abort"})
        with a.post('/send_async_and_abort', service='as-query', json={"t":"send-async-abort"}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), {"t":"send-async-abort"})

        # A served request has a time limit: the node's http-timeout (4 s
        # in this harness's config), and the client's own if that is less
        # (Psibase-Query-Budget, milliseconds). A run of serve that is
        # still going at the limit is stopped, and the node answers the
        # request with the refusal, as for any run of serve that failed:
        # here the node is the one that failed it, with the code for a
        # timeout (1, as a u32). /loop turns inside the VM for `delay`
        # seconds and then answers: a node without the limit answers 200
        # (8 s is inside the time this harness waits for an answer).
        timed_out = {
            "cause": "node",
            "error": {"trxId": "", "actionIndex": None, "service": None, "method": None,
                      "bytes": "01000000"},
            "text": "transaction timed out"}
        def loop(seconds, body, headers={}):
            start = time.monotonic()
            with a.post('/loop?delay=%d' % seconds, service='as-query', json=body, headers=headers) as reply:
                return (reply, time.monotonic() - start)
        def assert_timed_out(reply):
            self.assertEqual(reply.status_code, 500)
            self.assertEqual(reply.headers['Content-Type'], 'application/json')
            self.assertEqual(reply.json(), timed_out)
        # http-timeout alone, and with a hint that is more than it
        for headers in ({}, {'Psibase-Query-Budget': '60000'}):
            (reply, elapsed) = loop(8, {"i":10}, headers)
            assert_timed_out(reply)
            self.assertGreater(elapsed, 3.5)
            self.assertLess(elapsed, 7.5)
        # the client's hint, less than http-timeout
        (reply, elapsed) = loop(8, {"i":11}, {'Psibase-Query-Budget': '500'})
        assert_timed_out(reply)
        self.assertGreater(elapsed, 0.4)
        self.assertLess(elapsed, 3.5)
        # The answer is the node's own: the sibling page that asked can
        # read it, as it can read the other failures above
        (reply, elapsed) = loop(8, {"i":12}, {'Psibase-Query-Budget': '250.5', 'Origin': sibling})
        assert_timed_out(reply)
        self.assertEqual(reply.headers.get('Access-Control-Allow-Origin'), sibling)
        self.assertEqual(reply.headers.get('Access-Control-Allow-Credentials'), 'true')
        self.assertIn('Origin', reply.headers.get('Vary', ''))
        # A run that answers inside its limit has its answer; and a value
        # that is not a positive number is no hint (it is not a limit of
        # nothing)
        for hint in ('3000', '0', '-5', 'soon', 'nan', 'inf'):
            (reply, elapsed) = loop(1, {"i":13}, {'Psibase-Query-Budget': hint})
            self.assertEqual(reply.status_code, 200, hint)
            self.assertEqual(reply.json(), {"i":13})

        # Check that a single callback can produce multiple responses
        (r0, r1) = post_parallel(a, ('/send_async', {"i":4}), ('/send_async', {"i":5}))
        self.assertEqual(r0, {"i":4})
        self.assertEqual(r1, {"i":5})

        # Test queries that cause retries
        (r0, r1) = post_parallel(a, ('/send_with_contention?delay=1', {"i":6}), ('/send_with_contention?delay=1', {"i":7}))
        self.assertEqual(r0, {"i":6})
        self.assertEqual(r1, {"i":7})

        # Check deferReply with retries
        (r0, r1) = post_parallel(a, ('/send_async_with_contention?delay=1', {"i":8}), ('/send_async_with_contention?delay=1', {"i":9}))
        self.assertEqual(r0, {"i":8})
        self.assertEqual(r1, {"i":9})

        XAdmin(a).install(os.path.join(testutil.test_packages(), "XSocketList.psi"))
        time.sleep(0.5)

        # Check that all sockets were cleaned up
        sockets = a.graphql(service='x-socklist', query='''
            query {
                sockets {
                    edges {
                        node {
                            fd
                        }
                    }
                }
            }
        ''')
        sockets = [edge['node']['fd'] for edge in sockets['sockets']['edges']]
        # 0 = producer multicast
        # 1 = log
        # and the current request's: the lowest free number. The C++ node
        # has one set of numbers (2). psinode-rs gives each thread that
        # holds connections a block of 2^20 numbers of its own, so there it
        # is the lowest free number of the block of the thread this
        # connection is on: (thread << 20) + 2 on the node's own thread,
        # whose block begins with the two sockets above, and (thread << 20)
        # on any other. Nothing else is open on either node.
        self.assertEqual(sockets[:2], [0, 1])
        self.assertEqual(len(sockets), 3, sockets)
        self.assertIn(sockets[2] & 0xfffff, (0, 2), sockets)

        # The limit is of a run, not of a request. A request that the
        # service kept for later (deferReply) is answered by the run that
        # sends its reply, whatever became of the run that kept it: that
        # run may abort (/send_async_and_abort above), and it may be
        # stopped at its limit, as here (it goes on for 3 s after it kept
        # the request, with 300 ms allowed). Only a request that nobody
        # has answered or kept when its run is stopped is answered with
        # the timeout.
        start = time.monotonic()
        with a.post('/send_async?delay=3', service='as-query', json={"i":14}, headers={'Psibase-Query-Budget': '300'}) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.json(), {"i":14})
        self.assertLess(time.monotonic() - start, 2.5)

if __name__ == '__main__':
    testutil.main()
