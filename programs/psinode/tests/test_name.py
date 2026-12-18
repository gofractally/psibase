#!/usr/bin/python

import unittest
import name
import psio

class TestName(unittest.TestCase):
    def test_account(self):
        for base, expected in [
            ("", 0),
            ("a", 0x0300000000000000),
            ("b", 0x59c0000000000000),
            ("c", 0x4a40000000000000),
            ("abc123", 0x0c13948400000000),
            ("alice", 0x09178f0000000000),
            ("spiderman", 0x2c998346a4000000),
            ("abcdefghijk", 0xa1be8b7143eea400),
            ("0123456789abcdefghijklmn", 0xd9a27b319e8f2c00),
        ]:
            text = base if expected < (1 << 63) else "#" + "".join("abcdefghijklmnopqrstuvwxyz234567"[(expected >> (60 - 5 * i)) & 31] for i in range(13))
            for sub in (range(256) if base else [0]):
                suffix = f"+{sub}" if sub else ""
                self.assertEqual(name.account_to_number(base + suffix), expected + sub)
                self.assertEqual(name.account_to_number(text + suffix), expected + sub)
                self.assertEqual(name.number_to_account(expected + sub), text + suffix)
        for invalid in ("a+0", "a+256", "a+01", "a+-1", "a--b", "-a", "a-", "a" * 25,
                        "#aaaaaaaaaaaaa", "#iaaaaaaaaaaab"):
            with self.assertRaises(name.InvalidName):
                name.account_to_number(invalid)

        for number, text in [
            (1, "#aaaaaaaaaaaaa+1"),
            (256, "#aaaaaaaaaaaia"),
            (0x09178f0000000107, "#asf4paaaaaaia+7"),
            ((1 << 63) - 1, "#h7777777777ya+255"),
        ]:
            self.assertEqual(name.number_to_account(number), text)
            self.assertEqual(name.account_to_number(text), number)
        for spelled in ("#asf4paaaaaaaa", "#asf4paaaaaaaa+7"):
            with self.assertRaises(name.InvalidName):
                name.account_to_number(spelled)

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
