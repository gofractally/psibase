#!/usr/bin/env python3
"""The name a primary account gives a sub-account, as the `accounts` service keeps it
(gofractally/psibase#3612), and the maker of the vector file beside it:

    sub-accounts.json   calls of `accounts.setSubName`, each with what the sub-account's row
                        and the index of labels hold after it, or the words it is refused with

    sub_account_vectors.py OUTPUT_DIRECTORY
    sub_account_vectors.py --check [DIRECTORY]

It works every answer out from the rule as it is written below, not from a service (it imports
no code of the tree): the file is a further reading of the rule, and a test of each form of
the service makes the call of a case on a chain and compares what the chain then holds.
`--check` writes nothing: it compares what it would write with the file in DIRECTORY (the
directory of this program where none is given), byte for byte, and exits 1 where they differ.

Python 3, standard library only.
"""
import json
import os
import sys

FILE = "sub-accounts.json"

# ---------------------------------------------------------------------------------------------
# The accounts
# ---------------------------------------------------------------------------------------------

# An account's number is 64 bits. The low 8 are 0 for a primary account and 1 to 255 for one
# of its sub-accounts; the rest is the primary's. The numbers of the names below are stated,
# not worked out here (the coder of names is not this file's subject): a test that reads the
# file holds each to the name.
ACCOUNTS = 0x0B1F639E7D000000    # the service
PRIMARIES = {
    "alice": 0x09178F0000000000,
    "bob": 0x5C5DC00000000000,
    # (a name as long as a name may be: its number is of the kind made from a hash of the
    # name, and its sub-accounts are labelled as any other's)
    "z" * 24: 0x8DA85E6C7E29C900,
}

# ---------------------------------------------------------------------------------------------
# The rule
# ---------------------------------------------------------------------------------------------

# A label is a name as an account's is: 1 to 24 characters, each one of these, with no `-`
# first, last or after another. A character's digit is its place here, counted from 1.
DIGITS = "-0123456789abcdefghijklmnopqrstuvwxyz"
PLACES = 24

NOT_A_SUB_ACCOUNT = "expected subaccount"
NOT_A_LABEL = "invalid subaccount label"

# `state`, a byte of an account's row. Bit 1 says the account acts as its primary. Naming a
# sub-account neither reads nor writes the byte.
ACTS_AS_PRIMARY = 2


def is_label(text):
    return (1 <= len(text) <= PLACES and all(c in DIGITS for c in text)
            and text[0] != "-" and text[-1] != "-" and "--" not in text)


def packed(label):
    """A label as one number: 24 digits of base 38, the first character the most significant,
    and 0 for each place after the last character. No label: 0."""
    value = 0
    for at in range(PLACES):
        value = value * 38 + (DIGITS.index(label[at]) + 1 if at < len(label) else 0)
    assert value < 1 << 126
    return value


def index_key(primary, label):
    """The key of a label in the index: the table (the service's number, table 4, index 0),
    the primary's number and the packed label, each with its most significant byte first."""
    return (ACCOUNTS.to_bytes(8, "big") + (4).to_bytes(2, "big") + bytes([0])
            + primary.to_bytes(8, "big") + packed(label).to_bytes(16, "big"))


def set_sub_name(primary, sub, label):
    """What `setSubName(child, label)` comes to where the primary sends it and both accounts
    have a row: ("refused", words), or ("named", fullName, rows of the index under the primary).
    The label a sub-account had is no part of the answer: its row of the index is removed, so
    the one row left is the new label's, and none where the new label is the empty one."""
    if primary == 0 or sub == 0:
        return ("refused", NOT_A_SUB_ACCOUNT)
    if label and not is_label(label):
        return ("refused", NOT_A_LABEL)
    if not label:
        return ("named", 0, [])
    return ("named", packed(label), [[index_key(primary, label).hex(), "%02x" % sub]])


# ---------------------------------------------------------------------------------------------
# The cases
# ---------------------------------------------------------------------------------------------

# (case, primary, the low byte of the account named, the label it has before the call, its
# `state` before the call, the label given)
LABELS = [
    ("N01", "bob", 2, "", 0, "pit"),
    ("N02", "bob", 2, "", ACTS_AS_PRIMARY, "pit"),
    ("N03", "bob", 1, "", 0, "invites"),
    ("N04", "bob", 1, "invites", 0, "welcome"),
    ("N05", "alice", 255, "", 0, "pit"),
    ("N06", "z" * 24, 255, "", ACTS_AS_PRIMARY, "z" * 24),
    ("N07", "bob", 2, "pit", ACTS_AS_PRIMARY, ""),
    ("N08", "bob", 2, "", 0, ""),
    ("N09", "bob", 0, "", 0, "pit"),
    ("N10", "bob", 2, "", 0, "0"),
    ("N11", "bob", 2, "", 0, "ab-10"),
    ("NB0", "bob", 2, "", 0, "-a"),
    ("NB1", "bob", 2, "", 0, "ab-"),
    ("NB2", "bob", 2, "", 0, "a--b"),
    ("NB3", "bob", 2, "", 0, "a/pit"),
    ("NB4", "bob", 2, "", 0, "a+b"),
    ("NB5", "bob", 2, "", 0, "Pit"),
    ("NB6", "bob", 2, "", 0, "a" * 25),
]

# The two actions as a caller packs them: the action's number, and its arguments for the
# first case (the sub-account `bob+2`, or its primary, and the label `pit`). They are stated,
# not worked out here: the numbering of actions and the packing of arguments are the format's,
# and a test that reads the file holds what its own packer makes to them.
CALLS = [
    ("setSubName", 0x6DC71278E9000000, "0c0000000200000000c05d5c0c000000706974"),
    ("getSub", 0x4801E13600000000, "0c0000000000000000c05d5c0c000000706974"),
]

DEFINITION = (
    "The name a primary account gives one of its sub-accounts: accounts.setSubName(child, "
    "label) writes the label, packed, into `fullName` of the sub-account's row, and keeps one "
    "row for it in the index of labels (table 4 of the service), by which accounts.getSub("
    "parent, label) finds the sub-account. The empty label takes the name away.")

NOTE = [
    "An account's number is written as 16 hexadecimal digits and `fullName` as 32, the most "
    "significant first. A key and a value are the bytes as they lie in the service's "
    "database, in hexadecimal; the key is whole, with the table before it (`labelTable`).",
    "A case of `labels` is one call of setSubName(`child`, `label`), sent by the primary "
    "account, on a chain of its own where `primary` is registered by that name and, where "
    "`child` is a sub-account, `child` has a row too. Before the call the sub-account has the "
    "label `had` (the empty text: none), given by a call of the same action, and the byte "
    "`state` of its row is `state` (2: the bit that says the account acts as its primary).",
    "After a call that is taken: `fullName` of the sub-account's row is `fullName`; `index` "
    "is every row the index holds under the primary, key and value (so the row of the label "
    "it had is there no more); the row's `state`, auth service and `authSequence` are what "
    "they were, and no event is emitted.",
    "After a call that is `refused` (the words the service aborts with), nothing is changed.",
    "`calls`: each action as a caller packs it. `method` is the action's number, 16 "
    "hexadecimal digits; `arguments` the packed arguments of setSubName(5c5dc00000000002, "
    "\"pit\") and of getSub(5c5dc00000000000, \"pit\"), in hexadecimal.",
]


def number(value):
    return "%016x" % value


def file_bytes():
    cases = []
    for name, primary, sub, had, state, label in LABELS:
        base = PRIMARIES[primary]
        assert base & 255 == 0 and 0 <= sub <= 255
        assert had == "" or is_label(had)
        case = {"case": name, "primary": primary, "child": number(base | sub), "had": had,
                "state": state, "label": label}
        answer = set_sub_name(base, sub, label)
        if answer[0] == "refused":
            case["refused"] = answer[1]
        else:
            case["fullName"] = "%032x" % answer[1]
            case["index"] = answer[2]
        cases.append(case)
    assert len({case["case"] for case in cases}) == len(cases)
    members = [
        ("definition", DEFINITION),
        ("note", NOTE),
        ("labelTable", index_key(0, "")[:11].hex()),
        ("texts", {"notASubAccount": NOT_A_SUB_ACCOUNT, "notALabel": NOT_A_LABEL}),
        ("calls", [{"action": name, "method": number(method), "arguments": arguments}
                   for name, method, arguments in CALLS]),
        ("labels", cases),
    ]
    lines = ["{"]
    for at, (name, value) in enumerate(members):
        end = "," if at + 1 < len(members) else ""
        if isinstance(value, list):
            lines.append(" %s: [" % json.dumps(name))
            lines += ["  %s%s" % (json.dumps(entry), "," if n + 1 < len(value) else "")
                      for n, entry in enumerate(value)]
            lines.append(" ]%s" % end)
        else:
            lines.append(" %s: %s%s" % (json.dumps(name), json.dumps(value), end))
    lines.append("}")
    text = "\n".join(lines) + "\n"
    assert json.loads(text) == dict(members)
    return text.encode("ascii")


def main():
    arguments = sys.argv[1:]
    check = arguments[:1] == ["--check"]
    if len(arguments) != 1 and not (check and len(arguments) == 2):
        sys.exit("usage: sub_account_vectors.py OUTPUT_DIRECTORY | "
                 "sub_account_vectors.py --check [DIRECTORY]")
    made = file_bytes()
    if not check:
        # (written as the bytes the check compares: no platform's line ending is put in)
        with open(os.path.join(arguments[0], FILE), "wb") as f:
            f.write(made)
        return
    directory = arguments[1] if len(arguments) == 2 else os.path.dirname(os.path.abspath(__file__))
    path = os.path.join(directory, FILE)
    with open(path, "rb") as f:
        stored = f.read()
    if stored != made:
        at = next((i for i, (a, b) in enumerate(zip(stored, made)) if a != b),
                  min(len(stored), len(made)))
        sys.exit("%s is not what sub_account_vectors.py writes: they first differ at "
                 "byte %d (line %d)" % (path, at, stored[:at].count(b"\n") + 1))


if __name__ == "__main__":
    main()
