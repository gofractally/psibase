#!/usr/bin/python

import os
import time
import unittest

import predicates
import psinode
import testutil


# What the C++ node does not have, each with why. The parts of the tests
# below that are about one of these are not run against the C++ node, and
# the run says so by name; everything else is.
CPP_NODE_HAS_NOT = {
    'a locked vault':
        "the C++ node has a vault only as a test node (--insecure-test-mode; TestVault.hpp). "
        "Started without the option it has no vault that could be locked: it is the node it "
        "always was, with the keys of its configuration. The vault a passkey unlocks is the "
        "Rust node's",
    "the Rust node's refusal of plain HTTP on a port":
        "outside test mode the rule for a C++ node that listens on TCP is AdminLogin's "
        "(a passkey or the means to enrol one; test_admin_login.py), in its own words, not "
        "the Rust node's \"nothing is served over plain HTTP on a port\"",
}


def cpp_node_has_not(node, what):
    '''Whether `node` is the C++ node, which does not have `what`
    (CPP_NODE_HAS_NOT); if so, said once in the run's output.'''
    if 'psinode-rs' in os.path.basename(node.executable):
        return False
    print('C++ node, not checked (%s): %s' % (what, CPP_NODE_HAS_NOT[what]), flush=True)
    return True


class TestVault(unittest.TestCase):
    @testutil.psinode_test
    def test_the_vaults_key_signs_blocks_while_the_vault_is_unlocked(self, cluster):
        '''A node's block-signing key is in its vault (rust/node/psinode/VAULT.md):
        the node holds the key and signs with it while the vault is
        unlocked; started locked, it holds no key, produces nothing and
        answers only x-admin's host; unlocked again it is the same key and it
        produces. The vault is unlocked here the way a development node
        is, with --insecure-test-mode and no passkey.'''
        name = testutil.generate_names(1)[0]
        a = cluster.make_node(name)
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'})

        def held_keys():
            with a.get('/native/admin/keys', service='x-admin') as reply:
                reply.raise_for_status()
                return reply.json()

        held = held_keys()
        self.assertEqual(len(held), 1, held)
        # (a key as the node answers it: the word of its type, and its
        # bytes. It names no code; set_producers forms the claim)
        key = held[0]
        self.assertEqual(key['service'], psinode.verifier_for_key_type('secp256r1'))
        # The key is nowhere in the node's config file
        with open(a.dir + '/config') as f:
            self.assertNotIn('key', [line.split('=')[0].strip() for line in f])

        # A key the node is asked to make (the admin page's set-up) is
        # that key: no other is made, and none goes to the config file
        with a.post('/native/admin/keys', service='x-admin', json={'service': key['service']}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), [key])
        self.assertEqual(held_keys(), [key])
        with open(a.dir + '/config') as f:
            self.assertNotIn('key', [line.split('=')[0].strip() for line in f])

        # The producer signs with it from here on: the node proves the key
        # to register it, and its blocks are accepted with it
        a.set_producers([{'name': name, 'auth': key}])
        a.wait(predicates.new_block())
        a.wait(predicates.new_block())
        with a.get('/native/admin/keys', service='x-admin') as reply:
            self.assertEqual(reply.json(), [key])
        signed = a.get_block_header()['blockNum']

        cpp = cpp_node_has_not(a, 'a locked vault')
        if not cpp:
            # Started locked: the node has no key, and does nothing but answer
            # x-admin's host (VAULT.md, sections 8 and 10)
            a.shutdown()
            a.insecure_test_mode = False
            a.start()
            # (Its socket is nobody's way in: an admin route is refused, and
            # so is a request to stop the node. The fault: a node that is not
            # a test node stopped, or read, by whoever reaches its socket.)
            with a.get('/native/admin/keys', service='x-admin') as reply:
                self.assertEqual(reply.status_code, 401)
            with a.post('/shutdown', service='x-admin', json={'force': False}) as reply:
                self.assertEqual(reply.status_code, 401)
            time.sleep(1)
            self.assertIsNone(a.child.poll())
            for service in ('transact', 'common-api', None):
                with a.get('/common/tapos/head', service=service) as reply:
                    self.assertEqual(reply.status_code, 503)
                    self.assertEqual(reply.text, "The node has no key yet: an admin signs in at x-admin to unlock the node's vault")
            # A browser that asks for the node's own front page is sent to
            # x-admin's, where an admin signs in; the answer is not remembered
            with a.get('/', headers={'Accept': 'text/html'}, allow_redirects=False) as reply:
                self.assertEqual(reply.status_code, 302)
                self.assertRegex(reply.headers['Location'], r'^https?://x-admin\.[^/]+/$')
                self.assertEqual(reply.headers['Cache-Control'], 'no-store')
            # (an app's page is not the node's front page)
            with a.get('/', service='transact', headers={'Accept': 'text/html'}, allow_redirects=False) as reply:
                self.assertEqual(reply.status_code, 503)
            with a.log() as f:
                self.assertIn("Until then the node answers only x-admin's host", f.read())
            time.sleep(4)

        # The variable that unlocked a test node before the option is
        # refused by name: a script that still sets it is told
        a.shutdown()
        a.env['PSINODE_DEV_VAULT_SECRET'] = '5a' * 32
        with self.assertRaises(Exception):
            a.start()
        a.shutdown(force=True)
        with a.log() as f:
            self.assertIn('PSINODE_DEV_VAULT_SECRET is not read any more: a test node is started with --insecure-test-mode', f.read())
        del a.env['PSINODE_DEV_VAULT_SECRET']

        # The option is not taken on a node that listens beyond this
        # machine: it is for development and tests only
        a.insecure_test_mode = True
        a.listen = ['0.0.0.0:0']
        with self.assertRaises(Exception):
            a.start()
        a.shutdown(force=True)
        with a.log() as f:
            self.assertIn('refused on a node that listens beyond this machine', f.read())
        if not cpp_node_has_not(a, "the Rust node's refusal of plain HTTP on a port"):
            # and without the option such a node does not start either: nothing
            # is served over plain HTTP on a port, on this machine's own address
            # either
            a.insecure_test_mode = False
            with self.assertRaises(Exception):
                a.start()
            a.shutdown(force=True)
            with a.log() as f:
                self.assertIn('nothing is served over plain HTTP on a port', f.read())
            a.listen = ['127.0.0.1:0']
            with self.assertRaises(Exception):
                a.start()
            a.shutdown(force=True)
            with a.log() as f:
                self.assertIn('listen = 127.0.0.1:0: nothing is served over plain HTTP on a port', f.read())
        a.insecure_test_mode = True
        a.listen = []
        # nor on one that has a name others resolve, though it listens
        # here alone (a node behind a reverse proxy)
        a.extra_args = ['--host', 'node.example.com']
        with self.assertRaises(Exception):
            a.start()
        a.shutdown(force=True)
        with a.log() as f:
            self.assertIn('refused on a node whose host is node.example.com', f.read())
        # (a name under lvh.me is this machine's, as one under .localhost)
        a.extra_args = ['--host', 'chain.lvh.me']
        a.start()
        a.shutdown()
        a.extra_args = []

        # Unlocked again: the same key, and the chain goes on
        a.start()
        self.assertEqual(held_keys(), [key])
        # (nothing was produced while it was locked; the C++ node was not)
        if not cpp:
            self.assertLessEqual(a.get_block_header()['blockNum'], signed + 3)
        a.wait(predicates.new_block())
        self.assertGreater(a.get_block_header()['blockNum'], signed)

    @testutil.psinode_test
    def test_a_node_without_its_key_connects_to_nobody(self, cluster):
        '''Every node has a key and does nothing until it has it (VAULT.md,
        section 8): a node that follows, started with its vault locked,
        does not connect to the peer of its configuration and takes no
        block; started unlocked it connects and follows.'''
        (a, b) = cluster.complete(*testutil.generate_names(2))
        if cpp_node_has_not(a, 'a locked vault'):
            self.skipTest('the C++ node has no locked vault: ' + CPP_NODE_HAS_NOT['a locked vault'])
        a.boot(packages=['Minimal', 'Explorer'])
        b.wait(predicates.new_block())
        b.shutdown()

        b.insecure_test_mode = False
        b.extra_args = ['--peer', a.socketpath]
        b.start()
        time.sleep(5)
        with b.get('/common/tapos/head') as reply:
            self.assertEqual(reply.status_code, 503)
        with a.get('/peers', service='x-peers') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), [])
        b.shutdown()
        with b.log() as f:
            self.assertIn('Peer connections: 0 made, 0 ended', f.read().rsplit('Until then the node answers only', 1)[1])

        b.insecure_test_mode = True
        b.start()
        a.wait(predicates.new_block())
        b.wait(predicates.irreversible(a.get_block_header()['blockNum']))


if __name__ == '__main__':
    testutil.main()
