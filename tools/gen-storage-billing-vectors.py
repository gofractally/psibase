#!/usr/bin/env python3
"""Writes doc/consensus/vectors/storage-billing.json (gofractally/psibase#2509).

  tools/gen-storage-billing-vectors.py           write the file
  tools/gen-storage-billing-vectors.py --check   fail if the file in the
                                                 tree is not what this writes

The rule is doc/consensus/storage-billing.md. This script is a model of it,
written from the document and from nothing else: the function `cost`, and
the three cases of a write (`run`). Every number in the file is computed
here from the lists below (which rows a case writes, in which order); none
is copied from a node. If a node disagrees with the file, the node or the
document is wrong, and the file is not to be edited by hand.

Python 3, standard library only. The output depends on nothing but this
file.
"""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / 'doc' / 'consensus' / 'vectors' / 'storage-billing.json'

U64_MAX = (1 << 64) - 1

# ---------------------------------------------------------------------------
# The rule
# ---------------------------------------------------------------------------

# The three integers of the rule, and the last n of the curve, which follows
# from them (checked below).
BASE = 12
DIVISOR = 256
CAP = 136
LAST_OF_CURVE = 178


def cost_of_n(n):
    """What a row of n bytes (key and value) is counted as."""
    assert 0 <= n <= U64_MAX
    if n <= LAST_OF_CURVE:
        return n + BASE + n * n // DIVISOR
    return min(n + CAP, U64_MAX)


def cost(key_len, value_len):
    """The function both nodes and the services call: the two lengths are
    added without wrapping (the sum stays at 2^64 - 1)."""
    assert 0 <= key_len <= U64_MAX and 0 <= value_len <= U64_MAX
    return cost_of_n(min(key_len + value_len, U64_MAX))


def check_the_rule():
    # the check values of the document
    for n, c in [(0, 12), (1, 13), (16, 29), (41, 59), (64, 92), (128, 204),
                 (178, 313), (179, 315), (1000, 1136)]:
        assert cost_of_n(n) == c, (n, cost_of_n(n), c)
    # the branch form is n + min(CAP, BASE + floor(n*n/DIVISOR)) for every n
    for n in list(range(0, 5000)) + [1 << 20, 1 << 32, (1 << 63) - 1]:
        assert cost_of_n(n) == n + min(CAP, BASE + n * n // DIVISOR), n
    # LAST_OF_CURVE is the last n whose curve is under the cap
    assert BASE + LAST_OF_CURVE * LAST_OF_CURVE // DIVISOR < CAP
    assert BASE + (LAST_OF_CURVE + 1) * (LAST_OF_CURVE + 1) // DIVISOR >= CAP
    # a larger row never costs less, and one more byte always costs more
    for n in range(0, 5000):
        assert cost_of_n(n + 1) > cost_of_n(n), n


# ---------------------------------------------------------------------------
# `cost`: the function itself
# ---------------------------------------------------------------------------

# The largest row a service can write on any chain: a node refuses a config
# row with maxKeySize over 128 or maxValueSize over 15 MiB.
MAX_KEY = 128
MAX_VALUE = 15 << 20

COST_N = (
    list(range(0, 301))                       # every n of the curve and past it
    + [511, 512, 1000, 1023, 1024, 4095, 4096, 65535, 65536,
       1 << 20, 8 << 20, MAX_VALUE, MAX_KEY + MAX_VALUE,
       (1 << 31) - 1, 1 << 31, (1 << 32) - 1, 1 << 32, (1 << 32) + 1,
       1 << 33, 1 << 53, (1 << 53) + 1, 1 << 63,
       U64_MAX - CAP - 1,                     # the result is 2^64 - 2
       U64_MAX - CAP,                         # the result is 2^64 - 1, exactly
       U64_MAX - CAP + 1,                     # from here the result stays there
       U64_MAX - 1, U64_MAX]
)

# (key length, value length): that the two are added, and how
COST_OF_LENGTHS = [
    (0, 0), (1, 0), (0, 1), (9, 10), (10, 9), (128, 0), (0, 128),
    (128, 50), (50, 128), (128, 51), (51, 128), (89, 89), (89, 90),
    (128, 1 << 20), (MAX_KEY, MAX_VALUE),
    ((1 << 32) - 1, (1 << 32) - 1),
    (1 << 63, (1 << 63) - 1),                 # the sum is 2^64 - 1
    (1 << 63, 1 << 63),                       # the sum does not fit
    (U64_MAX, 1), (1, U64_MAX), (U64_MAX, U64_MAX),
    (U64_MAX - 200, 200 - CAP),               # 2^64 - 1, exactly
    (U64_MAX - 200, 200 - CAP + 1),
]


# ---------------------------------------------------------------------------
# `sequences`: the three cases of a write
# ---------------------------------------------------------------------------

def put(db, row, key_len, value_len):
    return {'db': db, 'op': 'put', 'row': row, 'keyLen': key_len, 'valueLen': value_len}


def remove(db, row, key_len):
    return {'db': db, 'op': 'remove', 'row': row, 'keyLen': key_len}


S, W = 'service', 'writeOnly'

# name, the writes of an earlier execution, the writes of the execution that
# is counted. The first thirty are the cases the file had under the rule
# before this one (gofractally/psibase#2437), with the same writes; where a
# name spoke of that rule's two numbers it says what the case is now.
SEQUENCES = [
    ('a new small row', [], [put(S, 'a', 9, 10)]),
    ('a new row with an empty value', [], [put(S, 'a', 9, 0)]),
    ('a new row of 128 bytes', [], [put(S, 'a', 28, 100)]),
    ('a new row of 129 bytes', [], [put(S, 'a', 28, 101)]),
    ('a new large row', [], [put(S, 'a', 20, 5000)]),
    ('two new rows', [], [put(S, 'a', 12, 300), put(S, 'b', 40, 7)]),
    ('an existing row removed', [put(S, 'a', 20, 5000)], [remove(S, 'a', 20)]),
    ('a small existing row removed', [put(S, 'a', 9, 1)], [remove(S, 'a', 9)]),
    ('a row that does not exist removed', [], [remove(S, 'a', 20)]),
    ('a row replaced by a larger one', [put(S, 'a', 20, 500)], [put(S, 'a', 20, 900)]),
    ('a row replaced by a smaller one', [put(S, 'a', 20, 900)], [put(S, 'a', 20, 500)]),
    ('a row replaced by one of the same size', [put(S, 'a', 20, 500)], [put(S, 'a', 20, 500)]),
    ('a small row replaced by a larger one, both on the curve',
     [put(S, 'a', 10, 10)], [put(S, 'a', 10, 100)]),
    ('a replaced row crosses the end of the curve upwards',
     [put(S, 'a', 10, 90)], [put(S, 'a', 10, 190)]),
    ('a replaced row crosses the end of the curve downwards',
     [put(S, 'a', 10, 190)], [put(S, 'a', 10, 90)]),
    ('a row removed and one of equal cost added under another key: net zero',
     [put(S, 'a', 20, 5000)], [remove(S, 'a', 20), put(S, 'b', 20, 5000)]),
    ('a row removed and a smaller-keyed one of equal cost added: net zero',
     [put(S, 'a', 30, 5000)], [remove(S, 'a', 30), put(S, 'b', 20, 5010)]),
    ('a row added and removed in one execution', [],
     [put(S, 'a', 20, 5000), remove(S, 'a', 20)]),
    ('a row added, grown, shrunk and grown again: neither counter decreases', [],
     [put(S, 'a', 16, 400), put(S, 'a', 16, 1000), put(S, 'a', 16, 200), put(S, 'a', 16, 300)]),
    ('a row removed and put back', [put(S, 'a', 20, 700)],
     [remove(S, 'a', 20), put(S, 'a', 20, 700)]),
    ('write-only: a new row', [], [put(W, 'w', 12, 300)]),
    ('write-only: a small row', [], [put(W, 'w', 12, 3)]),
    ('write-only: the same key put twice counts twice', [],
     [put(W, 'w', 12, 300), put(W, 'w', 12, 300)]),
    ('write-only: a put over a row of an earlier execution counts in full',
     [put(W, 'w', 12, 300)], [put(W, 'w', 12, 100)]),
    ('write-only: a remove counts nothing', [put(W, 'w', 12, 300)], [remove(W, 'w', 12)]),
    ('write-only and objective rows are counted apart', [put(S, 'b', 20, 40)],
     [put(S, 'a', 20, 500), put(W, 'w', 12, 300), remove(S, 'b', 20), remove(W, 'w', 12)]),
    ('two small rows added and a row of 100 bytes removed', [put(S, 'c', 30, 70)],
     [put(S, 'a', 9, 10), put(S, 'b', 9, 0), remove(S, 'c', 30)]),
    ('two rows added and a third replaced by a smaller one', [put(S, 'c', 20, 400)],
     [put(S, 'a', 9, 10), put(S, 'b', 20, 300), put(S, 'c', 20, 100)]),
    ('a small row and a row of 65550 bytes added, a small row removed', [put(S, 'c', 20, 5)],
     [put(S, 'a', 9, 10), put(S, 'b', 20, 65530), remove(S, 'c', 20)]),
    ('write-only: a small row and a larger one', [],
     [put(W, 'w', 12, 3), put(W, 'x', 12, 500)]),
    # the end of the curve
    ('a new row of 178 bytes: the last of the curve', [], [put(S, 'a', 28, 150)]),
    ('a new row of 179 bytes: the first past the curve', [], [put(S, 'a', 28, 151)]),
    ('a row replaced from 178 to 179 bytes: two more', [put(S, 'a', 28, 150)],
     [put(S, 'a', 28, 151)]),
    ('a row replaced from 179 to 178 bytes: two less', [put(S, 'a', 28, 151)],
     [put(S, 'a', 28, 150)]),
    ('a row replaced from 179 to 180 bytes: one more', [put(S, 'a', 28, 151)],
     [put(S, 'a', 28, 152)]),
    ('the longest key with an empty value, and removed again', [],
     [put(S, 'a', 128, 0), remove(S, 'a', 128)]),
    ('one byte more in the key costs what one more in the value does', [put(S, 'a', 40, 60)],
     [remove(S, 'a', 40), put(S, 'b', 41, 59)]),
    ('write-only: rows of 178 and 179 bytes', [],
     [put(W, 'w', 28, 150), put(W, 'x', 28, 151)]),
]

# What both readers can make: the handle's prefix is 8 bytes, a row's name
# follows it, and the key is filled up to keyLen. The limits are those of a
# chain's default config row.
PREFIX_LEN = 8
DEFAULT_MAX_KEY = 128
DEFAULT_MAX_VALUE = 8 << 20


class Model:
    """The databases and the four counters of one execution."""

    def __init__(self):
        self.rows = {}  # (db, row) -> (keyLen, valueLen); writeOnly rows are never read
        self.key_len = {}
        self.start()

    def start(self):
        self.usage = {'objectiveAdded': 0, 'objectiveRemoved': 0,
                      'writeOnlyAdded': 0, 'writeOnlyRemoved': 0}

    def write(self, w):
        db, row, key_len = w['db'], w['row'], w['keyLen']
        assert db in (S, W), w
        assert PREFIX_LEN + len(row) <= key_len <= DEFAULT_MAX_KEY, w
        # a name is one key: the readers make the key from the name and keyLen
        assert self.key_len.setdefault((db, row), key_len) == key_len, w
        if w['op'] == 'put':
            value_len = w['valueLen']
            assert 0 <= value_len <= DEFAULT_MAX_VALUE, w
            new = cost(key_len, value_len)
            if db == W:
                # never read back: every put is a new row
                self.usage['writeOnlyAdded'] += new
            else:
                existing = self.rows.get((db, row))
                if existing is None:
                    self.usage['objectiveAdded'] += new
                else:
                    old = cost(*existing)
                    if new > old:
                        self.usage['objectiveAdded'] += new - old
                    elif new < old:
                        self.usage['objectiveRemoved'] += old - new
            self.rows[(db, row)] = (key_len, value_len)
        else:
            assert w['op'] == 'remove' and 'valueLen' not in w, w
            if db == S:
                existing = self.rows.pop((db, row), None)
                if existing is not None:
                    self.usage['objectiveRemoved'] += cost(*existing)
            else:
                self.rows.pop((db, row), None)


def run(setup, ops):
    model = Model()
    for w in setup:
        model.write(w)
    model.start()
    for w in ops:
        model.write(w)
    return dict(model.usage)


# ---------------------------------------------------------------------------
# `usage`: the 32 bytes of a result
# ---------------------------------------------------------------------------

# Each counter of the first three is the cost of the rows listed (key length,
# value length). The last is four numbers that are not costs: it pins the
# encoding of large values, and is given as it is.
USAGE_ROWS = [
    ([], [], []),
    ([(9, 10)], [], []),
    ([(20, 5000)], [(20, 500)], [(12, 288)]),
]
USAGE_NUMBERS = [
    ((1 << 40) + 1, 1 << 33, 1 << 63, 0),
]


def usage_case(added, removed, write_only, write_only_removed=0):
    numbers = [added, removed, write_only, write_only_removed]
    assert all(0 <= n <= U64_MAX for n in numbers)
    return {
        'objectiveAdded': added,
        'objectiveRemoved': removed,
        'writeOnlyAdded': write_only,
        'writeOnlyRemoved': write_only_removed,
        'bytes': b''.join(n.to_bytes(8, 'little') for n in numbers).hex(),
    }


# ---------------------------------------------------------------------------

DESCRIPTION = (
    "Storage billing (doc/consensus/storage-billing.md). Written by "
    "tools/gen-storage-billing-vectors.py: do not edit. "
    "`cost`: what a row of n bytes (key and value together) is counted as. "
    "`costOfLengths`: the same function given the two lengths (keyLen, valueLen), "
    "with sums that do not fit 64 bits. Numbers are exact unsigned 64-bit "
    "integers: read them as such, not as floating point. "
    "`sequences`: each case is one execution. The writes of `setup` are made in "
    "an earlier execution (they are in chain state and counted nowhere); then "
    "the writes of `ops` are made in order in one execution, and `expect` is "
    "what kvGetStorageUsage returns at its end. A write is db (service: an "
    "objective database; writeOnly), op (put or remove), row (a name: writes "
    "with the same db and row are to the same key), keyLen (the length of the "
    "whole stored key: the handle's prefix and the key passed) and, for a put, "
    "valueLen. `usage`: the 32 bytes kvGetStorageUsage returns for the counters "
    "given."
)


def generate():
    check_the_rule()
    assert len(set(COST_N)) == len(COST_N) and COST_N == sorted(COST_N)
    assert len({name for name, _, _ in SEQUENCES}) == len(SEQUENCES)
    document = {
        'description': DESCRIPTION,
        'cost': [{'n': n, 'cost': cost_of_n(n)} for n in COST_N],
        'costOfLengths': [{'keyLen': k, 'valueLen': v, 'cost': cost(k, v)}
                          for k, v in COST_OF_LENGTHS],
        'usage': (
            [usage_case(sum(cost(*r) for r in added), sum(cost(*r) for r in removed),
                        sum(cost(*r) for r in write_only))
             for added, removed, write_only in USAGE_ROWS]
            + [usage_case(*numbers) for numbers in USAGE_NUMBERS]),
        'sequences': [{'name': name, 'setup': setup, 'ops': ops, 'expect': run(setup, ops)}
                      for name, setup, ops in SEQUENCES],
    }
    return json.dumps(document, indent=1, ensure_ascii=True) + '\n'


def main():
    args = sys.argv[1:]
    if args not in ([], ['--check']):
        print(__doc__)
        sys.exit(2)
    text = generate()
    if args:
        current = OUTPUT.read_text() if OUTPUT.exists() else None
        if current != text:
            print(f'{OUTPUT.relative_to(ROOT)} is not what '
                  f'tools/gen-storage-billing-vectors.py writes: run it, and commit the file')
            sys.exit(1)
        print(f'{OUTPUT.relative_to(ROOT)}: as generated')
    else:
        OUTPUT.write_text(text)
        print(f'wrote {OUTPUT.relative_to(ROOT)}')


if __name__ == '__main__':
    main()
