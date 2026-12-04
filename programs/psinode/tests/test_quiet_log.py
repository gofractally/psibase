#!/usr/bin/python

# The node's log at the default filter (gofractally/psibase#2401): what
# happens every second or once per request is counted, not told. A block
# produced, a transaction applied, a request answered and an idle
# connection closed are written at debug; in their place one line at info,
# at most once an interval, says what the node did ("Chain activity: ...").
# A failure is still told when it happens.
#
# The interval is a minute; the nodes of this test are given two seconds
# (PSIBASE_ACTIVITY_LOG_INTERVAL).

import re
import time
import unittest

import testutil
from predicates import *

INTERVAL = 2
ENV = {'PSIBASE_ACTIVITY_LOG_INTERVAL': str(INTERVAL)}

# The lines that are debug now, as they are written
ROUTINE = ['Transaction succeeded', 'Produced block', 'Handled HTTP request', '::serve succeeded',
           'Idle connection closed']
ACTIVITY = re.compile(
    r'\[info\][^\n]*: Chain activity: (\d+) blocks, (\d+) transactions, (\d+) failed transactions, '
    r'(\d+) requests, (\d+) failed requests(?:, slowest block (\d+) µs)?, in (\d+) s\s*$')

def lines_of(node):
    with node.log() as f:
        return f.readlines()

def activity_of(lines):
    '''The figures of every activity line: (blocks, transactions, failed transactions, requests,
    failed requests, slowest block or None, seconds)'''
    result = []
    for line in lines:
        m = ACTIVITY.search(line)
        if m:
            result.append(tuple(None if g is None else int(g) for g in m.groups()))
        else:
            assert 'Chain activity' not in line, 'an activity line in another form: %r' % line
    return result

def use(node):
    '''Successful activity of every counted kind'''
    node.boot(packages=['Minimal', 'Explorer'])
    node.wait(new_block())
    for _ in range(5):
        node.get('/native/admin/status', service='x-admin').raise_for_status()
    # a request the node answers with a 4xx is not a failure of the node
    assert node.get('/no/such/target', service='x-admin').status_code == 404
    # A transaction that succeeds. (One that fails its speculative run never reaches
    # a block and has no line; one that fails where blocks are made cannot be had
    # on demand, so none is made here.)
    node.push_action('transact', 'transact', 'setMaxBlockSize', {'bytes': 4 << 20})

def wait_for_activity(node, started, enough):
    '''Waits until the activity lines written since `started` satisfy `enough`; returns them all'''
    deadline = time.time() + 30
    while True:
        activity = activity_of(lines_of(node))
        if enough(activity) or time.time() > deadline:
            return activity
        time.sleep(0.5)

class TestQuietLog(unittest.TestCase):
    @testutil.psinode_test
    def test_default_filter_counts_instead_of_telling(self, cluster):
        started = time.time()
        (a,) = cluster.complete('a', env=ENV)
        use(a)
        # Blocks go on being produced: several intervals of an otherwise idle chain
        time.sleep(3 * INTERVAL)
        activity = wait_for_activity(
            a, started, lambda activity: len(activity) >= 3)
        elapsed = time.time() - started
        lines = lines_of(a)

        for line in lines:
            for text in ROUTINE:
                if text in line:
                    # (the one request line that stays: a reply the node failed)
                    self.assertRegex(line, r'Handled HTTP request: .* 5\d\d ', 'a routine line at the default filter')
        self.assertFalse(any('[debug]' in line for line in lines))

        # A transaction that failed where blocks are made is told when it happens;
        # the summary counts those and no others
        told = [line for line in lines if '[info]' in line and 'Transaction failed' in line]
        # The summary: at most one line an interval, and what it counts is what happened
        self.assertGreaterEqual(len(activity), 3, lines)
        self.assertLessEqual(len(activity), elapsed / INTERVAL + 1)
        blocks = sum(x[0] for x in activity)
        transactions = sum(x[1] for x in activity)
        failed = sum(x[2] for x in activity)
        requests = sum(x[3] for x in activity)
        failed_requests = sum(x[4] for x in activity)
        head = a.get_block_header()['blockNum']
        # Every block but those of intervals not written yet
        self.assertGreater(blocks, 2)
        self.assertLessEqual(blocks, head)
        self.assertGreaterEqual(blocks, head - 2 * INTERVAL - 2)
        # One transaction opens every block but the first two (transact::startBlock),
        # and the boot and this test pushed more
        self.assertGreater(transactions, blocks - 2)
        self.assertEqual(failed, len(told))
        self.assertGreaterEqual(requests, 7)
        self.assertEqual(failed_requests, 0)
        for x in activity:
            # an interval with a block names its slowest block's time; the time is the interval's
            self.assertEqual(x[5] is not None, x[0] > 0)
            self.assertLessEqual(abs(x[6] - INTERVAL), 1)

    @testutil.psinode_test
    def test_debug_filter_shows_what_it_showed(self, cluster):
        started = time.time()
        (a,) = cluster.complete('a', env=ENV, log_filter='Severity >= debug')
        use(a)
        wait_for_activity(a, started, lambda activity: len(activity) >= 1)
        lines = lines_of(a)
        def written(text, level):
            return [line for line in lines if text in line and ('[%s]' % level) in line]
        # the same texts, each with what it names
        self.assertTrue(any(re.search(r'\[debug\]: Produced block [0-9A-F]{64}\s*$', line) for line in lines))
        self.assertTrue(any(re.search(r'\[debug\].*: Handled HTTP request: GET x-admin\.[^ ]*/native/admin/status 200 ', line)
                            for line in lines))
        self.assertTrue(any(re.search(r'\[debug\].*: Handled HTTP request: GET x-admin\.[^ ]*/no/such/target 404 ', line)
                            for line in lines))
        for text in ['Produced block', 'Handled HTTP request']:
            self.assertEqual(written(text, 'info'), [])
        if written('Transaction succeeded', 'debug'):
            # (the C++ node; the Rust node has no line for a transaction that succeeds)
            self.assertTrue(any(re.search(r'\[debug\]: Transaction succeeded [0-9A-F]{64}\s*$', line) for line in lines))
            self.assertEqual(written('Transaction succeeded', 'info'), [])
        # and the summary is there as well
        self.assertTrue(written('Chain activity: ', 'info'))

    @testutil.psinode_test
    def test_a_filter_can_ask_for_the_block_lines_alone(self, cluster):
        # What a tool that times blocks by their lines asks for
        # (rust/node/psinode/live/tps_bench.py)
        started = time.time()
        (a,) = cluster.complete('a', env=ENV, log_filter='Severity >= info or Channel = block')
        use(a)
        wait_for_activity(a, started, lambda activity: len(activity) >= 1)
        lines = lines_of(a)
        self.assertTrue(any(re.search(r'\[debug\]: Produced block [0-9A-F]{64}\s*$', line) for line in lines))
        for text in ['Transaction succeeded', 'Handled HTTP request', '::serve succeeded']:
            self.assertFalse(any(text in line for line in lines), text)

if __name__ == '__main__':
    testutil.main()
