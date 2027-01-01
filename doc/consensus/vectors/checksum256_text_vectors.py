#!/usr/bin/env python3
"""The text of a 32-byte hash (`Checksum256`, gofractally/psibase#3610), and the maker of the
vector file beside it:

    checksum256-text.json   values (their 32 bytes, the text written for them, further texts
                            read as them) and texts that are no value

    checksum256_text_vectors.py OUTPUT_DIRECTORY

The rule: a hash is written as 64 hex digits, two for each byte in the bytes' order, the
letters as capitals. It is read from exactly 64 hex digits, a letter in either case. Any other
text is no value.

It writes and reads the text by itself (it imports no node's code and no hex function of the
library), so that the file is a further reading of the rule, not a copy of one implementation.
The bytes are given as numbers: the file does not rest on a second hex rule. Every text that is
no value is stated by hand, and the reader below must refuse each before the file is written.

Python 3, standard library only.
"""
import hashlib
import json
import os
import re
import sys

FILE = "checksum256-text.json"

SIZE = 32
WRITTEN = "0123456789ABCDEF"
VALUE = {**{digit: number for number, digit in enumerate(WRITTEN)},
         **{digit: number + 10 for number, digit in enumerate("abcdef")}}


def written(data):
    """The text of 32 bytes."""
    assert len(data) == SIZE
    return "".join(WRITTEN[byte >> 4] + WRITTEN[byte & 15] for byte in data)


def read(text):
    """The 32 bytes of a text, or None where the text is no value."""
    if len(text) != 2 * SIZE or any(character not in VALUE for character in text):
        return None
    return bytes(VALUE[text[at]] << 4 | VALUE[text[at + 1]] for at in range(0, 2 * SIZE, 2))


def alternate(text):
    """The text with its letters in lower and upper case by turns, the first one lower."""
    out, lower = [], True
    for character in text:
        if character.isalpha():
            out.append(character.lower() if lower else character.upper())
            lower = not lower
        else:
            out.append(character)
    return "".join(out)


# The value of the leaf tests of both libraries (libraries/psibase/common/tests/leaf_types.cpp,
# `digest<32>()`): byte i is 0xf0 + 7 i, modulo 256.
LEAF_TESTS = bytes((0xf0 + 7 * i) & 0xff for i in range(SIZE))

VALUES = [
    ("zero", bytes(SIZE)),
    ("every bit set", bytes([0xff]) * SIZE),
    ("every digit, in its order", bytes.fromhex("0123456789abcdef") * 4),
    ("digits that are no letters", bytes([0x10, 0x32, 0x54, 0x76, 0x98, 0x07, 0x29, 0x41]) * 4),
    ("letters only", bytes([0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0xaf, 0xfa]) * 4),
    ("a one in the first byte", bytes([1]) + bytes(SIZE - 1)),
    ("a one in the last byte", bytes(SIZE - 1) + bytes([1])),
    ("the SHA-256 of no bytes", hashlib.sha256(b"").digest()),
    ("the value of the leaf tests", LEAF_TESTS),
]

GOOD = written(LEAF_TESTS)

# Texts that are no value, each stated by hand.
REFUSED = [
    ("no text", ""),
    ("62 digits (31 bytes)", GOOD[2:]),
    ("63 digits", GOOD[1:]),
    ("65 digits", GOOD + "0"),
    ("66 digits (33 bytes)", GOOD + "00"),
    ("128 digits (two hashes)", GOOD + GOOD),
    ("a letter after F in place of the first digit", "G" + GOOD[1:]),
    ("a letter after f in place of the last digit", GOOD[:-1] + "g"),
    ("0x before the 64 digits", "0x" + GOOD),
    ("0x in place of the first two digits", "0x" + GOOD[2:]),
    ("a space before the 64 digits", " " + GOOD),
    ("a space after the 64 digits", GOOD + " "),
    ("a space in place of the first digit", " " + GOOD[1:]),
    ("a space in place of the last digit", GOOD[:-1] + " "),
    ("a line end after the 64 digits", GOOD + "\n"),
    ("a line end in place of the last digit", GOOD[:-1] + "\n"),
    ("a plus sign in place of the first digit", "+" + GOOD[1:]),
    ("a minus sign in place of the first digit", "-" + GOOD[1:]),
    ("a colon between the bytes", ":".join(GOOD[at:at + 2] for at in range(0, 2 * SIZE, 2))),
    ("a full-width digit as the last of 64 characters", GOOD[:-1] + "\uff10"),
    ("a full-width digit after 61 digits: 64 bytes of UTF-8", GOOD[:61] + "\uff10"),
    ("an Arabic-Indic digit after 62 digits: 64 bytes of UTF-8", GOOD[:62] + "\u0660"),
    ("a NUL after 32 of the 64 digits", GOOD[:32] + "\x00" + GOOD[32:]),
    ("a NUL in place of the 33rd digit", GOOD[:32] + "\x00" + GOOD[33:]),
    ("a NUL after the 64 digits", GOOD + "\x00"),
    ("a tab before the 64 digits", "\t" + GOOD),
    ("a tab after 32 of the 64 digits", GOOD[:32] + "\t" + GOOD[32:]),
    ("a tab after the 64 digits", GOOD + "\t"),
    ("a carriage return before the 64 digits", "\r" + GOOD),
    ("a carriage return after 32 of the 64 digits", GOOD[:32] + "\r" + GOOD[32:]),
    ("a carriage return after the 64 digits", GOOD + "\r"),
    ("a line end before the 64 digits", "\n" + GOOD),
    ("a line end after 32 of the 64 digits", GOOD[:32] + "\n" + GOOD[32:]),
    ("0X before the 64 digits", "0X" + GOOD),
    ("0X in place of the first two digits", "0X" + GOOD[2:]),
]


def collapse_numbers(text):
    """A list of numbers on one line."""
    return re.sub(r"\[\n\s+((?:\d+,\n\s+)*\d+)\n\s+\]",
                  lambda found: "[" + ", ".join(re.split(r",\n\s+", found.group(1))) + "]",
                  text)


def checksum256_text_file():
    values = []
    for name, data in VALUES:
        text = written(data)
        reads = [other for other in dict.fromkeys([text.lower(), alternate(text)])
                 if other != text]
        for one in [text] + reads:
            assert read(one) == data, (name, one)
        values.append({"name": name, "bytes": list(data), "text": text, "reads": reads})
    assert len({value["text"] for value in values}) == len(values)

    refused = []
    for name, text in REFUSED:
        assert read(text) is None, name
        refused.append({"name": name, "text": text})
    assert len({one["text"] for one in refused}) == len(refused)

    return {
        "version": 1,
        "_": "The text of a 32-byte hash (the type Checksum256; gofractally/psibase#3610), "
             "wherever a hash is written as text: JSON, GraphQL, an argument in text. Written "
             "by checksum256_text_vectors.py, beside. values: `bytes` are the 32 bytes, as "
             "numbers; a writer gives `text` for them (64 hex digits, two for each byte in "
             "the bytes' order, the letters as capitals); a reader gives `bytes` for `text` "
             "and for every text of `reads` (the same digits with their letters in lower "
             "case, and in both cases by turns). refused: texts that are no value, which "
             "every reader refuses; no reader shortens, pads, trims or skips. The packed "
             "form and the key are the 32 bytes themselves and are not this file's.",
        "values": values,
        "refused": refused,
    }


def main():
    out_dir = sys.argv[1]
    text = collapse_numbers(json.dumps(checksum256_text_file(), indent=1)) + "\n"
    with open(os.path.join(out_dir, FILE), "wb") as f:
        f.write(text.encode("ascii"))


if __name__ == "__main__":
    main()
