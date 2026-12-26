#!/usr/bin/env python3
"""Reference for the row of an account's further code entries (gofractally/psibase#3374, native
table 34) and the generator of the vector file beside it:

    code-entries.json   the key; the packed row; what a row is held to, in which order and in
                        which words; and what the check says of every near neighbour of
                        four rows

    code_entries_vectors.py OUTPUT_DIRECTORY

It packs and reads the row by itself (it imports neither node's library), so that the file is a
further reading of the rule, not a copy of one implementation. Every case states its outcome
by hand; the reader below must agree with each before the file is written.
"""
import json
import os
import struct
import sys

# ---------------------------------------------------------------------------------------------
# The rule
# ---------------------------------------------------------------------------------------------

TABLE = 34            # the native table, two bytes of a key, most significant first
INDEX = 0             # the table's one index, one byte of a key
SITE_KIND = 1         # the kind of the entry that names the folder of an app's pages
ENTRY_CAP = 255       # the most bytes an entry packs to, stated on the type: the size before
                      # an entry's fixed part is ONE byte for as long as this is at most 255
ROW_FIXED = 12        # the row's fixed part: the account (8) and the place of the entries (4)
ENTRY_FIXED = 33      # an entry's fixed part: the kind (1) and the hash (32)
MAX_ENTRIES = 255     # one of every kind there is but 0
MAX_PACKED = 16 + 38 * MAX_ENTRIES

FORMAT = "CodeEntriesRow has invalid format"
KEY = "CodeEntriesRow has incorrect key"
NO_ACCOUNT = "CodeEntriesRow is of an account whose primary is 0, which is no account"
NO_ENTRY = "CodeEntriesRow has no entry: an account with no entry has no row"
KIND_ZERO = "CodeEntriesRow has an entry of kind 0: an account's own program is in its code row"
ZERO_HASH = "CodeEntriesRow has an entry whose hash is all zeros"
NOT_RISING = "CodeEntriesRow's kinds do not strictly rise"

# The numbers of two accounts (account-names.json)
ALICE = 655149500968468480      # 0x09178f0000000000
BOB = 6655686930555994112       # 0x5c5dc00000000000


def u32(n):
    return struct.pack("<I", n)


def primary_of(account):
    """The primary of an account: its number with the last byte made zero. The last byte numbers
    the accounts of one primary (0 for the primary itself), so the accounts whose primary is 0
    are 0 and 1 to 255."""
    return account & ~0xFF


def key_of(account, table=TABLE):
    """The key of an account's row: the table, the index, the account, each most significant
    byte first: 11 bytes."""
    return struct.pack(">HBQ", table, INDEX, account)


def pack(account, entries):
    """The row packed. Its own size of its fixed part (4 bytes: a row has no stated cap), the
    account (8, least significant byte first), the place of the entries counted from the start
    of the fixed part (4: they follow it, so 12). Then the list: a place for each entry (4
    bytes each, counted from the list's start), and each entry: the size of its fixed part (ONE
    byte, 33), its kind (1) and its hash (32). No entry: nothing follows the fixed part."""
    places = b"".join(u32(4 * len(entries) + 34 * i) for i in range(len(entries)))
    body = b"".join(bytes([ENTRY_FIXED, kind]) + digest for kind, digest in entries)
    return u32(ROW_FIXED) + struct.pack("<Q", account) + u32(ROW_FIXED) + places + body


def read(value):
    """(account, entries) where `value` is EXACTLY the packing of a row, else None. A row
    packs in one way only, so this takes the bytes `pack` writes and no others: nothing longer
    than the longest row, no member this reader does not know, no byte too many or too few."""
    if len(value) > MAX_PACKED or len(value) < 16:
        return None
    if value[0:4] != u32(ROW_FIXED) or value[12:16] != u32(ROW_FIXED):
        return None
    account = struct.unpack("<Q", value[4:12])[0]
    rest = value[16:]
    if len(rest) % 38 != 0:
        return None
    count = len(rest) // 38
    entries = []
    for i in range(count):
        if rest[4 * i:4 * i + 4] != u32(4 * count + 34 * i):
            return None
        entry = rest[4 * count + 34 * i:4 * count + 34 * (i + 1)]
        if entry[0] != ENTRY_FIXED:
            return None
        entries.append((entry[1], entry[2:34]))
    return account, entries


def check(key, value):
    """None where `value` under `key` is a row in canonical form, else the words of the first
    rule it breaks, in the order the rules are looked at: the format; the key; the account
    (one whose primary is 0 is no account); that there is an entry; and then ENTRY BY ENTRY, in
    the row's order, of each entry its kind 0, its hash of zeros, and its kind against the kind
    of the entry before it."""
    row = read(value)
    if row is None:
        return FORMAT
    account, entries = row
    if key != key_of(account):
        return KEY
    if primary_of(account) == 0:
        return NO_ACCOUNT
    if not entries:
        return NO_ENTRY
    before = 0
    for kind, digest in entries:
        if kind == 0:
            return KIND_ZERO
        if digest == bytes(32):
            return ZERO_HASH
        if kind <= before:
            return NOT_RISING
        before = kind
    return None


def read_skipping(value):
    """(account, entries) as a reader takes them that skips what it does not know: the row's
    fixed part may be longer than 12 bytes and an entry's longer than 33, and what follows the
    known members is passed over. Only for the cases with a member more: it shows that such a
    reader takes them, which is why the check must not be built on one."""
    fixed = struct.unpack("<I", value[0:4])[0]
    account = struct.unpack("<Q", value[4:12])[0]
    start = 4 + struct.unpack("<I", value[12:16])[0]
    # (a member after `entries` has its own place after the entries' place)
    end = 4 + struct.unpack("<I", value[16:20])[0] if fixed > ROW_FIXED else len(value)
    rest = value[start:end]
    entries = []
    if rest:
        count = struct.unpack("<I", rest[0:4])[0] // 4
        places = [struct.unpack("<I", rest[4 * i:4 * i + 4])[0] for i in range(count)]
        for at in places:
            entries.append((rest[at + 1], rest[at + 2:at + 34]))
    return account, entries


# ---------------------------------------------------------------------------------------------
# The cases
# ---------------------------------------------------------------------------------------------

def h(byte):
    return bytes([byte]) * 32


def hx(b):
    return b.hex()


ONE = [(SITE_KIND, h(0xAB))]
TWO = [(SITE_KIND, h(0xAB)), (2, h(0xCD))]
ALMOST_ZERO = [(SITE_KIND, bytes(31) + b"\x01")]
EVERY_KIND = [(kind, h(kind)) for kind in range(1, 256)]

# The two rows of the design written out byte by byte, by hand.
ONE_BYTES = ("0c000000" "00000000008f1709" "0c000000" "04000000"
             "21" "01" + "ab" * 32)
TWO_BYTES = ("0c000000" "00000000008f1709" "0c000000" "08000000" "2a000000"
             "21" "01" + "ab" * 32 + "21" "02" + "cd" * 32)


def a_member_more_in_the_row(account, entries):
    """The row as a writer packs it whose row has one member more, after `entries`: one more
    place in the row's fixed part (16 bytes, not 12), and the member's byte at the end."""
    plain = pack(account, entries)
    lst = plain[16:]
    return (u32(16) + struct.pack("<Q", account) + u32(16) + u32(16 + len(lst)) + lst
            + b"\x07")


def a_member_more_in_entries(account, entries, which):
    """The row as a writer packs it whose entry has one member more, after `hash`, in the
    entries numbered in `which`: such an entry's fixed part is 34 bytes (the place of the
    member, one byte), and the member's byte follows it: 36 bytes, not 34."""
    bodies = []
    for i, (kind, digest) in enumerate(entries):
        if i in which:
            bodies.append(bytes([34, kind]) + digest + bytes([34, 7]))
        else:
            bodies.append(bytes([ENTRY_FIXED, kind]) + digest)
    places, at = b"", 4 * len(entries)
    for body in bodies:
        places += u32(at)
        at += len(body)
    return u32(ROW_FIXED) + struct.pack("<Q", account) + u32(ROW_FIXED) + places + b"".join(bodies)


# The row of two entries with one byte between the entries, by hand: 93 bytes. The second
# entry's place is 43, not 42, so each place is where its entry is.
GAP_BYTES = ("0c000000" "00000000008f1709" "0c000000" "08000000" "2b000000"
             "21" "01" + "ab" * 32 + "00" + "21" "02" + "cd" * 32)

# The row of two entries whose FIRST entry alone has a member more, by hand: 94 bytes.
MIXED_BYTES = ("0c000000" "00000000008f1709" "0c000000" "08000000" "2c000000"
               "22" "01" + "ab" * 32 + "22" "07"
               + "21" "02" + "cd" * 32)


def cases():
    alice, bob = key_of(ALICE), key_of(BOB)
    out = []

    def row(name, key, value, outcome, account=None, entries=None, skipping=None):
        said = check(key, value)
        assert said == outcome, (name, said, outcome)
        case = {"name": name, "key": hx(key), "value": hx(value),
                "outcome": "accepted" if outcome is None else "refused"}
        if outcome is not None:
            case["why"] = outcome
        if entries is not None:
            # the bytes are the packing of this row
            assert pack(account, entries) == value, name
            case["account"] = str(account)
            case["entries"] = [{"kind": k, "hash": hx(d)} for k, d in entries]
        if skipping is not None:
            assert read_skipping(value) == skipping, name
            case["skipping"] = {"account": str(skipping[0]),
                                "entries": [{"kind": k, "hash": hx(d)} for k, d in skipping[1]]}
        out.append(case)

    def packed(name, account, key, entries, outcome):
        row(name, key, pack(account, entries), outcome, account, entries)

    # -- rows in canonical form
    assert hx(pack(ALICE, ONE)) == ONE_BYTES and len(pack(ALICE, ONE)) == 54
    assert hx(pack(ALICE, TWO)) == TWO_BYTES and len(pack(ALICE, TWO)) == 92
    packed("one entry: the folder of the account's pages", ALICE, alice, ONE, None)
    packed("two entries", ALICE, alice, TWO, None)
    packed("kinds that are not next to each other", ALICE, alice,
           [(1, h(9)), (7, h(9)), (255, h(1))], None)
    packed("two kinds with one hash", ALICE, alice, [(1, h(0xAB)), (2, h(0xAB))], None)
    packed("a hash with one byte that is not zero", ALICE, alice, ALMOST_ZERO, None)
    packed("another account's row under its own key", BOB, bob, [(7, h(1))], None)
    assert len(pack(ALICE, EVERY_KIND)) == MAX_PACKED == 9706
    packed("every kind there is: the longest row", ALICE, alice, EVERY_KIND, None)

    # -- the format
    two = pack(ALICE, TWO)
    row("no bytes", alice, b"", FORMAT)
    row("other bytes", alice, b"junk", FORMAT)
    row("one byte more", alice, two + b"\x00", FORMAT)
    row("one byte short", alice, two[:-1], FORMAT)
    row("a member more in the row, after the entries", alice,
        a_member_more_in_the_row(ALICE, TWO), FORMAT, skipping=(ALICE, TWO))
    row("a member more in each entry, after the hash", alice,
        a_member_more_in_entries(ALICE, TWO, {0, 1}), FORMAT, skipping=(ALICE, TWO))
    mixed = a_member_more_in_entries(ALICE, TWO, {0})
    assert hx(mixed) == MIXED_BYTES and len(mixed) == 94
    row("a member more in the first entry only, among entries without", alice, mixed, FORMAT,
        skipping=(ALICE, TWO))
    row("a member more in the one entry of a row", alice,
        a_member_more_in_entries(ALICE, ONE, {0}), FORMAT, skipping=(ALICE, ONE))
    too_many = EVERY_KIND + [(255, h(1))]
    long = pack(ALICE, too_many)
    assert len(long) == MAX_PACKED + 38
    out.append({"name": "256 entries that pack well: longer than the longest row, refused "
                        "before any rule is looked at (decoded, it would break the order)",
                "key": hx(alice), "value": hx(long), "outcome": "refused", "why": FORMAT,
                "account": str(ALICE),
                "entries": [{"kind": k, "hash": hx(d)} for k, d in too_many]})
    assert check(alice, long) == FORMAT
    packed("255 entries, as long as the longest row, the last kind twice: looked into", ALICE,
           alice, EVERY_KIND[1:] + [(255, h(1))], NOT_RISING)
    # Two changes at once, which no one byte changed reaches (`sweep`): each is a row whose
    # places agree with its bytes, and neither is what packing writes.
    gap = (u32(ROW_FIXED) + struct.pack("<Q", ALICE) + u32(ROW_FIXED) + u32(8) + u32(43)
           + bytes([ENTRY_FIXED, 1]) + h(0xAB) + b"\x00" + bytes([ENTRY_FIXED, 2]) + h(0xCD))
    assert hx(gap) == GAP_BYTES and len(gap) == 93 and len(two) == 92
    row("two entries with one byte between them, the second entry's place moved by one", alice,
        gap, FORMAT)
    nowhere = u32(ROW_FIXED) + struct.pack("<Q", ALICE) + u32(0)
    assert hx(nowhere) == "0c000000" "00000000008f1709" "00000000"
    assert nowhere[:12] == pack(ALICE, [])[:12] and len(nowhere) == 16
    row("the row of no entry with the place of the entries 0, not 12", alice, nowhere, FORMAT)

    # -- the key
    one = pack(ALICE, ONE)
    row("another account's key", bob, one, KEY, ALICE, ONE)
    row("the account's key in the code table", key_of(ALICE, table=2), one, KEY, ALICE, ONE)
    row("a key that goes on after the account", alice + b"\x00", one, KEY, ALICE, ONE)
    other_index = struct.pack(">HBQ", TABLE, 1, ALICE)
    assert hx(other_index) == "0022" "01" "09178f0000000000"
    row("the account's key with the index 1: the table has the one index, 0", other_index, one,
        KEY, ALICE, ONE)
    row("no key", b"", one, KEY, ALICE, ONE)

    # -- the account: one whose primary is 0 is no account. Those are 0 and 1 to 255 (which
    # would be the numbered accounts of account 0), and no others: 256 is a primary.
    zero = key_of(0)
    assert hx(zero) == "0022" "00" "0000000000000000"
    packed("account 0 under its own key", 0, zero, ONE, NO_ACCOUNT)
    packed("account 0 with two entries", 0, zero, TWO, NO_ACCOUNT)
    assert [primary_of(n) for n in (0, 1, 255, 256, 257, ALICE + 7)] == [0, 0, 0, 256, 256, ALICE]
    assert hx(key_of(255)) == "0022" "00" "00000000000000ff"
    assert hx(key_of(256)) == "0022" "00" "0000000000000100"
    packed("the account numbered 1 under its own key: its primary is 0", 1, key_of(1), ONE,
           NO_ACCOUNT)
    packed("the account numbered 255 under its own key: the last whose primary is 0", 255,
           key_of(255), ONE, NO_ACCOUNT)
    packed("the account numbered 256 under its own key: the first whose primary is not 0", 256,
           key_of(256), ONE, None)
    most = 2 ** 64 - 1
    packed("the account of the greatest number under its own key", most, key_of(most), ONE,
           None)

    # -- the entries
    packed("no entry", ALICE, alice, [], NO_ENTRY)
    assert len(pack(ALICE, [])) == 16
    packed("kind 0", ALICE, alice, [(0, h(0xAB))], KIND_ZERO)
    packed("kind 0 before another kind", ALICE, alice, [(0, h(0xAB)), (1, h(0xAB))], KIND_ZERO)
    packed("kind 0 in the second entry, after kind 1: of an entry its kind 0 is looked at "
           "before its kind against the entry before", ALICE, alice,
           [(1, h(0xAB)), (0, h(0xAB))], KIND_ZERO)
    packed("a hash of zeros", ALICE, alice, [(1, h(0))], ZERO_HASH)
    packed("a hash of zeros in the second entry", ALICE, alice, [(1, h(0xAB)), (2, h(0))],
           ZERO_HASH)
    packed("a kind twice with one hash", ALICE, alice, [(1, h(0xAB)), (1, h(0xAB))], NOT_RISING)
    packed("a kind twice with two hashes", ALICE, alice, [(1, h(0xAB)), (1, h(0xCD))],
           NOT_RISING)
    packed("kinds falling", ALICE, alice, [(2, h(0xAB)), (1, h(0xCD))], NOT_RISING)
    packed("the last two kinds the wrong way round", ALICE, alice,
           [(1, h(1)), (3, h(3)), (2, h(2))], NOT_RISING)

    # -- two rules broken: the one looked at first answers
    row("two rules: bytes that are no row, under no key: the format", b"", b"\x01\x02\x03",
        FORMAT)
    row("two rules: bytes that are no row, under a key of this table that goes on after the "
        "account: the format", alice + b"\x00", b"junk", FORMAT)
    row("two rules: a row with no entry under another account's key: the key", bob,
        pack(ALICE, []), KEY, ALICE, [])
    row("two rules: a row of account 0 under another account's key: the key", alice,
        pack(0, ONE), KEY, 0, ONE)
    row("two rules: a row of the account numbered 1 under account 0's key: the key", zero,
        pack(1, ONE), KEY, 1, ONE)
    packed("two rules: account 0 with no entry: the account", 0, zero, [], NO_ACCOUNT)
    packed("two rules: the account numbered 255 with no entry: the account", 255, key_of(255),
           [], NO_ACCOUNT)
    packed("two rules: account 0 with one entry of kind 0 and a hash of zeros: the account", 0,
           zero, [(0, h(0))], NO_ACCOUNT)
    packed("two rules: account 0 with a kind twice: the account", 0, zero,
           [(1, h(0xAB)), (1, h(0xAB))], NO_ACCOUNT)
    packed("two rules: kind 0 with a hash of zeros, in one entry: kind 0", ALICE, alice,
           [(0, h(0))], KIND_ZERO)
    packed("two rules: a hash of zeros and a kind that falls, in one entry: the hash", ALICE,
           alice, [(2, h(0xAB)), (1, h(0))], ZERO_HASH)
    packed("two rules: a hash of zeros and a kind twice, in one entry: the hash", ALICE, alice,
           [(2, h(0xAB)), (2, h(0))], ZERO_HASH)
    packed("two rules: the second entry's kind falls, the third's is 0: entry by entry, the "
           "order", ALICE, alice, [(2, h(0xAB)), (1, h(0xAB)), (0, h(0xAB))], NOT_RISING)
    packed("two rules: the first entry's hash is zeros, the second's kind is 0: entry by "
           "entry, the hash", ALICE, alice, [(1, h(0)), (0, h(0xAB))], ZERO_HASH)
    packed("two rules: the second entry's kind is twice, the third's hash is zeros: entry by "
           "entry, the order", ALICE, alice, [(2, h(0xAB)), (2, h(0xAB)), (3, h(0))],
           NOT_RISING)
    return out


# ---------------------------------------------------------------------------------------------
# Every near neighbour of a row
# ---------------------------------------------------------------------------------------------

CHANGES = (0x01, 0x04, 0x80, 0xFF)
TAILS = (b"\x00", b"\x01", b"\x00\x00\x00\x00", b"\x04\x00\x00\x00")
LETTERS = (("a", None), ("f", FORMAT), ("k", KEY), ("o", NO_ACCOUNT), ("n", NO_ENTRY),
           ("z", KIND_ZERO), ("h", ZERO_HASH), ("r", NOT_RISING))


def neighbours(value):
    """The row, then each byte of it with each of CHANGES exclusive-ored in (byte by byte, the
    changes in their order), then each beginning of it (0 bytes to one byte short), then the
    row with each of TAILS after it."""
    yield value
    for at in range(len(value)):
        for change in CHANGES:
            other = bytearray(value)
            other[at] ^= change
            yield bytes(other)
    for cut in range(len(value)):
        yield value[:cut]
    for tail in TAILS:
        yield value + tail


def sweep():
    letter = {outcome: one for one, outcome in LETTERS}
    out = []
    for name, account, entries in (("one entry", ALICE, ONE), ("two entries", ALICE, TWO),
                                   ("a hash with one byte that is not zero", ALICE,
                                    ALMOST_ZERO),
                                   ("a row that is refused: one entry, of account 0", 0, ONE)):
        key, value = key_of(account), pack(account, entries)
        verdicts = "".join(letter[check(key, other)] for other in neighbours(value))
        assert len(verdicts) == 1 + 4 * len(value) + len(value) + len(TAILS)
        assert verdicts[0] == ("o" if account == 0 else "a")
        # the keys beside the row's: each byte of the key changed the same way, the row as it is
        keys = ""
        for at in range(len(key)):
            for change in CHANGES:
                other = bytearray(key)
                other[at] ^= change
                keys += letter[check(bytes(other), value)]
        assert keys == "k" * (4 * len(key))
        out.append({"name": name, "key": hx(key), "value": hx(value), "verdicts": verdicts,
                    "keys": keys})
    # What the rule says of these by hand, for the row of one entry (54 bytes): the four
    # bytes of the row's own size, the place of the entries, the one place of the list and
    # the entry's own size are format; the account is the key's; the kind 1 becomes 0, 5,
    # 129, 254; a hash of 0xab never becomes zeros; the first 16 bytes alone are the row
    # with no entry; every other beginning and every tail is format.
    one = out[0]["verdicts"]
    by_byte = [one[1 + 4 * at:5 + 4 * at] for at in range(54)]
    assert by_byte[0:4] == ["ffff"] * 4 and by_byte[4:12] == ["kkkk"] * 8
    assert by_byte[12:21] == ["ffff"] * 9 and by_byte[21] == "zaaa"
    assert by_byte[22:54] == ["aaaa"] * 32
    cuts = one[1 + 4 * 54:1 + 5 * 54]
    assert cuts == "f" * 16 + "n" + "f" * 37 and one[-4:] == "ffff"
    # No near neighbour of a row of an account is a row of account 0 under account 0's key
    # (one byte of the account changed is another account's row under this key), so the fourth
    # case is that row itself. What the rule says of it and of its neighbours shows WHERE THE
    # ACCOUNT IS LOOKED AT: after the format and the key, before anything of the entries. The
    # account's bytes changed are another account's row under this key; the kind changed to 0
    # and the first 16 bytes alone (no entry) are still "account 0".
    assert [case["verdicts"][0] for case in out] == ["a", "a", "a", "o"]
    zero = out[3]["verdicts"]
    by_byte = [zero[1 + 4 * at:5 + 4 * at] for at in range(54)]
    assert by_byte[0:4] == ["ffff"] * 4 and by_byte[4:12] == ["kkkk"] * 8
    assert by_byte[12:21] == ["ffff"] * 9 and by_byte[21:54] == ["oooo"] * 33
    assert zero[1 + 4 * 54:1 + 5 * 54] == "f" * 16 + "o" + "f" * 37 and zero[-4:] == "ffff"
    assert "o" not in "".join(case["verdicts"] for case in out[:3])
    # ... and that every letter is met in the four rows together.
    assert set("".join(case["verdicts"] for case in out)) == set("afkonzhr")
    return out


def code_entries_file():
    return {
        "about": "gofractally/psibase#3374: the further code entries of an account, one row "
                 "of the database `native`, table 34, beside the account's code row. What a "
                 "row is held to wherever a node takes one (a service's put, a row in a state "
                 "delta a joiner applies), and the words of each refusal. Written by "
                 "code_entries_vectors.py, which packs and reads the row by itself.",
        "rule": [
            "the key is the table (2 bytes, most significant first: 0x0022), the index (1 "
            "byte, zero) and the account (8 bytes, most significant first): 11 bytes",
            "the value is the row packed: the size of its fixed part (4 bytes: 12), the "
            "account (8 bytes, least significant first), the place of the entries counted "
            "from the start of the fixed part (4 bytes: 12), then a place for each entry (4 "
            "bytes each, counted from the first place), then each entry: the size of its "
            "fixed part (ONE byte: 33), its kind (1 byte), its hash (32 bytes). A row of one "
            "entry is 54 bytes and each entry more 38",
            "an entry's size of its fixed part is one byte because the type states that an "
            "entry packs to at most `entryCap` bytes; both node programs state the same cap",
            "1. the value is EXACTLY the packing of a row: no member the type does not have "
            "(a reader that skips what it does not know must not be the check: the cases "
            "with `skipping` are rows such a reader takes), no byte too many, none too few; "
            "and a value longer than `maxPacked` bytes is refused for its format before "
            "anything of it is read",
            "2. the key is the key of the row's account",
            "3. the account's primary is not 0. An account's primary is its number with the "
            "last byte made zero (the last byte numbers the accounts of one primary). An "
            "account whose primary is 0 is no account, and it has no row: that is account 0 "
            "and the numbers 1 to 255, which would be its numbered accounts",
            "4. the row has at least one entry: an account with no entry has no row",
            "5. no entry has kind 0, and none a hash of 32 zero bytes",
            "6. the kinds strictly rise: one entry a kind, in one order",
            "THE ORDER the rules are looked at decides the answer for a row that breaks more "
            "than one: the format; the key; the account; that there is an entry; then ENTRY "
            "BY ENTRY in the row's order, of each entry its kind 0, its hash of zeros, its "
            "kind against the kind of the entry before it",
            "the node gives no kind and no hash any meaning; `siteKind` is the kind the tools "
            "and the file store use for the folder of an account's pages",
        ],
        "table": TABLE,
        "siteKind": SITE_KIND,
        "entryCap": ENTRY_CAP,
        "maxEntries": MAX_ENTRIES,
        "maxPacked": MAX_PACKED,
        "refusals": {"format": FORMAT, "key": KEY, "noAccount": NO_ACCOUNT,
                     "noEntry": NO_ENTRY, "kindZero": KIND_ZERO, "zeroHash": ZERO_HASH,
                     "kindsNotRising": NOT_RISING},
        "put": {
            "note": "a service's put of a refused row ends with the refusal's words and the "
                    "node's cause for an argument (`causes` of host-api.json), and leaves "
                    "what was there; a row in a state delta that is refused is refused with "
                    "`deltaPrefix` before the same words, as a put record and as what a part "
                    "record makes of the row there; the removal of a row is taken. The "
                    "table a key is of is its first two bytes, and a node sends every key "
                    "that begins 0022 to this check, whatever follows: such a row is put as "
                    "the note says. A row here under any other key (the code table's, no "
                    "key) reaches another table's check at a node, or none, and is for this "
                    "check alone, as a library gives it",
            "cause": 8,
            "deltaPrefix": "state delta: native table 34: ",
        },
        "accounts": {"alice": str(ALICE), "bob": str(BOB)},
        "rows": cases(),
        "sweep": {
            "note": "what the check says of a row and of every near neighbour of it, one "
                    "letter each, in this order: the row; each byte of it with each of "
                    "`changes` exclusive-ored in (byte by byte, the changes in their order); "
                    "each beginning of it, from no byte to one byte short; the row with each "
                    "of `tails` after it. All under the row's own key. `keys`: the row as it "
                    "is under each neighbour of its key, each byte of the key changed the "
                    "same way. The last case is a row the check refuses, of account 0: no "
                    "near neighbour of an account's row is one, and its own neighbours show "
                    "that the account is looked at after the format and the key and before "
                    "anything of the entries.",
            "changes": list(CHANGES),
            "tails": [hx(tail) for tail in TAILS],
            "letters": {one: ("accepted" if outcome is None else outcome)
                        for one, outcome in LETTERS},
            "of": sweep(),
        },
    }


def main():
    out_dir = sys.argv[1]
    with open(os.path.join(out_dir, "code-entries.json"), "w") as f:
        json.dump(code_entries_file(), f, indent=1)
        f.write("\n")


if __name__ == "__main__":
    main()
