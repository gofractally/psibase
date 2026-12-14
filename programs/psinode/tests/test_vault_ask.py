#!/usr/bin/python

import os
import struct
import unittest
from zipfile import ZipFile

import testutil
from predicates import *
from psinode import TransactionError
from services import XAdmin

# doc/consensus/host-api.md, section 17: the request `spki` of the name
# `host`, the reply of a node that has no vault, and the reply to bytes that
# are no request. A reply is: error (optional text), text, bytes, file, flag.
REQUEST = bytes.fromhex(
    '1c0000001c00000020000000240000002400000024000000240000002400000073706b69686f7374')
NO_VAULT = bytes.fromhex(
    '11000000110000002b0000002b0000002b0000000001746865206e6f646520686173206e6f207661756c7420796574')
NOT_A_REQUEST = bytes.fromhex(
    '11000000110000002c0000002c0000002c00000000016e6f742061207265717565737420746f20746865207661756c74')


def package():
    return os.path.join(testutil.test_packages(), 'XVaultAsk.psi')


def request(method, name='host', passphrase='', text='', data=b'', file=b'', entropy=b''):
    '''A packed request: seven members, each from the offset given for it
    (counted from behind the first four bytes) to the next one's'''
    members = [method.encode(), name.encode(), passphrase.encode(), text.encode(), data, file, entropy]
    offsets, at = [], 4 * len(members)
    for member in members:
        offsets.append(at)
        at += len(member)
    return struct.pack('<8I', 4 * len(members), *offsets) + b''.join(members)


def reply(error=None):
    '''A packed reply that holds nothing, or nothing but an error'''
    said = b'\x00' if error is None else b'\x01' + error.encode()
    end = 17 + len(said)
    return struct.pack('<5I', 17, 17, end, end, end) + b'\x00' + said


def parts(packed):
    '''The members of a packed reply: error (None or text), text, bytes,
    file, flag'''
    _, error, text, data, file = struct.unpack('<5I', packed[:20])
    body = packed[4:]
    said = body[error:text]
    return {'error': None if said == b'\x00' else said[1:].decode(), 'text': body[text:data],
            'bytes': body[data:file], 'file': body[file:], 'flag': packed[20]}


class TestVault(unittest.TestCase):
    def ask(self, node, request):
        '''What the node's vault answers x-vaultask for these bytes'''
        with node.post('/ask', service='x-vaultask', data=request,
                       headers={'Content-Type': 'application/octet-stream'}) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            # What the call returns is the size of its result
            self.assertEqual(reply.headers['X-Vault-Returned'], str(len(reply.content)))
            return reply.content

    @testutil.psinode_test
    def test_a_node_local_service_asks_the_nodes_vault(self, cluster):
        '''A node-local service hands the node a packed request and reads the
        packed reply as the call's result; the call does not fail, whatever
        is asked. (A test node: its vault is unlocked. A node that has no
        vault answers only x-admin, so no service of it is ever asked; what
        the vault says then is the vault's own test.)'''
        (a,) = cluster.complete(*testutil.generate_names(1))
        XAdmin(a).install(package())

        self.assertEqual(request('spki'), REQUEST)
        self.assertEqual(reply('the node has no vault yet'), NO_VAULT)
        self.assertEqual(reply('not a request to the vault'), NOT_A_REQUEST)

        # The service's own key `host`: made at the first ask, the same after
        key = parts(self.ask(a, REQUEST))
        self.assertEqual((key['error'], key['text'], key['file'], key['flag']), (None, b'', b'', 0))
        self.assertGreater(len(key['bytes']), 64)
        self.assertEqual(parts(self.ask(a, REQUEST)), key)
        # Whether the vault is unlocked; the other members do not matter
        self.assertEqual(parts(self.ask(a, request('unlocked')))['flag'], 1)
        self.assertEqual(parts(self.ask(a, request('unlocked', 'n', 'p', 't', b'd', b'f', b'e')))['flag'], 1)
        # A signature of a digest is r and s; what is no digest is refused
        signed = parts(self.ask(a, request('sign', data=bytes(range(32)))))
        self.assertEqual((signed['error'], len(signed['bytes'])), (None, 64))
        self.assertEqual(parts(self.ask(a, request('sign', data=b'12345')))['error'], 'a digest is 32 bytes')
        self.assertEqual(len(parts(self.ask(a, request('mac', data=b'abc')))['bytes']), 32)
        # A secret nobody set
        nothing = parts(self.ask(a, request('secret')))
        self.assertEqual((nothing['error'], nothing['bytes'], nothing['flag']), (None, b'', 0))
        # A name that is no name
        for method in ('spki', 'sign', 'mac', 'epoch'):
            said = parts(self.ask(a, request(method, 'No Name!', data=bytes(32))))
            self.assertIn('is not a name in the vault', said['error'] or '', method)
        # What is not a service's to ask is told that, by the method's
        # name: an admin's methods, those of the vault module that the node
        # does not give a service, and what is no method at all
        for method in ('public', 'seal', 'open', 'app-sign', 'app-decap', 'challenge', 'unlock',
                       'state', 'lock', 'approve', 'remove-admin', 'set-secret', 'remove-secret',
                       'import', 'export', 'prepare', 'activate', 'account-key', 'sign-as-accounts',
                       'no such method', '', 'UNLOCKED', 'unlocked ', '\u00e9\u00e8', 'm' * 300):
            self.assertEqual(self.ask(a, request(method)),
                             reply(method + ' is not a method a service may ask of the vault'), method)

        # Bytes that are no request are told that, and the call does not
        # fail either: no bytes, three bytes, a reply, the request without
        # its last byte, a text that is not UTF-8, an offset before the one
        # before it
        for garbage in (b'', bytes([1, 2, 3]), NO_VAULT, REQUEST[:-1],
                        REQUEST[:32] + b'\xff' + REQUEST[33:],
                        REQUEST[:16] + bytes.fromhex('20000000') + REQUEST[20:]):
            self.assertEqual(self.ask(a, garbage), NOT_A_REQUEST, garbage.hex())
        self.assertEqual(NOT_A_REQUEST[-26:], b'not a request to the vault')

    @testutil.psinode_test
    def test_a_service_of_a_chain_cannot_import_the_vault(self, cluster):
        '''The import is a node-local service's only. Code that imports it
        is refused when a transaction stores it, as code is that imports a
        function the node does not have: so no service of a chain ever
        reaches the call (and the node's own refusals of one that does are
        never seen by a service: a node-local service runs in subjective
        execution only).'''
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())

        with ZipFile(package()) as contents:
            code = contents.read('service/x-vaultask.wasm')
        with self.assertRaises(TransactionError) as refused:
            a.push_action(a.producer, 'setcode', 'setCode',
                          {'service': a.producer, 'vmType': 0, 'vmVersion': 0, 'code': code.hex().upper()})
        self.assertIn('imports env.vault, which is not a host function', str(refused.exception))


if __name__ == '__main__':
    testutil.main()
