#!/usr/bin/python

import unittest
import name
import psio

class TestName(unittest.TestCase):
    def test_account(self):
        self.assertEqual(name.account_to_number(""), 0)
        self.assertEqual(name.number_to_account(0), "")
        self.assertEqual(name.account_to_number("a"), 331048532879956736)
        self.assertEqual(name.number_to_account(331048532879956736), "a")
        self.assertEqual(name.account_to_number("b"), 364153386167952384)
        self.assertEqual(name.number_to_account(364153386167952384), "b")
        self.assertEqual(name.account_to_number("c"), 397258239455948032)
        self.assertEqual(name.number_to_account(397258239455948032), "c")
        self.assertEqual(name.account_to_number("abc123"), 342084831226198272)
        self.assertEqual(name.number_to_account(342084831226198272), "abc123")
        self.assertEqual(name.account_to_number("spiderman"), 950660654012764416)
        self.assertEqual(name.number_to_account(950660654012764416), "spiderman")
        self.assertEqual(name.account_to_number("a+0"), 331048532879956736)
        self.assertEqual(name.account_to_number("a+42"), 331048532879956736 + 42)
        self.assertEqual(name.number_to_account(331048532879956736 + 42), "a+42")
        self.assertEqual(name.account_to_number("a+9"), 331048532879956736 + 9)
        self.assertEqual(name.number_to_account(331048532879956736 + 9), "a+9")
        self.assertEqual(name.account_to_number("a+90"), 331048532879956736 + 90)
        self.assertEqual(name.number_to_account(331048532879956736 + 90), "a+90")
        self.assertEqual(name.account_to_number("spiderman+255"), 950660654012764416 + 255)
        self.assertEqual(name.number_to_account(950660654012764416 + 255), "spiderman+255")
    def test_method(self):
        self.assertEqual(psio.method_to_number(""), 0)
        self.assertEqual(psio.number_to_method(0), "")
        for text, number in [
                ("a", 0x0004000000000000),
                ("b", 0x02cc000000000000),
                ("c", 0x0430000000000000),
                ("abc123", 0x000e482e49e10800),
                ("spiderman", 0x20569e3aaa800000),
                ("brucewayne", 0x038b22411f2d4000),
                ("anthonystark", 0x0186a0bcd9a78000),
                ("natasharomanoff", 0xded68ba823f6317d),
                ("NATASHAROMANOFF", 0xded68ba823f6317d),
                ("abcdefghijklmnopqrstuvwxyz", 0xa1373a280ea02e38),
                ("getSymbolType", 0x481ed021d9a00000),
                ("closeP2P", 0x05bb9c7c6c000000),
                ("checkFirstAuth", 0x33e09fe300000000),
                ("cpu_min_unit", 0x065ce7ad621c0000),
                ("regEvIdx", 0x1c9a4d8ae1f00000),
                ("get_resources", 0x4809f40000000000),
                ("removeCallback", 0x667aa3061b000000),
                ("frozenAccounts", 0x4741b20000000000),
                ("rowsBySecondary", 0x1db9603a1b9df3bb),
                ("create_request", 0x3aa96b0000000000),
                ("set_paid_occ", 0x6dcbc650c1e080c0),
                ("Transfer", 0x77e0000000000000),
                ("grryhn4d3x0", 0x8b530dd19e38c2e3),
                ("setMaxServicesPerTransaction", 0x6ddae86449f1db80),
                ("setPublicKeyWithRecoveryPartner", 0x6ddec9da1b10380a),
                ("#abc", 0), ("#0123456789abcdef", 0), ("x--b", 0)]:
            self.assertEqual(psio.method_to_number(text), number, text)
            if number:
                rendered = psio.number_to_method(number)
                self.assertEqual(psio.method_to_number(rendered), number)
                if not psio.is_hash_name(number):
                    self.assertEqual(rendered, text.lower())
        self.assertEqual(psio.number_to_method(0xd1a24054a986cd32), "#d1a24054a986cd32")

if __name__ == '__main__':
    unittest.main()
