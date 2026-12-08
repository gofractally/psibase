#!/usr/bin/python

# Blocks without their proofs sections (doc/consensus/block-sections.md):
# a node started with --block-proofs none follows a producing node through
# signed transactions, reaches the same state as a node that takes whole
# blocks, and receives fewer bytes of blocks.
#
# For psinode-rs only: the C++ node has no such option.

from psinode import Cluster, PrivateKey
from services import Accounts, AuthSig
import hashlib
import os
import re
import subprocess
import testutil
import time
import unittest

SIGNED = 40

def tapos_head(node):
    with node.get('/common/tapos/head') as reply:
        reply.raise_for_status()
        return reply.text

def blocks_line(node):
    with node.log() as f:
        found = None
        for line in f:
            m = re.search(r'Blocks: (\d+) sent in (\d+) bytes, (\d+) received in (\d+) bytes( \(without proofs\))?', line)
            if m:
                found = m
        return found

def dump(node, path):
    subprocess.run([node.executable, node.dir, '--dump-state', path, '--dump-dbs', '0,2'],
                   check=True, timeout=120, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    with open(path, 'rb') as f:
        return hashlib.sha256(f.read()).hexdigest()

def boot(node, packages):
    # Node.boot waits on the block headers Explorer serves from the block
    # log. The Explorer service of today reads the log's rows as they were
    # before blocks were stored in their own form (block-sections.md,
    # section 11), so this test waits on the producers and the head instead.
    node.run_psibase(['boot'] + node.node_args() + ['-p', node.producer] + packages)
    node.wait(lambda n: n.get_producers() == ([node.producer], []))
    before = tapos_head(node)
    node.wait(lambda n: tapos_head(n) != before)

def without_proofs_in_config(node):
    # Before the first section of the file: the key is the node's own
    path = os.path.join(node.dir, 'config')
    with open(path) as f:
        rest = f.read()
    with open(path, 'w') as f:
        f.write('block-proofs = none\n' + rest)

class TestBlockProofs(unittest.TestCase):
    @testutil.psinode_test
    def test_follower_without_proofs(self, cluster):
        a = cluster.make_node('a')
        full = cluster.make_node()
        # (said in its config file, not on its command line)
        bare = cluster.make_node(start=False)
        without_proofs_in_config(bare)
        bare.start()
        boot(a, ['Minimal', 'Explorer', 'AuthSig'])
        full.connect(a)
        bare.connect(a)

        accounts = Accounts(a)
        auth = AuthSig(a)
        key = PrivateKey()
        accounts.new_account('aaaaaaa123', 'auth-any')
        # The account is in a block before a transaction is checked against it
        time.sleep(2)
        auth.set_key('aaaaaaa123', key)

        # Signed transactions: each carries a claim, and the block a proof
        for i in range(SIGNED):
            a.push_action('aaaaaaa123', 'accounts', 'newAccount',
                          {'name': 'signed%s%s' % ('abcdefghij'[i // 10], 'abcdefghij'[i % 10]), 'authService': 'auth-any', 'mode': Accounts.REQUIRE_NEW},
                          keys=[key])
        # A transaction whose proof is wrong is not in any block
        with self.assertRaises(Exception):
            a.push_action('aaaaaaa123', 'accounts', 'newAccount',
                          {'name': 'forgedaa', 'authService': 'auth-any', 'mode': Accounts.REQUIRE_NEW},
                          keys=[PrivateKey()])

        # The producer stops; the followers are then at its head
        a.shutdown()
        deadline = time.monotonic() + 30
        while True:
            heads = (tapos_head(full), tapos_head(bare))
            if heads[0] == heads[1] and time.monotonic() > deadline - 27:
                break
            self.assertLess(time.monotonic(), deadline, 'the followers did not reach one head: %s' % (heads,))
            time.sleep(0.5)
        time.sleep(2)
        self.assertEqual(tapos_head(full), tapos_head(bare))
        full.shutdown()
        bare.shutdown()

        self.assertTrue(os.path.exists(os.path.join(bare.dir, 'TRANSACTION-PROOFS-NOT-VERIFIED')))
        self.assertFalse(os.path.exists(os.path.join(full.dir, 'TRANSACTION-PROOFS-NOT-VERIFIED')))

        f = blocks_line(full)
        b = blocks_line(bare)
        self.assertIsNotNone(f, 'no line of the block feed in the log of the full follower')
        self.assertIsNotNone(b, 'no line of the block feed in the log of the follower without proofs')
        self.assertIsNone(f.group(5))
        self.assertIsNotNone(b.group(5))
        (fblocks, fbytes) = (int(f.group(3)), int(f.group(4)))
        (bblocks, bbytes) = (int(b.group(3)), int(b.group(4)))
        print('BLOCK-FEED full: %d blocks, %d bytes; without proofs: %d blocks, %d bytes; %d signed transactions; %.1f bytes less per signed transaction'
              % (fblocks, fbytes, bblocks, bbytes, SIGNED + 1, (fbytes - bbytes) / (SIGNED + 1)))
        self.assertEqual(fblocks, bblocks)
        # A signature of 64 bytes at least is left off for each
        self.assertLessEqual(bbytes + 64 * (SIGNED + 1), fbytes)

        # What storing the blocks cost each node (on the thread that executes them)
        for (name, node) in [('producer', a), ('full', full), ('without proofs', bare)]:
            with node.log() as f:
                for line in f:
                    m = re.search(r'Block log: (.*)$', line)
                    if m:
                        print('BLOCK-LOG %s: %s' % (name, m.group(1)))

        # One state
        fsum = dump(full, os.path.join(cluster.dir, 'full.state'))
        bsum = dump(bare, os.path.join(cluster.dir, 'bare.state'))
        print('STATE full %s without proofs %s' % (fsum, bsum))
        self.assertEqual(fsum, bsum)

    @testutil.psinode_test
    def test_producer_without_proofs_is_refused(self, cluster):
        a = cluster.make_node('a', start=False)
        result = subprocess.run([a.executable, a.dir, '-l', a.socketpath, '-p', 'a', '--block-proofs', 'none'],
                                timeout=60, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('block-proofs = none is for a node that only follows', result.stderr + result.stdout)

    @testutil.psinode_test
    def test_producer_without_proofs_in_the_config_file_is_refused(self, cluster):
        a = cluster.make_node('a', start=False)
        without_proofs_in_config(a)
        result = subprocess.run([a.executable, a.dir, '-l', a.socketpath, '-p', 'a'],
                                timeout=60, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('block-proofs = none is for a node that only follows', result.stderr + result.stdout)
        # The command line wins: with keep there the node is not refused for it
        result = subprocess.run([a.executable, a.dir, '-l', a.socketpath, '-p', 'a', '--block-proofs', 'keep', '--stop-at-block', '0', '--help'],
                                timeout=60, capture_output=True, text=True)
        self.assertNotIn('block-proofs = none is for a node that only follows', result.stderr + result.stdout)

if __name__ == '__main__':
    testutil.main()
