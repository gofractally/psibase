#!/usr/bin/env python3
"""Writes vectors.txt: the rules of provable state a second time, from the
text of the design and with another algorithm (bit strings, split bit by bit),
so that the library is not held to its own output.

    python3 make_vectors.py > vectors.txt"""
from hashlib import sha256

h = lambda b: sha256(b).digest()[:20]
path = lambda kind, account, key: h(bytes([0x50, kind]) + account.to_bytes(8, "little") + key)
value = lambda v: h(b"\x51" + v)


def counted(tree, count, top):
    return h(bytes([tree]) + count.to_bytes(8, "little") + top) if count else bytes(20)


def root(leaves):
    return counted(0x57, len(leaves), top(leaves))


def top(leaves, depth=0):
    """leaves: {160 characters 0 or 1: value hash}"""
    if not leaves:
        return b""
    if len(leaves) == 1:
        ((bits, v),) = leaves.items()
        return h(b"\x52" + int(bits, 2).to_bytes(20, "big") + v)
    zero = {b: v for b, v in leaves.items() if b[depth] == "0"}
    one = {b: v for b, v in leaves.items() if b[depth] == "1"}
    if not zero or not one:
        return top(zero or one, depth + 1)
    return h(bytes([0x53, depth]) + top(zero, depth + 1) + top(one, depth + 1))


def ordered(tree, leaves):
    """Level by level: pairs joined, an odd last one carried up as it is."""
    level = leaves
    while len(level) > 1:
        level = [h(b"\x56" + b"".join(level[i:i + 2])) if i + 1 < len(level) else level[i]
                 for i in range(0, len(level), 2)]
    return counted(tree, len(leaves), b"".join(level))


bits = lambda p: format(int.from_bytes(p, "big"), "0160b")
for kind, account, key in [(0, 256, b""), (1, 256, b""), (1, 0x0102030405060708, b"key"), (2, 1, b"k" * 100)]:
    print("path", kind, account, key.hex() or "-", path(kind, account, key).hex())
for v in [b"", b"value", b"v" * 1000]:
    print("value", v.hex() or "-", value(v).hex())
for n in [0, 1, 2, 3, 17, 300]:
    leaves = {bits(path(1, 7, i.to_bytes(4, "big"))): value(i.to_bytes(4, "big")) for i in range(n)}
    print("root", n, root(leaves).hex())
# Paths that part at the last bit, at the first, and at both
low, lowest, high = bytes(20), bytes(19) + b"\x01", b"\x80" + bytes(19)
for name, ps in [("last", [low, lowest]), ("first", [low, high]), ("both", [low, lowest, high])]:
    print("bits", name, root({bits(p): value(p) for p in ps}).hex())
print("top", sha256(b"\x55" + bytes(20) + value(b"events")).hexdigest())
event = lambda i: h(b"\x52" + path(2, 7, i.to_bytes(4, "big")) + value(i.to_bytes(4, "big")))
for n in [0, 1, 2, 3, 5, 6, 7, 8, 300]:
    print("events", n, ordered(0x58, [event(i) for i in range(n)]).hex())
# Every third block without events, the others with as many as their number
for n in [1, 2, 3, 7]:
    print("range", n, ordered(0x59, [ordered(0x58, [event(i) for i in range(b % 3)]) for b in range(n)]).hex())
