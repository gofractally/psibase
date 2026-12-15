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
        packed = bytes.fromhex('1C000000FF2C8F9E317BA2D90000000000C00B16E3C2389ED10D538B1C0000000000')
        self.assertEqual(psio.to_pssz(action), packed)
        text = psio.to_ijson(psio.from_pssz(Action, packed))
        self.assertEqual(text, '{"sender":"#d9a27b319e8f2c00+255","service":"ink","method":"#8b530dd19e38c2e3","rawData":"0000"}')
        self.assertEqual(psio.to_pssz(psio.from_ijson(Action, text)), packed)

    def test_invalid_method(self):
        for text in ("#bad", "#0000000000000000", "foo-bar", "a" * 257):
            with self.assertRaises(ValueError):
                Action('alice', 'ink', text, '0000')

    def test_transaction(self):
        tapos = {"expiration": "1970-01-01T00:00:00Z", "refBlockSuffix": 0, "refBlockIndex": 0, "flags": 0}
        trx = Transaction(tapos, [Action('alice', 'ink', 'foo', '0000')], [{"service": "verify-k1", "rawData": "02030405"}])
        self.assertEqual(psio.to_pssz(trx).hex().upper(),
                         '17000000000000000000000000000000000000170000003D00000004000000'
                         '1C00000000000000008F17090000000000C00B160000000000B0290C1C0000000000'
                         '040000000C0000000000FA8F55E487710C00000002030405')
        self.assertEqual(trx.claims, [Claim('verify-k1', bytes.fromhex('02030405'))])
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
