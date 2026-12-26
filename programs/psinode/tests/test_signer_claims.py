#!/usr/bin/python

# What the tests' own signer (psinode.py, API.sign_transaction) puts in a
# transaction's claim: the ID of the code that checks the key, read from
# the node's GET /common/checkers when it signs, never the checker
# account's number (doc/consensus/claims-build.md, 3.4).
#
# No node is started: the node here is two canned answers, the head a
# signer reads (doc/consensus/vectors/signed-transaction.json) and the list
# of checkers (doc/consensus/vectors/checkers.json). No key is made: the
# key is a public key's bytes and a signature that is the digest it was
# given, so that what was signed can be read back.

import hashlib
import json
import pathlib
import re
import unittest

import psio

import psibase
import psinode
from psibase import Action, SignedTransaction, Transaction

VECTORS = pathlib.Path(__file__).parent / '../../../doc/consensus/vectors'
with open(VECTORS / 'signed-transaction.json') as f:
    HEAD = json.load(f)['signingHead'][0]
with open(VECTORS / 'checkers.json') as f:
    CHECKERS = {case['name']: case for case in json.load(f)['cases']}

# verify-k1, verify-r1 and verify-384, each with an id of its own
THREE = CHECKERS['the default checker of each key type (verify-k1, verify-r1, verify-384) with the three ids']
# What the reader says of each list the file has it refuse, by the case's
# name (the file's `why` is for a person and is not compared)
REFUSED_FOR = {
    'one byte short': 'its 47 bytes are no whole number of 16-byte entries',
    'one byte more': 'its 49 bytes are no whole number of 16-byte entries',
    '8 bytes more (half an entry)': 'its 56 bytes are no whole number of 16-byte entries',
    'an id of 8 zero bytes': 'the id it gives `verify-r1` is 8 zero bytes, which name no code',
    'the same account twice': 'it lists `verify-r1` twice',
    'the same account twice, with another id': 'it lists `verify-r1` twice',
}
K1_ID = bytes.fromhex('93a44bbb96c75121')
R1_ID = bytes.fromhex('98a79e4eef215b72')
BR1_ID = bytes.fromhex('0102030405060708')

K1_ALGORITHM = bytes.fromhex('301006072a8648ce3d020106052b8104000a')
R1_ALGORITHM = bytes.fromhex('301306072a8648ce3d020106082a8648ce3d030107')

def spki(algorithm, point):
    return bytes([0x30, len(algorithm) + 3 + len(point)]) + algorithm + bytes([0x03, len(point) + 1, 0x00]) + point

def entry(account, code_id):
    '''One entry of the list: the account's number, then the id'''
    return psibase.AccountNumber.parse(account).value.to_bytes(8, 'little') + code_id


class Key:
    '''What sign_transaction asks of a key: its public key, the checker an
    account chose for it (None: the default of its type) and a signature
    over a digest. The signature here is the digest itself.'''
    def __init__(self, public, verifier=None):
        self.public = public
        self.verifier = verifier
    def spki_der(self):
        return self.public
    def sign_prehashed(self, digest):
        return bytes(digest)


class Reply:
    def __init__(self, status_code, content, content_type):
        self.status_code = status_code
        self.content = content
        self.text = content.decode('utf-8', 'replace')
        self.headers = {} if content_type is None else {'Content-Type': content_type}
    def __enter__(self):
        return self
    def __exit__(self, *args):
        return False


class Node(psinode.API):
    '''An API whose GET is answered here; whatever else is asked is a failure of the test'''
    def __init__(self, checkers, status=200, content_type='application/octet-stream'):
        super().__init__('http://psibase.localhost/')
        self.checkers_reply = Reply(status, checkers, content_type)
        self.asked = []
    def request(self, method, path, service=None, **kw):
        self.asked.append((method, path, service))
        if (method, service) == ('GET', None) and path == '/common/tapos/head':
            return Reply(200, bytes.fromhex(HEAD['packed']), 'application/octet-stream')
        if (method, service) == ('GET', None) and path == '/common/checkers':
            return self.checkers_reply
        raise AssertionError('the signer asked the node for %s %s (%s)' % (method, path, service))

    def transaction(self):
        '''A transaction whose header names the block the canned head names'''
        tapos = {"expiration": "2027-01-15T08:00:05Z", "flags": 0,
                 "refBlockIndex": HEAD['refBlockIndex'], "claimBudget": 0}
        return Transaction(tapos, [Action('alice', 'ink', 'foo', '0000')], [])


class TestSignerClaims(unittest.TestCase):
    def test_a_claim_names_the_code_its_checker_holds(self):
        k1 = Key(spki(K1_ALGORITHM, b'\x02' + bytes(range(32))))
        r1 = Key(spki(R1_ALGORITHM, b'\x03' + bytes(range(32, 64))))
        node = Node(bytes.fromhex(THREE['packed']))
        signed = node.sign_transaction(node.transaction(), [k1, r1])
        self.assertIsInstance(signed, SignedTransaction)
        trx = psio.from_pssz(Transaction, signed.transaction)
        # The 8 bytes that name a claim's checker are the id's, in order
        self.assertEqual([claim.service.value.to_bytes(8, 'little') for claim in trx.claims], [K1_ID, R1_ID])
        self.assertEqual([claim.rawData for claim in trx.claims], [k1.public, r1.public])
        # and are not the checker account's number
        for claim, account in zip(trx.claims, ('verify-k1', 'verify-r1')):
            self.assertNotEqual(claim.service, psibase.AccountNumber.parse(account))
        # The list was read from the node for this transaction
        self.assertIn(('GET', '/common/checkers', None), node.asked)
        # The keys signed what a key signs, for the block the header names
        digest = psibase.signed_hash(bytes.fromhex(HEAD['refBlockId']), hashlib.sha256(signed.transaction).digest())
        self.assertEqual(signed.proofs, [digest, digest])
        self.assertNotEqual(trx.tapos.claimBudget, 0)

        # Asked again for the next transaction: the list is not kept
        node.checkers_reply = Reply(200, entry('verify-k1', R1_ID), 'application/octet-stream')
        again = psio.from_pssz(Transaction, node.sign_transaction(node.transaction(), [k1]).transaction)
        self.assertEqual(again.claims[0].service.value.to_bytes(8, 'little'), R1_ID)
        self.assertEqual(node.asked.count(('GET', '/common/checkers', None)), 2)

    def test_a_chosen_checker(self):
        '''A key an account stored with another of its type's checkers names the code THAT account holds'''
        public = spki(R1_ALGORITHM, b'\x03' + bytes(range(32, 64)))
        node = Node(entry('verify-r1', R1_ID) + entry('verify-br1', BR1_ID))
        trx = psio.from_pssz(Transaction, node.sign_transaction(node.transaction(), [Key(public, 'verify-br1')]).transaction)
        self.assertEqual(trx.claims[0].service.value.to_bytes(8, 'little'), BR1_ID)
        trx = psio.from_pssz(Transaction, node.sign_transaction(node.transaction(), [Key(public)]).transaction)
        self.assertEqual(trx.claims[0].service.value.to_bytes(8, 'little'), R1_ID)
        # A checker of another type of key is refused whatever the list says
        with self.assertRaisesRegex(Exception, 'verify-k1 does not verify this kind of key'):
            node.sign_transaction(node.transaction(), [Key(public, 'verify-k1')])

    def test_no_keys_no_list(self):
        '''A transaction with no key to sign it asks the node for no list and has no claim'''
        node = Node(b'not a list')
        for keys in ([], None):
            signed = node.sign_transaction(node.transaction(), keys)
            self.assertEqual(psio.from_pssz(Transaction, signed.transaction).claims, [])
            self.assertEqual(signed.proofs, [])
        self.assertNotIn(('GET', '/common/checkers', None), node.asked)

    def test_nothing_is_signed_without_the_id(self):
        '''No list, a list that is refused, or a list without the key's checker: no claim is formed any other way'''
        k1 = Key(spki(K1_ALGORITHM, b'\x02' + bytes(range(32))))
        no_list = "the node's /common/checkers does not give the checkers of this chain's keys"
        refused = [case for case in CHECKERS.values() if case['outcome'] == 'refused']
        self.assertGreaterEqual(len(refused), 6)
        self.assertEqual(sorted(REFUSED_FOR), sorted(case['name'] for case in refused))
        # A list that is refused is refused FOR ITS OWN REASON, and the signer says which
        nodes = [(Node(bytes.fromhex(case['packed'])), no_list + r' \(' + re.escape(REFUSED_FOR[case['name']]) + r'\)$') for case in refused] + [
            (Node(b'Not found', status=404, content_type='text/plain'), no_list + r' \(HTTP 404: Not found\)'),
            (Node(bytes.fromhex(THREE['packed']), content_type='text/html'), no_list + r' \(its reply is text/html, not application/octet-stream\)'),
            (Node(bytes.fromhex(THREE['packed']), content_type=None), no_list + r' \(its reply is of no stated type, not application/octet-stream\)'),
            # The chain has checkers, and none for this type of key
            (Node(entry('verify-r1', R1_ID)), r'this chain has no checker for that type of key \(its node lists no code for `verify-k1`\)'),
            # The chain has no checker at all: the empty list is an answer
            (Node(b''), r'this chain has no checker for that type of key'),
        ]
        for (node, words) in nodes:
            with self.subTest(words=words, list=node.checkers_reply.content.hex()):
                with self.assertRaisesRegex(Exception, words):
                    node.sign_transaction(node.transaction(), [k1])
        # Bytes that are no public key of a known type have no checker
        with self.assertRaisesRegex(Exception, 'No verifier accepts this key'):
            node = Node(bytes.fromhex(THREE['packed']))
            node.sign_transaction(node.transaction(), [Key(b'\x30\x03\x02\x01\x00')])

    def test_key_claim(self):
        held = psibase.unpack_checkers(bytes.fromhex(THREE['packed']))
        public = spki(K1_ALGORITHM, b'\x04' + bytes(64))
        claim = psinode.key_claim(held, public)
        self.assertEqual(claim, psibase.key_claim(K1_ID, public))
        self.assertEqual(psinode.checker_of(public), 'verify-k1')

if __name__ == '__main__':
    unittest.main()
