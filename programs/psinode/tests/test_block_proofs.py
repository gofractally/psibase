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
        # (packed: bytes, not text)
        return reply.content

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

def block_log(node, path):
    """The blocks of a stopped node's block log (hashed, as their PSSZ), and what its rows are"""
    result = subprocess.run([node.executable, node.dir, '--dump-state', path, '--dump-dbs', '3'],
                            check=True, timeout=120, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    m = re.search(r'block-log rows=(\d+) compressed=(\d+) row-bytes=(\d+) block-bytes=(\d+)', result.stderr)
    with open(path, 'rb') as f:
        return (hashlib.sha256(f.read()).hexdigest(), tuple(int(x) for x in m.groups()))

def rows_hash(node, path):
    """A hash of the rows of a stopped node's block log, as they are stored"""
    result = subprocess.run([node.executable, node.dir, '--dump-state', path, '--dump-dbs', '3'],
                            check=True, timeout=120, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    return re.search(r'rows-sha256=([0-9a-f]+)', result.stderr).group(1)

def log_lines(node, pattern):
    with node.log() as f:
        return [m for m in (re.search(pattern, line) for line in f) if m]

def accepted(node):
    """When each block was accepted (seconds of the day), and how long it took to validate (ms), by id"""
    out = {}
    took = None
    with node.log() as f:
        for line in f:
            m = re.search(r'Validated block: \d+ transactions, ([0-9.]+) ms', line)
            if m:
                took = float(m.group(1))
            m = re.search(r'T(\d+):(\d+):([0-9.]+)Z\].*Accepted block ([0-9A-F]{64})', line)
            if m:
                out[m.group(4)] = (int(m.group(1)) * 3600 + int(m.group(2)) * 60 + float(m.group(3)), took)
    return out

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
    def test_block_log_is_compressed_behind_the_block_thread(self, cluster):
        # Two nodes on one chain: one compresses the rows of its block log
        # (the default), one was told not to. Same blocks, same state.
        a = cluster.make_node('a')
        # (It asks for blocks as they are, too: the blocks a node is sent
        # compressed are stored as they came whatever this option says.)
        plain = cluster.make_node(extra_args=['--block-log-compression', 'off', '--block-compression', 'off'])
        boot(a, ['Minimal', 'Explorer', 'AuthSig'])
        plain.connect(a)
        accounts = Accounts(a)
        auth = AuthSig(a)
        key = PrivateKey()
        accounts.new_account('aaaaaaa123', 'auth-any')
        time.sleep(2)
        auth.set_key('aaaaaaa123', key)
        def push(first, count):
            for i in range(first, first + count):
                a.push_action('aaaaaaa123', 'accounts', 'newAccount',
                              {'name': 'signed%s%s' % ('abcdefghij'[i // 10], 'abcdefghij'[i % 10]), 'authService': 'auth-any', 'mode': Accounts.REQUIRE_NEW},
                              keys=[key])
        push(0, 30)
        def same_head():
            deadline = time.monotonic() + 30
            while tapos_head(a) != tapos_head(plain):
                self.assertLess(time.monotonic(), deadline)
                time.sleep(0.5)
        time.sleep(3)
        same_head()

        # The node without compression stops, and starts again with it:
        # the rows it left as they were written are looked at again.
        plain.shutdown()
        (rows, compressed, row_bytes, block_bytes) = block_log(plain, os.path.join(cluster.dir, 'plain.log'))[1]
        print('BLOCK-LOG-ROWS off: %d rows, %d compressed, %d bytes of rows for %d bytes of blocks' % (rows, compressed, row_bytes, block_bytes))
        self.assertEqual(compressed, 0)
        self.assertGreater(row_bytes, block_bytes * 0.99)
        plain.extra_args = []
        plain.start()
        plain.connect(a)
        push(30, 10)
        time.sleep(3)
        same_head()
        a.shutdown()
        time.sleep(1)
        plain.shutdown()

        (ablocks, (rows, compressed, row_bytes, block_bytes)) = block_log(a, os.path.join(cluster.dir, 'a.log'))
        print('BLOCK-LOG-ROWS on: %d rows, %d compressed, %d bytes of rows for %d bytes of blocks' % (rows, compressed, row_bytes, block_bytes))
        # Every row but the last few (and the blocks that hold nothing to compress)
        self.assertLess(row_bytes, block_bytes * 0.7)
        (pblocks, (prows, pcompressed, prow_bytes, pblock_bytes)) = block_log(plain, os.path.join(cluster.dir, 'plain2.log'))
        print('BLOCK-LOG-ROWS off, then on: %d rows, %d compressed, %d bytes of rows for %d bytes of blocks' % (prows, pcompressed, prow_bytes, pblock_bytes))
        self.assertGreater(pcompressed, 0)
        # The same blocks, whatever form their rows have, and the same state
        self.assertEqual(ablocks, pblocks)
        self.assertEqual((rows, block_bytes), (prows, pblock_bytes))
        self.assertEqual(dump(a, os.path.join(cluster.dir, 'a.state')), dump(plain, os.path.join(cluster.dir, 'plain.state')))
        for (name, node) in [('on', a), ('off, then on', plain)]:
            with node.log() as f:
                for line in f:
                    m = re.search(r'Block log: (.*)$', line)
                    if m:
                        print('BLOCK-LOG %s: %s' % (name, m.group(1)))

    @testutil.psinode_test
    def test_blocks_cross_a_line_of_nodes_in_the_parts_their_producer_made(self, cluster):
        # a produces; r follows a; f follows r and never talks to a.
        a = cluster.make_node('a')
        r = cluster.make_node()
        f = cluster.make_node()
        boot(a, ['Minimal', 'Explorer', 'AuthSig'])
        r.connect(a)
        f.connect(r)
        accounts = Accounts(a)
        auth = AuthSig(a)
        key = PrivateKey()
        accounts.new_account('aaaaaaa123', 'auth-any')
        time.sleep(2)
        auth.set_key('aaaaaaa123', key)
        for i in range(SIGNED):
            a.push_action('aaaaaaa123', 'accounts', 'newAccount',
                          {'name': 'signed%s%s' % ('abcdefghij'[i // 10], 'abcdefghij'[i % 10]), 'authService': 'auth-any', 'mode': Accounts.REQUIRE_NEW},
                          keys=[key])
        deadline = time.monotonic() + 90
        while not (tapos_head(a) == tapos_head(r) == tapos_head(f)) or time.monotonic() < deadline - 85:
            self.assertLess(time.monotonic(), deadline, 'the line did not reach one head')
            time.sleep(0.5)
        # Blocks made while all three are at the head: each waits for its parts
        time.sleep(6)
        a.shutdown()
        deadline = time.monotonic() + 60
        while tapos_head(r) != tapos_head(f) or time.monotonic() < deadline - 57:
            self.assertLess(time.monotonic(), deadline, 'the follower did not reach the relay')
            time.sleep(0.5)
        r.shutdown()
        f.shutdown()

        feed = {}
        for (name, node) in [('producer', a), ('relay', r), ('follower', f)]:
            b = blocks_line(node)
            p = log_lines(node, r'Blocks in compressed parts: (\d+) sent, (\d+) received; (\d+) sends waited for the parts, (\d+) us each on average, (\d+) us the longest')[-1]
            feed[name] = (int(b.group(1)), int(b.group(2)), int(b.group(3)), int(b.group(4)), [int(x) for x in p.groups()])
            print('LINE %s: %d blocks sent in %d bytes, %d received in %d bytes; in parts %d sent, %d received; %d sends waited, %d us on average, %d us the longest'
                  % ((name,) + feed[name][:4] + tuple(feed[name][4])))
            for m in log_lines(node, r'Block log: (.*)$'):
                print('LINE-LOG %s: %s' % (name, m.group(1)))
        # Every block went in parts, and the relay passed on what it got:
        # the same blocks in the same number of bytes.
        self.assertEqual(feed['producer'][4][0], feed['producer'][0])
        self.assertEqual(feed['relay'][4][1], feed['relay'][2])
        self.assertEqual(feed['follower'][4][1], feed['follower'][2])
        self.assertEqual(feed['relay'][2:4], feed['relay'][0:2])
        self.assertEqual(feed['follower'][2:4], feed['relay'][0:2])
        # Neither compressed anything, and each wrote every row once
        for name in ('relay', 'follower'):
            node = {'relay': r, 'follower': f}[name]
            line = log_lines(node, r'Block log: (\d+) rows written as they are .* the worker compressed (\d+) in .*; (\d+) rows written once as they came')[-1]
            self.assertEqual((int(line.group(1)), int(line.group(2))), (0, 0), name)
            self.assertEqual(int(line.group(3)), feed[name][2], name)

        (ablocks, arows) = block_log(a, os.path.join(cluster.dir, 'a.log'))
        (rblocks, rrows) = block_log(r, os.path.join(cluster.dir, 'r.log'))
        (fblocks, frows) = block_log(f, os.path.join(cluster.dir, 'f.log'))
        print('LINE-ROWS producer %s relay %s follower %s' % (arows, rrows, frows))
        # One chain of blocks, and the relay's and the follower's rows are
        # the same bytes: the parts their producer made.
        self.assertEqual(ablocks, rblocks)
        self.assertEqual(rblocks, fblocks)
        self.assertEqual(rows_hash(r, os.path.join(cluster.dir, 'r2.log')), rows_hash(f, os.path.join(cluster.dir, 'f2.log')))
        self.assertLess(rrows[2], rrows[3] * 0.7)
        self.assertEqual(dump(a, os.path.join(cluster.dir, 'a.state')), dump(f, os.path.join(cluster.dir, 'f.state')))
        self.assertEqual(dump(r, os.path.join(cluster.dir, 'r.state')), dump(f, os.path.join(cluster.dir, 'f.state')))

        # From the relay's head to the follower's, for the blocks both took
        # while they were at the head (the last ones)
        (at_r, at_f) = (accepted(r), accepted(f))
        hops = [(at_f[i][0] - at_r[i][0], at_f[i][1]) for i in at_r if i in at_f]
        live = [h for h in hops if 0 <= h[0] < 0.9][-8:]
        if live:
            print('LINE-HOP relay to follower, %d blocks: %.1f ms from accepted to accepted on average, of which %.1f ms the follower validating'
                  % (len(live), 1000 * sum(h[0] for h in live) / len(live), sum(h[1] for h in live) / len(live)))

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
