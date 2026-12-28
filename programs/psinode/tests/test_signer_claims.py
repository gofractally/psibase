#!/usr/bin/python

# What the tests' own signer (psinode.py, API.sign_transaction) puts in a
# transaction's claim: the hash of the code that checks the key, all 32
# bytes, read from the node's GET /common/checkers when it signs
# (doc/consensus/claims-build.md, 3.4 and H.2).
#
# No node is started: the node here is two canned answers, the head a
# signer reads (doc/consensus/vectors/signed-transaction.json) and the list
# of checkers (doc/consensus/vectors/checkers.json). No key is made: the
# key is a public key's bytes and a signature that is the digest it was
# given, so that what was signed can be read back.
#
# And what the same library puts in a PRODUCER's claim (set_producers,
# register_candidates): the hash that list gives for the checker account
# of the key's type, for a key the node's call for its keys answered. There
# the node is three more canned answers: the producers' query, the proof
# of a key, and a record of the actions pushed.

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

# verify-k1, verify-r1 and verify-384, each with code of its own
THREE = CHECKERS['the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes']
# What the reader says of each list the file has it refuse, by the case's
# name (the file's `why` is for a person and is not compared)
REFUSED_FOR = {
    'one byte short': 'its 119 bytes are no whole number of 40-byte entries',
    'one byte more': 'its 121 bytes are no whole number of 40-byte entries',
    '8 bytes more (an account and no hash)': 'its 128 bytes are no whole number of 40-byte entries',
    'a hash of 32 zero bytes': 'the hash it gives `verify-r1` is 32 zero bytes, which name no code',
    'the same account twice': 'it lists `verify-r1` twice',
    'the same account twice, with another hash': 'it lists `verify-r1` twice',
}
K1_CODE = bytes.fromhex('93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476')
R1_CODE = bytes.fromhex('98a79e4eef215b729d0f5543a5ac04394766dd44f1ead41ac172840218ec8211')
# (made up) it begins as K1_CODE does and goes on with other bytes
BR1_CODE = K1_CODE[:8] + bytes(range(1, 25))

K1_ALGORITHM = bytes.fromhex('301006072a8648ce3d020106052b8104000a')
R1_ALGORITHM = bytes.fromhex('301306072a8648ce3d020106082a8648ce3d030107')

def spki(algorithm, point):
    return bytes([0x30, len(algorithm) + 3 + len(point)]) + algorithm + bytes([0x03, len(point) + 1, 0x00]) + point

def entry(account, code_hash):
    '''One entry of the list: the account's number, then the hash'''
    return psibase.AccountNumber.parse(account).value.to_bytes(8, 'little') + code_hash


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


class JsonReply(Reply):
    def __init__(self, status_code, value):
        super().__init__(status_code, json.dumps(value).encode(), 'application/json')
    def json(self):
        return json.loads(self.content)


def seat(account, code=None, key=b''):
    '''A producer as the producers' query answers it: bytes are lists of numbers; no key is 32 zero bytes and no bytes'''
    return {'account': account, 'keyVerifier': list(code or bytes(32)), 'key': list(key)}


class ProducersNode(Node):
    '''A Node that answers the producers' query with the set it was given, proves the keys it holds, and keeps the actions pushed'''
    # The members the query service's schema has for the set in force and
    # a pending one (packages/system/Producers/query-service): a query
    # that asks any other is refused, as the service refuses it
    SCHEMA = {'network', 'bft', 'needed', 'maxProducers', 'producers', 'account', 'keyVerifier', 'keyId', 'key', 'pending', 'sinceBlock'}
    def __init__(self, checkers, seats, holds=()):
        super().__init__(checkers)
        self.network = {'bft': False, 'needed': 1, 'producers': seats, 'pending': None}
        self.holds = [key.hex() for key in holds]
        self.proved = []
        self.pushed = []
    def ask_producers(self, query, token=None):
        unknown = sorted(set(re.findall(r'[A-Za-z]+', query)) - self.SCHEMA)
        if unknown:
            raise psinode.GraphQLError({'errors': [{'message': 'the schema has no member %s' % ', '.join(unknown)}]})
        return {'network': self.network}
    def push_action(self, sender, service, method, data, keys=[]):
        self.pushed.append((sender, service, method, data))
        return len(self.pushed)
    def request(self, method, path, service=None, **kw):
        if (method, path, service) == ('POST', '/native/admin/keys/prove', 'x-admin'):
            self.proved.append(kw['json'])
            if kw['json']['claim']['rawData'] in self.holds:
                return JsonReply(200, {'proof': 'aa55'})
            return Reply(404, b'this node holds no key for that claim', 'text/plain')
        return super().request(method, path, service, **kw)
    def did(self, method):
        return [sender for (sender, service, name, data) in self.pushed if (service, name) == ('producers', method)]


class TestProducerClaims(unittest.TestCase):
    K1 = spki(K1_ALGORITHM, b'\x02' + bytes(range(32)))
    OTHER = spki(K1_ALGORITHM, b'\x03' + bytes(range(32)))
    # A key as the node's call for its keys answers it: the word of its type, and the key
    KEY = {'service': 'verify-k1', 'rawData': K1.hex()}

    def test_a_candidates_claim_names_the_code_its_keys_checker_holds(self):
        node = ProducersNode(bytes.fromhex(THREE['packed']), [seat('a')], holds=[self.K1])
        node.set_producers(['a', {'name': 'b', 'auth': self.KEY}])
        claim = {'verifier': K1_CODE.hex(), 'rawData': self.K1.hex()}
        # The list was read from the node; the proof was asked for the claim
        # formed with it, and the candidate registers with that claim
        self.assertIn(('GET', '/common/checkers', None), node.asked)
        self.assertEqual(node.proved, [{'account': 'b', 'claim': claim}])
        self.assertIn(('b', 'producers', 'regCandidate', {'endpoint': '', 'claim': claim, 'proof': 'aa55'}), node.pushed)
        self.assertEqual(node.pushed[-1], ('a', 'producers', 'propose', {'change': {'Set': {'bft': False, 'producers': ['a', 'b']}}}))

        # The code named is what the list gives NOW for the account, whole
        node = ProducersNode(entry('verify-k1', BR1_CODE), [seat('a')], holds=[self.K1])
        node.set_producers(['a', {'name': 'b', 'auth': self.KEY}])
        self.assertEqual(node.proved[0]['claim']['verifier'], BR1_CODE.hex())

    def test_a_candidate_without_a_key_names_no_code(self):
        node = ProducersNode(b'not a list', [seat('a')])
        node.set_producers(['a', 'c'])
        no_code = {'verifier': '00' * 32, 'rawData': ''}
        self.assertIn(('c', 'producers', 'regCandidate', {'endpoint': '', 'claim': no_code, 'proof': ''}), node.pushed)
        # and no list is asked for where no producer has a key
        self.assertNotIn(('GET', '/common/checkers', None), node.asked)
        self.assertEqual(node.proved, [])

    def test_no_claim_without_the_hash(self):
        '''A chain whose list has no entry for the key's type: no claim is formed any other way, and nothing is pushed'''
        for checkers in (entry('verify-r1', R1_CODE), b''):
            node = ProducersNode(checkers, [seat('a')], holds=[self.K1])
            with self.assertRaisesRegex(Exception, r'this chain has no checker for that type of key \(its node lists no code for `verify-k1`\)'):
                node.set_producers(['a', {'name': 'b', 'auth': self.KEY}])
            self.assertEqual((node.proved, node.pushed), ([], []))

    def test_a_seat_keeps_its_key_only_under_the_same_code(self):
        '''A producer in force takes its key (takeKey) unless its seat has that key under the code the checker account holds now: all 32 bytes of the hash are compared'''
        three = bytes.fromhex(THREE['packed'])
        same = ProducersNode(three, [seat('a', K1_CODE, self.K1)], holds=[self.K1])
        same.set_producers([{'name': 'a', 'auth': self.KEY}])
        self.assertEqual(same.did('takeKey'), [])
        # code whose hash begins as that one does, and is another
        other_code = ProducersNode(three, [seat('a', BR1_CODE, self.K1)], holds=[self.K1])
        other_code.set_producers([{'name': 'a', 'auth': self.KEY}])
        self.assertEqual(other_code.did('takeKey'), ['a'])
        other_key = ProducersNode(three, [seat('a', K1_CODE, self.OTHER)], holds=[self.K1])
        other_key.set_producers([{'name': 'a', 'auth': self.KEY}])
        self.assertEqual(other_key.did('takeKey'), ['a'])
        no_key_yet = ProducersNode(three, [seat('a')], holds=[self.K1])
        no_key_yet.set_producers([{'name': 'a', 'auth': self.KEY}])
        self.assertEqual(no_key_yet.did('takeKey'), ['a'])


class TestSignerClaims(unittest.TestCase):
    def test_a_claim_names_the_code_its_checker_holds(self):
        k1 = Key(spki(K1_ALGORITHM, b'\x02' + bytes(range(32))))
        r1 = Key(spki(R1_ALGORITHM, b'\x03' + bytes(range(32, 64))))
        node = Node(bytes.fromhex(THREE['packed']))
        signed = node.sign_transaction(node.transaction(), [k1, r1])
        self.assertIsInstance(signed, SignedTransaction)
        trx = psio.from_pssz(Transaction, signed.transaction)
        # The 32 bytes that name a claim's checker are the hash's, in order
        self.assertEqual([claim.verifier for claim in trx.claims], [K1_CODE, R1_CODE])
        self.assertEqual([claim.rawData for claim in trx.claims], [k1.public, r1.public])
        # The list was read from the node for this transaction
        self.assertIn(('GET', '/common/checkers', None), node.asked)
        # The keys signed what a key signs, for the block the header names
        digest = psibase.signed_hash(bytes.fromhex(HEAD['refBlockId']), hashlib.sha256(signed.transaction).digest())
        self.assertEqual(signed.proofs, [digest, digest])
        self.assertNotEqual(trx.tapos.claimBudget, 0)

        # Asked again for the next transaction: the list is not kept
        node.checkers_reply = Reply(200, entry('verify-k1', R1_CODE), 'application/octet-stream')
        again = psio.from_pssz(Transaction, node.sign_transaction(node.transaction(), [k1]).transaction)
        self.assertEqual(again.claims[0].verifier, R1_CODE)
        self.assertEqual(node.asked.count(('GET', '/common/checkers', None)), 2)

    def test_a_chosen_checker(self):
        '''A key an account stored with another of its type's checkers names the code THAT account holds'''
        public = spki(R1_ALGORITHM, b'\x03' + bytes(range(32, 64)))
        node = Node(entry('verify-r1', R1_CODE) + entry('verify-br1', BR1_CODE))
        trx = psio.from_pssz(Transaction, node.sign_transaction(node.transaction(), [Key(public, 'verify-br1')]).transaction)
        self.assertEqual(trx.claims[0].verifier, BR1_CODE)
        trx = psio.from_pssz(Transaction, node.sign_transaction(node.transaction(), [Key(public)]).transaction)
        self.assertEqual(trx.claims[0].verifier, R1_CODE)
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

    def test_nothing_is_signed_without_the_hash(self):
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
            (Node(entry('verify-r1', R1_CODE)), r'this chain has no checker for that type of key \(its node lists no code for `verify-k1`\)'),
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
        self.assertEqual(claim, psibase.key_claim(K1_CODE, public))
        self.assertEqual(claim.verifier, K1_CODE)
        self.assertEqual(psinode.checker_of(public), 'verify-k1')

if __name__ == '__main__':
    unittest.main()
