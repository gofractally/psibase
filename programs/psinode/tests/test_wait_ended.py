#!/usr/bin/python

# A request the node holds when it is told to stop is answered, not cut
# (gofractally/psibase#2419, packages/system/Transact/PUSH-LEVELS.md, N5):
# 503, application/json, {"outcome": "wait_ended", "error": words}.
#
# The held request is a push that waits for its block on a node that does
# not produce, after the only producer has stopped: nothing can answer it.

from predicates import *
from psibase import Transaction, Action
import testutil
import threading
import time
import unittest

class TestWaitEnded(unittest.TestCase):
    @testutil.psinode_test
    def test_a_held_push_is_answered_when_the_node_stops(self, cluster):
        (a, b) = cluster.line(testutil.generate_names(1)[0], None)
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        b.wait(new_block())
        trx = Transaction(b.get_tapos(timeout=60), actions=[
            Action('root', 'accounts', 'newAccount', {'name': 'heldpush', 'authService': 'auth-any', 'mode': 2})],
            claims=[])
        packed = b.pack_signed_transaction(trx, [])
        a.shutdown()
        answer = {}
        def push():
            try:
                with b.post('/push_transaction?wait_for=final', service='transact',
                            headers={'Content-Type': 'application/octet-stream'}, data=packed) as result:
                    answer['status'] = result.status_code
                    answer['type'] = result.headers.get('Content-Type')
                    answer['body'] = result.json()
            except Exception as e:
                answer['error'] = repr(e)
        pusher = threading.Thread(target=push)
        pusher.start()
        time.sleep(3)
        self.assertEqual(answer, {}, 'the push is held: nobody produces')
        b.shutdown()
        pusher.join(30)
        self.assertFalse(pusher.is_alive())
        self.assertNotIn('error', answer, answer)
        self.assertEqual(answer['status'], 503)
        self.assertEqual(answer['type'], 'application/json')
        self.assertEqual(answer['body']['outcome'], 'wait_ended')
        self.assertTrue(answer['body']['error'])

if __name__ == '__main__':
    testutil.main()
