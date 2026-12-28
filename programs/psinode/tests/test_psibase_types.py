#!/usr/bin/python

import hashlib
import json
import pathlib
import unittest
import psio
from psibase import Action, Claim, ServiceSchema, SignedTransaction, Transaction

class TestPsibaseTypes(unittest.TestCase):
    def test_action(self):
        packed = '1C00000000000000008F17090000000000C00B160000000000B0290C1C0000000000'
        self.assertEqual(psio.to_pssz(Action('alice', 'ink', 'foo', '0000')).hex().upper(), packed)
        self.assertEqual(psio.to_pssz(Action('alice', 'ink', 'foo', rawData=b'\0\0')).hex().upper(), packed)
        self.assertEqual(psio.to_ijson(psio.from_pssz(Action, bytes.fromhex(packed))),
                         '{"sender":"alice","service":"ink","method":"foo","rawData":"0000"}')
    def test_hashed_sender_and_method(self):
        action = Action('0123456789abcdefghijklmn+255', 'ink', 'grryhn4d3x0', '0000')
        packed = bytes.fromhex('1C000000FFBDFAF8857030910000000000C00B16F621E4E80AE80BE61C0000000000')
        self.assertEqual(psio.to_pssz(action), packed)
        text = psio.to_ijson(psio.from_pssz(Action, packed))
        self.assertEqual(text, '{"sender":"#jcmdqqx4pvpia+255","service":"ink","method":"#omc7ibluoiipw","rawData":"0000"}')
        self.assertEqual(psio.to_pssz(psio.from_ijson(Action, text)), packed)

    def test_invalid_method(self):
        for text in ("#bad", "#0000000000000000", "foo-bar", "a" * 257):
            with self.assertRaises(ValueError):
                Action('alice', 'ink', text, '0000')

    def test_transaction(self):
        tapos = {"expiration": "1970-01-01T00:00:00Z", "flags": 0, "refBlockIndex": 0, "claimBudget": 0}
        # A claim names the code that checks it by the 32 bytes of the code's hash
        code = '93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476'
        trx = Transaction(tapos, [Action('alice', 'ink', 'foo', '0000')], [{"verifier": code, "rawData": "02030405"}])
        self.assertEqual(psio.to_pssz(trx).hex().upper(),
                         '1500000000000000000000000000000000150000003B00000004000000'
                         '1C00000000000000008F17090000000000C00B160000000000B0290C1C0000000000'
                         '0400000024000000' + code.upper() + '2400000002030405')
        self.assertEqual(trx.claims, [Claim(code, bytes.fromhex('02030405'))])
        self.assertEqual(trx.claims[0].verifier, bytes.fromhex(code))
        # What is not 32 bytes names no code and is no claim: an account's
        # name, an account's number, a hash cut short or with a byte more
        for not_a_hash in ("verify-k1", "0000fa8f55e48771", code[:16], code[:62], code + '00', ''):
            with self.subTest(not_a_hash):
                with self.assertRaises(ValueError):
                    Transaction(tapos, [], [{"verifier": not_a_hash, "rawData": "02030405"}])
    def test_cpp_transactions(self):
        '''The transactions of the C++ fixture: their bytes, their id and their text are read and written alike'''
        fixture = pathlib.Path(__file__).parent / '../../../libraries/psibase/common/tests/rust-twins.json'
        with open(fixture) as f:
            transactions = json.load(f)['transactions']
        self.assertGreater(len(transactions), 0)
        for expected in transactions:
            with self.subTest(expected['name']):
                packed = bytes.fromhex(expected['signed'])
                signed = psio.from_pssz(SignedTransaction, packed)
                self.assertEqual(psio.to_pssz(signed), packed)
                self.assertEqual(hashlib.sha256(signed.transaction).hexdigest(), expected['id'])
                trx = psio.from_pssz(Transaction, signed.transaction)
                self.assertEqual(psio.to_pssz(trx), signed.transaction)
                self.assertEqual(json.loads(psio.to_ijson(trx)), json.loads(expected['ijson'])['transaction'])
    def test_signer_helpers(self):
        '''What a key signs, the block an index names and the head a signer reads are as the vectors say; a head whose index, number and id do not agree is refused'''
        import psibase
        with open(pathlib.Path(__file__).parent / '../../../doc/consensus/vectors/signed-transaction.json') as f:
            vectors = json.load(f)
        self.assertGreaterEqual(len(vectors['transactions']), 6)
        for c in vectors['transactions']:
            with self.subTest(c['name']):
                self.assertEqual(psibase.signed_hash(bytes.fromhex(c['blockId']), bytes.fromhex(c['id'])).hex(), c['signedHash'])
        self.assertGreaterEqual(len(vectors['namedBlock']), 100)
        for c in vectors['namedBlock']:
            with self.subTest(head=c['head'], index=c['refBlockIndex']):
                self.assertEqual(psibase.named_block(c['head'], c['refBlockIndex']), c['names'])
        self.assertGreaterEqual(len(vectors['signingHead']), 2)
        for c in vectors['signingHead']:
            with self.subTest(c['name']):
                packed = bytes.fromhex(c['packed'])
                head = psibase.unpack_signing_head(packed)
                for member in ('headNum', 'refBlockIndex', 'refBlockNum', 'isFinal'):
                    self.assertEqual(head[member], c[member])
                self.assertEqual(head['headTime'], int(c['headTime']))
                self.assertEqual(head['refBlockId'].hex(), c['refBlockId'])
                self.assertEqual(head['claimGasLimit'], int(c['claimGasLimit']))
                self.assertEqual(head['claimGasSetup'], int(c['claimGasSetup']))
                # (byte 13 is the index, 14 the number's lowest byte, 18 to 21 the id's first four)
                for at in (13, 14, 18, 21):
                    changed = bytearray(packed)
                    changed[at] ^= 1
                    with self.assertRaises(ValueError):
                        psibase.unpack_signing_head(bytes(changed))
                # (a byte of the id past its number is not the signer's to judge)
                changed = bytearray(packed)
                changed[22] ^= 1
                self.assertEqual(psibase.unpack_signing_head(bytes(changed))['refBlockNum'], c['refBlockNum'])
    def test_signing_head_cases(self):
        '''A head that gained a member is read as the format says: the member is passed over where it is present, the head of today is read where it is absent, and bytes in the fixed part that are not offsets are no head (the cases every reader of a head shares, gofractally/psibase#3481)'''
        import psibase
        with open(pathlib.Path(__file__).parent / '../../../doc/consensus/vectors/signing-head.json') as f:
            cases = json.load(f)['cases']
        # A refused case is refused FOR ITS OWN REASON, by the case's name; an accepted one is
        # named here too. A case the file gains has to be given its place here.
        accepted = ['an added member is present', 'an added member is absent']
        refused_for = {
            'four bytes more in the fixed part that are not offsets':
                'not a packed SigningHead: 71 bytes (pssz: invalid record payload offset)',
        }
        self.assertEqual([c['name'] for c in cases], accepted + list(refused_for))
        for c in cases:
            with self.subTest(c['name']):
                packed = bytes.fromhex(c['packed'])
                if c['outcome'] == 'refused':
                    with self.assertRaises(ValueError) as refused:
                        psibase.unpack_signing_head(packed)
                    self.assertEqual(str(refused.exception), refused_for[c['name']])
                    continue
                self.assertEqual(c['outcome'], 'accepted')
                self.assertIn(c['name'], accepted)
                # The eight members the case gives, and nothing of a member it gained
                self.assertEqual(psibase.unpack_signing_head(packed), {
                    'headNum': c['headNum'], 'headTime': int(c['headTime']),
                    'refBlockIndex': c['refBlockIndex'], 'refBlockNum': c['refBlockNum'],
                    'refBlockId': bytes.fromhex(c['refBlockId']), 'isFinal': c['isFinal'],
                    'claimGasLimit': int(c['claimGasLimit']), 'claimGasSetup': int(c['claimGasSetup']),
                })
    def test_checkers(self):
        '''What a node answers GET /common/checkers is read as the vectors say: taken whole or refused whole. A claim made from a hash has the hash's 32 bytes, in order, where it names its checker'''
        import psibase
        vectors = pathlib.Path(__file__).parent / '../../../doc/consensus/vectors'
        with open(vectors / 'checkers.json') as f:
            cases = json.load(f)['cases']
        self.assertGreaterEqual(len([c for c in cases if c['outcome'] == 'accepted']), 5)
        self.assertGreaterEqual(len([c for c in cases if c['outcome'] == 'refused']), 6)
        # A refused answer is refused FOR ITS OWN REASON: what the reader says of each, by the
        # case's name (the file's `why` is for a person and is not compared). A refused case
        # the file gains has to be given its reason here.
        refused_for = {
            'one byte short': 'its 119 bytes are no whole number of 40-byte entries',
            'one byte more': 'its 121 bytes are no whole number of 40-byte entries',
            '8 bytes more (an account and no hash)': 'its 128 bytes are no whole number of 40-byte entries',
            'a hash of 32 zero bytes': 'the hash it gives `verify-r1` is 32 zero bytes, which name no code',
            'the same account twice': 'it lists `verify-r1` twice',
            'the same account twice, with another hash': 'it lists `verify-r1` twice',
        }
        self.assertEqual(sorted(refused_for), sorted(c['name'] for c in cases if c['outcome'] == 'refused'))
        for c in cases:
            with self.subTest(c['name']):
                packed = bytes.fromhex(c['packed'])
                if c['outcome'] == 'refused':
                    with self.assertRaises(ValueError) as refused:
                        psibase.unpack_checkers(packed)
                    self.assertEqual(str(refused.exception), refused_for[c['name']])
                    continue
                self.assertEqual(c['outcome'], 'accepted')
                held = psibase.unpack_checkers(packed)
                # (a dict keeps the answer's order)
                self.assertEqual([(str(account.value), code_hash.hex()) for (account, code_hash) in held.items()],
                                 [(e['account'], e['codeHash']) for e in c['entries']])
        # The accounts are the checkers' own: read by name. (The case is taken by ITS name,
        # not by where it stands in the file.)
        three = {c['name']: c for c in cases}['the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes']
        held = psibase.unpack_checkers(bytes.fromhex(three['packed']))
        self.assertEqual([str(account) for account in held], ['verify-k1', 'verify-r1', 'verify-384'])
        self.assertEqual(held[psibase.AccountNumber.parse('verify-r1')].hex(),
                         '98a79e4eef215b729d0f5543a5ac04394766dd44f1ead41ac172840218ec8211')

        with open(vectors / 'code-hash.json') as f:
            entries = json.load(f)['entry']['cases']
        self.assertGreater(len(entries), 0)
        for c in entries:
            with self.subTest(c['name']):
                claim = psibase.key_claim(bytes.fromhex(c['codeHash']), bytes.fromhex(c['rawData']))
                self.assertEqual(claim.verifier.hex(), c['codeHash'])
                self.assertEqual(claim.rawData.hex(), c['rawData'])
                # A packed claim holds the hash's 32 bytes as they are, and is
                # the claim the vector's arguments hold
                packed = psio.to_pssz(claim).hex()
                self.assertEqual(packed, '24000000' + c['codeHash'] + '24000000' + c['rawData'])
                self.assertIn(packed, c['args'])
        whole = bytes.fromhex(entries[0]['codeHash'])
        for not_a_hash in (bytes(32), whole[:8], whole[:31], whole + b'\x00', b''):
            with self.subTest(not_a_hash.hex()):
                with self.assertRaisesRegex(ValueError, "^a code's hash is 32 bytes that are not all zero$"):
                    psibase.key_claim(not_a_hash, b'\x02\x03')
    def test_action_arguments(self):
        '''Arguments are packed with the schema of the service: by name, by position, names as text'''
        document = {
            "service": "svc",
            "types": {"package": {"name": "", "version": "", "attributes": []}, "interfaces": [], "worlds": [], "uses": [],
                      "types": [
                          {"name": "@0", "type": {"value": {"Object": {"members": [
                              {"name": "to", "type": {"value": {"Type": {"type": "AccountNumber"}}}, "attributes": []},
                              {"name": "amount", "type": {"value": {"Type": {"type": "@2"}}}, "attributes": []}],
                              "attributes": [{"name": "tuple", "value": "named"}]}}}, "attributes": []},
                          {"name": "AccountNumber", "type": {"value": {"Custom": {"type": {"value": {"Object": {"members": [
                              {"name": "value", "type": {"value": {"Type": {"type": "@2"}}}, "attributes": []}],
                              "attributes": [{"name": "definitionWillNotChange", "value": ""}]}}}, "id": "AccountNumber"}}}, "attributes": []},
                          {"name": "@2", "type": {"value": {"Int": {"bits": 64, "isSigned": False}}}, "attributes": []}],
                      "ir_version": 1},
            "actions": {"credit": {"params": {"value": {"Type": {"type": "@0"}}}, "result": {"value": {"Type": {"type": "@2"}}}}},
            "history": {}, "merkle": {}, "database": None}
        duplicate = {**document, "actions": {**document["actions"], "Credit": document["actions"]["credit"]}}
        with self.assertRaisesRegex(ValueError, "duplicate action ID"):
            ServiceSchema(duplicate)
        credit = ServiceSchema(document).actions[psio.method_to_number('credit')]
        packed = '1000000000008F17090500000000000000'
        self.assertEqual(credit.params.json_to_pssz('{"to":"alice","amount":5}').hex().upper(), packed)
        self.assertEqual(credit.params.json_to_pssz('["alice",5]').hex().upper(), packed)
        self.assertEqual(credit.params.pssz_to_json(bytes.fromhex(packed)), '{"to":"alice","amount":5}')
        self.assertEqual(credit.result.from_pssz(bytes.fromhex('0700000000000000')), 7)

if __name__ == '__main__':
    unittest.main()
