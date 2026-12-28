#!/usr/bin/python

from psinode import Cluster, TransactionError, verifier_for
from predicates import *
import testutil
import unittest
import subprocess

def has_file(node):
    with node.get('/file.txt', service='alice') as reply:
        if reply.status_code == 200:
            return reply.text == 'Lorem ipsum dolor sit amet'
        return False

class TestBlockSigning(unittest.TestCase):
    @testutil.psinode_test
    def test_missing_key(self, cluster):
        prods = cluster.complete(*testutil.generate_names(4))

        print("booting chain")
        prods[0].boot(packages=['Minimal', 'Explorer', 'AuthSig'])

        print("setting producers")
        # A key that no node holds: nobody can prove it, so its producer
        # cannot register as a candidate with it (regCandidate), and the
        # producers cannot decide a set that names an account which is
        # neither a producer in force nor a registered candidate.
        unowned_key = "3059301306072a8648ce3d020106082a8648ce3d0301070342000457ba94147759d2ec5691a669da54ccb7e6a2852fad0cbcc31814b20cdf3e995966e680f22c3f57ee7386ffe7d14fead13757d52db02a95b563ae0932f17fbe27"
        with self.assertRaises(TransactionError) as refused:
            prods[0].set_producers([prods[0], prods[1], prods[2], {"name":prods[3].producer,"auth":{"service":verifier_for(bytes.fromhex(unowned_key)), "rawData":unowned_key}}], 'bft')
        self.assertIn('%s is not a registered candidate' % prods[3].producer, str(refused.exception))
        # The producers are as they were, and the chain goes on
        self.assertEqual(prods[0].get_producers(), ([prods[0].producer], []))
        prods[0].wait(new_block(), timeout=20)

    @testutil.psinode_test
    def test_verify_wasm_config_pass(self, cluster):
        a = cluster.make_node('a', start=False)
        testutil.run_test_wasm(["generate_verify_with_call.wasm", a.dir, '32', '33'])
        b = cluster.make_node('b')
        # The chain in a's directory was written by the tool a moment ago:
        # no node has signed as a. Its directory is not empty, so the
        # harness does not say so by itself (psinode.py, new_producer).
        a.start(skip_record_wait=True)
        b.connect(a)
        b.wait(has_file)

    @testutil.psinode_test
    def test_verify_wasm_config_fail(self, cluster):
        a = cluster.make_node('a', start=False)
        testutil.run_test_wasm(["generate_verify_with_call.wasm", a.dir, '16', '16'])
        b = cluster.make_node('b')
        # The chain in a's directory was written by the tool a moment ago:
        # no node has signed as a. Its directory is not empty, so the
        # harness does not say so by itself (psinode.py, new_producer).
        a.start(skip_record_wait=True)
        b.connect(a)
        with self.assertRaises(TimeoutError):
            b.wait(has_file)

if __name__ == '__main__':
    testutil.main()
