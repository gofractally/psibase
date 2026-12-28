#!/usr/bin/python

# The two limits on calls between services that the producers set
# (gofractally/psibase#2409): how deep calls may nest, and how many distinct
# services one transaction may open. Whatever a service does, a node answers
# with a failed transaction that names the limit, goes on producing, goes on
# answering, and stays in step with its peers.

from predicates import *
from psinode import TransactionError
import testutil
import time
import unittest

CEILING = 14            # ConfigRow::callDepthCeiling
DEEPEST = CEILING + 1   # the action traces a trace nests at most
DEPTH = 'call depth exceeded: at most %d nested calls'
WIDTH = 'service limit exceeded: at most %d services in one transaction'
MOST = 12               # the deepest nest(n) applied, traces on or off
# NOT RUN SINCE, AND WAITING: a Nest built with the service library that
# opens its own tables from the two handles a service starts with
# (gofractally/psibase#3406) asks nobody for its table, so nest(13) is
# applied and this number is 13. This test runs only with the node program
# written in C++ built (PSIBASE_BUILD_CPP_NODE) and was not run since that
# library; the number and the count below are left as they were until it is.
# nesta .. nestl, as many copies as MOST: nest(n, width) calls n of them,
# so no transaction of this shape reaches more. The first nest(n) refused
# with the limit at 16 and the first with it at 17 must both be among
# nest(0) .. nest(PEERS), and which they are follows from how many names
# the chain's own services take in a transaction. With 10 copies there
# was room for both and none to spare, and the chain takes one name fewer
# since billing keeps its price adjusters itself (gofractally/psibase#2599;
# doc/consensus/service-count.md, "The usable number").
PEERS = MOST

def action_depth(trace):
    def of(action):
        return 1 + max((of(i['inner']['ActionTrace']) for i in action['innerTraces']
                        if 'ActionTrace' in i['inner']), default=0)
    return max((of(a) for a in trace['actionTraces']), default=0)

def services(trace):
    result = set()
    def of(action):
        result.add(action['action']['service'])
        for i in action['innerTraces']:
            if 'ActionTrace' in i['inner']:
                of(i['inner']['ActionTrace'])
    for a in trace['actionTraces']:
        of(a)
    return len(result)

class TestCallLimits(unittest.TestCase):
    def nest(self, node, n, width=0, console=False):
        # (a new block, so that the same action is a new transaction)
        node.wait(new_block())
        return node.push_action('alice', 'nest', 'nest',
                                {'n': n, 'print': console, 'abortAtBottom': False, 'width': width})

    def refused(self, node, message, n, width=0):
        with self.assertRaises(TransactionError) as failed:
            self.nest(node, n, width)
        trace = failed.exception.trace
        self.assertIn(message, trace['error'])
        # The reply is a whole trace, within what a trace can nest
        self.assertLessEqual(action_depth(trace), DEEPEST)
        return trace

    def runs(self, node, expected):
        '''nest(0) was applied this many times: no more, no fewer'''
        node.wait(new_block())
        node.push_action('alice', 'nest', 'requireRuns', {'expected': expected})

    def healthy(self, *nodes):
        for node in nodes:
            with node.log() as log:
                text = log.read()
            for fault in ['out of bounds', 'max depth exceeded', 'unreachable']:
                self.assertNotIn(fault, text)

    def boot(self, a):
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install(sources=[testutil.test_packages()], packages=['Nest'])
        a.wait(new_block())

    def deepest_applied(self, a):
        most = 0
        while most < 20:
            try:
                self.nest(a, most + 1)
            except TransactionError as e:
                self.assertIn(DEPTH % CEILING, e.trace['error'])
                break
            most += 1
        # The number, held: on this chain a service's first action runs
        # at call depth 1, nest(n)'s bottom at n + 1, and opening its
        # table is one call more (db::open; the write is not a call):
        # 12 + 2 = 14. If it changes, transactions that were applied may
        # no longer be. (The count waits with the number: the note at MOST.)
        self.assertEqual(most, MOST)
        return most

    @testutil.psinode_test
    def test_call_depth(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        self.boot(a)

        most = self.deepest_applied(a)
        applied = most
        self.runs(a, applied)

        # At the limit: applied, with its whole trace
        trace = self.nest(a, most, console=True)
        applied += 1
        self.assertEqual(action_depth(trace), DEEPEST)
        self.runs(a, applied)

        # A service that recurses until it is stopped: a failed transaction
        # that says why, in no block
        for n in [most + 1, 100, 100000]:
            self.refused(a, DEPTH % CEILING, n)
        self.runs(a, applied)

        # The node is up and an ordinary transaction is applied and
        # answered; nothing faults in the blocks after
        self.nest(a, 1)
        applied += 1
        for i in range(5):
            a.wait(new_block())
        self.runs(a, applied)
        self.healthy(a)

        # And after a restart
        a.shutdown()
        a.start()
        for i in range(3):
            a.wait(new_block())
        self.refused(a, DEPTH % CEILING, 100)
        self.nest(a, most)
        applied += 1
        self.runs(a, applied)
        self.healthy(a)

        # The producers set it, within the range
        for depth in [0, 1, 7, CEILING + 1, 1000]:
            with self.assertRaises(TransactionError):
                a.push_action('transact', 'transact', 'setMaxCallDepth', {'depth': depth})
        with self.assertRaises(TransactionError):
            a.push_action('alice', 'transact', 'setMaxCallDepth', {'depth': 9})
        self.nest(a, most)
        applied += 1
        a.push_action('transact', 'transact', 'setMaxCallDepth', {'depth': 9})
        a.wait(new_block())
        # What nested deeper fails from then on
        self.refused(a, DEPTH % 9, most)
        self.refused(a, DEPTH % 9, most - 4)
        self.nest(a, most - 5)
        applied += 1
        a.push_action('transact', 'transact', 'setMaxCallDepth', {'depth': CEILING})
        a.wait(new_block())
        self.nest(a, most)
        applied += 1
        self.runs(a, applied)
        self.healthy(a)

    @testutil.psinode_test
    def test_without_traces(self, cluster):
        # Whether a node keeps traces is its own setting: it must not
        # change what ends a recursion, or how deep a transaction may go.
        # (Before the limit, a node without traces ran such a transaction
        # until it was out of database handles.)
        # (Two chains, one after the other.)
        most = []
        names = testutil.generate_names(2)
        for name, args in zip(names, [[], ['--transaction-traces', 'off']]):
            node = cluster.make_node(name, extra_args=args)
            self.boot(node)
            most.append(self.deepest_applied(node))
            for n in [most[-1] + 1, 100, 100000]:
                self.refused(node, DEPTH % CEILING, n)
            self.nest(node, most[-1])
            self.runs(node, most[-1] + 1)
            node.push_action('transact', 'transact', 'setMaxServicesPerTransaction', {'count': 16})
            self.refused(node, WIDTH % 16, PEERS, PEERS)
            self.healthy(node)
            node.shutdown()
        self.assertEqual(most[0], most[1])

    @testutil.psinode_test
    def test_refusal_is_answered_at_once(self, cluster):
        # A client that waits for its transaction to be in a block is told
        # as soon as the trial run has failed, with the cause; it does not
        # wait for the transaction to expire.
        from psinode import Transaction, Action, TransactionError, push_reply_trace
        (a,) = cluster.complete(*testutil.generate_names(1))
        self.boot(a)
        a.wait(new_block())
        for n in [100, 100000]:
            trx = Transaction(a.get_tapos(), actions=[Action('alice', 'nest', 'nest',
                              {'n': n, 'print': False, 'abortAtBottom': False, 'width': 0})], claims=[])
            packed = a.pack_signed_transaction(trx, [])
            started = time.time()
            with a.post('/push_transaction?wait_for=block', service='transact',
                        headers={'Content-Type': 'application/octet-stream'}, data=packed) as reply:
                took = time.time() - started
                self.assertEqual(reply.status_code, 200, reply.text)
                body = reply.json()
                self.assertEqual((body['level'], body['outcome']), ('speculative', 'trial_failed'))
                self.assertIsNone(body.get('block'))
                self.assertIn(DEPTH % CEILING, body['error'])
                with self.assertRaises(TransactionError) as refused:
                    push_reply_trace(reply)
                self.assertIn(DEPTH % CEILING, refused.exception.trace['error'])
            self.assertLess(took, 1.0)
        # The trial ran once: its continuation did not fail, and the node
        # did not run it again and again until the transaction expired.
        time.sleep(2)
        with a.log() as log:
            text = log.read()
        self.assertNotRegex(text, r'continuation [^\n]* failed')
        self.healthy(a)

    @testutil.psinode_test
    def test_services_per_transaction(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        self.boot(a)

        # By default a transaction over all the copies fits
        wide = self.nest(a, PEERS, PEERS)
        self.assertGreater(services(wide), 16)

        for count in [0, 15, 65, 1025]:
            with self.assertRaises(TransactionError):
                a.push_action('transact', 'transact', 'setMaxServicesPerTransaction', {'count': count})
        with self.assertRaises(TransactionError):
            a.push_action('alice', 'transact', 'setMaxServicesPerTransaction', {'count': 20})

        # nest(n, width) opens one service more than nest(n - 1, width):
        # the first that does not fit is refused the one service more than
        # the widest that does. (A trace also shows the services that calls
        # in another run mode opened, which are counted on their own, so it
        # may show a few more than the limit.)
        def first_refused(limit):
            a.push_action('transact', 'transact', 'setMaxServicesPerTransaction', {'count': limit})
            a.wait(new_block())
            before = None
            for n in range(PEERS + 1):
                try:
                    opened = services(self.nest(a, n, PEERS))
                    if before is not None:
                        self.assertEqual(opened, before + 1)
                    before = opened
                except TransactionError as e:
                    self.assertIn(WIDTH % limit, e.trace['error'])
                    self.assertEqual(services(e.trace), before + 1)
                    self.assertGreaterEqual(before, limit)
                    return n
            self.fail('nothing was refused with the limit at %d' % limit)
        first = first_refused(16)
        self.assertGreater(first, 0)
        # One more allowed is one more service opened
        self.assertEqual(first_refused(17), first + 1)

        a.push_action('transact', 'transact', 'setMaxServicesPerTransaction', {'count': 32})
        a.wait(new_block())
        self.nest(a, PEERS, PEERS)
        self.healthy(a)

    @testutil.psinode_test
    def test_peers_stay_in_step(self, cluster):
        (a, b) = cluster.complete(*testutil.generate_names(2))
        self.boot(a)
        b.wait(new_block())

        most = self.deepest_applied(a)
        applied = most
        a.push_action('transact', 'transact', 'setMaxServicesPerTransaction', {'count': 16})
        a.wait(new_block())

        # Too deep and too wide, sent to the producer and to its follower:
        # each refuses it itself, by the same rule
        for node in [a, b]:
            self.refused(node, DEPTH % CEILING, most + 1)
            self.refused(node, DEPTH % CEILING, 100000)
            self.refused(node, WIDTH % 16, PEERS, PEERS)
            # and what is within the limits is applied
            self.nest(a, most, console=True)
            applied += 1
        self.runs(a, applied)

        # Both have the same chain, and it goes on
        def in_step():
            num = min(a.get_block_header()['blockNum'], b.get_block_header()['blockNum'])
            # (a header names the block before it)
            return (num, a.get_block_header(num)['previous'], b.get_block_header(num)['previous'])
        for i in range(2):
            a.wait(new_block())
        (before, id_a, id_b) = in_step()
        self.assertEqual(id_a, id_b)
        for i in range(4):
            a.wait(new_block())
        b.wait(new_block())
        (after, id_a, id_b) = in_step()
        self.assertGreater(after, before)
        self.assertEqual(id_a, id_b)
        # The follower applied what the producer did: it refuses the same
        # count of applied calls that the producer accepts
        with self.assertRaises(TransactionError) as wrong:
            b.wait(new_block())
            b.push_action('alice', 'nest', 'requireRuns', {'expected': applied + 1})
        self.assertIn('runs=%d' % applied, wrong.exception.trace['error'])
        self.healthy(a, b)

if __name__ == '__main__':
    testutil.main()
