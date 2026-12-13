#!/usr/bin/python

import time
import unittest

import predicates
import psinode
import testutil

SECRET = '5a' * 32


class TestVault(unittest.TestCase):
    @testutil.psinode_test
    def test_the_vaults_key_signs_blocks_while_the_vault_is_unlocked(self, cluster):
        '''A node's block-signing key is in its vault (rust/node/psinode/VAULT.md):
        the node holds its claim and signs with it while the vault is
        unlocked; started locked, it holds no key, produces nothing and
        still answers reads; unlocked again it is the same key and it
        produces. The vault is unlocked here the way a development node
        is, from PSINODE_DEV_VAULT_SECRET, with no passkey.'''
        name = testutil.generate_names(1)[0]
        a = cluster.make_node(name, env={'PSINODE_DEV_VAULT_SECRET': SECRET})
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'})

        def claims():
            with a.get('/native/admin/keys', service='x-admin') as reply:
                reply.raise_for_status()
                return reply.json()

        held = claims()
        self.assertEqual(len(held), 1, held)
        claim = held[0]
        self.assertEqual(claim['service'], psinode.verifier_for_key_type('secp256r1'))
        # The key is nowhere in the node's config file
        with open(a.dir + '/config') as f:
            self.assertNotIn('key', [line.split('=')[0].strip() for line in f])

        # A key the node is asked to make (the admin page's set-up) is
        # that key: no other is made, and none goes to the config file
        with a.post('/native/admin/keys', service='x-admin', json={'service': claim['service']}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), [claim])
        self.assertEqual(claims(), [claim])
        with open(a.dir + '/config') as f:
            self.assertNotIn('key', [line.split('=')[0].strip() for line in f])

        # The producer signs with it from here on: the node proves the key
        # to register it, and its blocks are accepted with it
        a.set_producers([{'name': name, 'auth': claim}])
        a.wait(predicates.new_block())
        a.wait(predicates.new_block())
        with a.get('/native/admin/keys', service='x-admin') as reply:
            self.assertEqual(reply.json(), [claim])
        signed = a.get_block_header()['blockNum']

        # Started locked: no key, no blocks, reads answered
        a.shutdown()
        del a.env['PSINODE_DEV_VAULT_SECRET']
        a.start()
        self.assertEqual(claims(), [])
        head = a.get_block_header()['blockNum']
        self.assertGreaterEqual(head, signed)
        time.sleep(4)
        self.assertEqual(a.get_block_header()['blockNum'], head)
        self.assertEqual(a.get_producers(), ([name], []))

        # Another secret does not unlock it: the node says so and stops
        a.shutdown()
        a.env['PSINODE_DEV_VAULT_SECRET'] = '5b' * 32
        with self.assertRaises(Exception):
            a.start()
        a.shutdown(force=True)

        # Nor is it taken on a node that listens beyond this machine: a
        # secret in the environment is for development and tests only
        a.env['PSINODE_DEV_VAULT_SECRET'] = SECRET
        a.listen = ['0.0.0.0:0']
        with self.assertRaises(Exception):
            a.start()
        a.shutdown(force=True)
        with a.log() as f:
            self.assertIn('refused on a node that listens beyond this machine', f.read())
        a.listen = []
        # nor on one that has a name others resolve, though it listens
        # here alone (a node behind a reverse proxy)
        a.extra_args = ['--host', 'node.example.com']
        with self.assertRaises(Exception):
            a.start()
        a.shutdown(force=True)
        with a.log() as f:
            self.assertIn('refused on a node whose host is node.example.com', f.read())
        a.extra_args = []

        # Unlocked again: the same key, and the chain goes on
        a.env['PSINODE_DEV_VAULT_SECRET'] = SECRET
        a.start()
        self.assertEqual(claims(), [claim])
        a.wait(predicates.new_block())
        self.assertGreater(a.get_block_header()['blockNum'], head)


if __name__ == '__main__':
    testutil.main()
