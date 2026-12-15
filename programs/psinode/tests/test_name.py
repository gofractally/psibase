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
            text = base if expected < (1 << 63) else f"#{expected:016x}"
            for sub in (range(256) if base else [0]):
                suffix = f"+{sub}" if sub else ""
                self.assertEqual(name.account_to_number(base + suffix), expected + sub)
                self.assertEqual(name.account_to_number(text + suffix), expected + sub)
                self.assertEqual(name.number_to_account(expected + sub), text + suffix)
        for invalid in ("a+0", "a+256", "a+01", "a+-1", "a--b", "-a", "a-", "a" * 25,
                        "#0000000000000000", "#8000000000000001"):
            with self.assertRaises(name.InvalidName):
                name.account_to_number(invalid)

        for number, text in [
            (1, "#0000000000000000+1"),
            (256, "#0000000000000100"),
            (0x09178f0000000107, "#09178f0000000100+7"),
            ((1 << 63) - 1, "#7fffffffffffff00+255"),
        ]:
            self.assertEqual(name.number_to_account(number), text)
            self.assertEqual(name.account_to_number(text), number)
        for spelled in ("#09178f0000000000", "#09178f0000000000+7"):
            with self.assertRaises(name.InvalidName):
                name.account_to_number(spelled)

    def test_method(self):
        self.assertEqual(psio.method_to_number(""), 0)
        self.assertEqual(psio.number_to_method(0), "")
        self.assertEqual(psio.method_to_number("a"), 32783)
        self.assertEqual(psio.number_to_method(32783), "a")
        self.assertEqual(psio.method_to_number("b"), 196)
        self.assertEqual(psio.number_to_method(196), "b")
        self.assertEqual(psio.method_to_number("c"), 32884)
        self.assertEqual(psio.number_to_method(32884), "c")
        self.assertEqual(psio.method_to_number("spiderman"), 311625498215)
        self.assertEqual(psio.number_to_method(311625498215), "spiderman")
        self.assertEqual(psio.method_to_number("anthonystark"), 50913722085663764)
        self.assertEqual(psio.number_to_method(50913722085663764), "anthonystark")
        self.assertEqual(psio.method_to_number("natasharomanoff"), 6905860632893337981)
        self.assertEqual(psio.method_to_number("#psaoryoiluhlrpyn"), 6905860632893337981)
        self.assertEqual(psio.number_to_method(6905860632893337981), "#psaoryoiluhlrpyn")
        self.assertEqual(psio.method_to_number("NATASHAROMANOFF"), 679355919866582572)
        self.assertEqual(psio.method_to_number("abcdefghijklmnopqrstuvwxyz"), 2393445670689189432)
        # psio::compress_name: a name that does not decode back from its
        # compressed number is hashed; a digit or '_' is the letter of its
        # symbol; text that names no method is 0.
        for text, number in [
                ("checkFirstAuth", 0xcd29c38cde224f8e), ("cpu_min_unit", 0x13fb233a1d98cbd8),
                ("frozenAccounts", 0x27303f52c1c094da), ("get_resources", 0xd5137f98107c0181),
                ("getSymbolType", 0xd55df3070b8758eb), ("regEvIdx", 0x413db64868a8ec0f),
                ("removeCallback", 0x978d530fdfe275cb), ("rowsBySecondary", 0x83a92f4d480665a6),
                ("create_request", 0xf997f22d796b5e2b), ("set_paid_occ", 0x15d82d05366fa15c),
                ("Transfer", 0xce42aab641), ("grryhn4d3x0", 0x1077e590319b98c2),
                ("#abc", 0), ("#eeeeeeeeeeeeeeee", 0), ("x--b", 0)]:
            self.assertEqual(psio.method_to_number(text), number, text)
        self.assertEqual(psio.number_to_method(0xd55df3070b8758eb), "#hmlnslheseoypnnp")

if __name__ == '__main__':
    unittest.main()
