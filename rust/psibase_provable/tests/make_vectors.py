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


def prove(leaves, at):
    """The proof's bytes, by asking of each bit whether the leaves that agree
    with `at` so far part there."""
    inside, forks, siblings = dict(leaves), 0, []
    for bit in range(160):
        other = {b: v for b, v in inside.items() if b[bit] != at[bit]}
        same = {b: v for b, v in inside.items() if b[bit] == at[bit]}
        if other and same:
            forks |= 1 << (159 - bit)
            part = other
            # a tree's hash does not depend on where it hangs
            siblings.insert(0, top(part))
            inside = same
    # Nobody goes the same way at a bit all the others share: no fork there
    ((found, value_hash),) = inside.items()
    return (len(leaves).to_bytes(8, "little") + int(found, 2).to_bytes(20, "big") + value_hash
            + forks.to_bytes(20, "big") + b"".join(siblings))


def place(leaves, index):
    """The proof's bytes of an ordered tree's leaf, level by level."""
    level, at, siblings = leaves, index, []
    while len(level) > 1:
        if at ^ 1 < len(level):
            siblings.append(level[at ^ 1])
        level = [h(b"\x56" + b"".join(level[i:i + 2])) if i + 1 < len(level) else level[i]
                 for i in range(0, len(level), 2)]
        at //= 2
    return index.to_bytes(8, "little") + len(leaves).to_bytes(8, "little") + b"".join(siblings)


bits = lambda p: format(int.from_bytes(p, "big"), "0160b")
four = lambda i: i.to_bytes(4, "big")
state = lambda n: {bits(path(1, 7, four(i))): value(four(i)) for i in range(n)}
event = lambda i: h(b"\x52" + path(2, 7, four(i)) + value(four(i)))
print("""# Written by make_vectors.py. Hashes and bytes in hex; "-": no bytes.
# H(x): the first 20 bytes of SHA-256(x). Integers least significant byte first,
# but for the keys and values below, which are 4 bytes, most significant first.
# path KIND ACCOUNT KEY: H(50, kind 1 byte, account 8 bytes, key)
# value VALUE: H(51, value)""")
for kind, account, key in [(0, 256, b""), (1, 256, b""), (1, 0x0102030405060708, b"key"), (2, 1, b"k" * 100)]:
    print("path", kind, account, key.hex() or "-", path(kind, account, key).hex())
for v in [b"", b"value", b"v" * 200]:
    print("value", v.hex() or "-", value(v).hex())
print("""# root N: the state root of N leaves: kind 1, account 7, for i from 0 to N - 1 the key i
# and the value i. A leaf is H(52, path, value hash); a fork H(53, bit 1 byte, the side with 0
# at that bit, the side with 1), bit 0 the highest of the path's first byte; a tree of one leaf
# is the leaf; the root is H(57, N 8 bytes, tree), and 20 zero bytes for no leaf.""")
for n in [0, 1, 2, 3, 17, 300]:
    print("root", n, root(state(n)).hex())
print("""# bits PATH...: the state root of leaves with these paths, each with H(51, path) as value hash""")
low, lowest, middle, high = bytes(20), bytes(19) + b"\x01", bytes(9) + b"\x10" + bytes(10), b"\x80" + bytes(19)
for ps in [[low, lowest], [low, high], [low, middle], [low, lowest, middle, high]]:
    print("bits", *(p.hex() for p in ps), root({bits(p): value(p) for p in ps}).hex())
print("""# proof N KEY: the proof of key KEY (as for root) in the tree of root N: the count 8 bytes, the
# path and the value hash of the leaf the key's bits lead to, the forks on the way (a set bit for
# each, bit 0 the highest of the first byte), and the other side of each, from the leaf up.
# Where the path is not the key's, the key has no leaf.""")
for n, key in [(1, 0), (1, 9), (17, 3), (17, 40), (300, 299)]:
    print("proof", n, key, prove(state(n), bits(path(1, 7, four(key)))).hex())
print("""# events N: the event root of N events: emitter 7, key i, value i. A leaf is H(52, path of kind
# 2, value hash). Level by level pairs are joined, H(56, left, right), and an odd last one goes up
# as it is; the root is H(58, N 8 bytes, tree), and 20 zero bytes for none.""")
for n in [0, 1, 2, 3, 5, 6, 7, 8, 300]:
    print("events", n, ordered(0x58, [event(i) for i in range(n)]).hex())
print("""# range N: the same tree with 59 over N leaves, leaf b being the event root of b % 3 events""")
for n in [1, 2, 3, 7]:
    print("range", n, ordered(0x59, [ordered(0x58, [event(i) for i in range(b % 3)]) for b in range(n)]).hex())
print("""# header N M: merkleRoot over root N and events M: SHA-256(55, state root, event root), whole""")
for n, m in [(0, 0), (17, 0), (0, 3), (17, 3)]:
    print("header", n, m, sha256(b"\x55" + root(state(n)) + ordered(0x58, [event(i) for i in range(m)])).hexdigest())
print("""# shows ROOT KEY PROOF RESULT: what these bytes show of key KEY (as for root) under the state
# root ROOT: the value's hash, "absent", or "nothing", which a checker must refuse. Of these, in
# order: the tree with no leaf; true proofs; a value hash of 20 zero bytes, though the root has it;
# a key that goes another way than the leaf at a fork; another count; no count and yet a leaf; a
# hash too few, and too many, for the forks; a length that is none.""")
key_bits = lambda i: bits(path(1, 7, four(i)))
t17, p3 = state(17), prove(state(17), key_bits(3))
removed = {key_bits(0): bytes(20)}
none, nothing = bytes(68), "nothing"
for r, key, proof, result in [
    (bytes(20), 0, none, "absent"),
    (root(t17), 3, p3, value(four(3)).hex()),
    (root(t17), 40, prove(t17, key_bits(40)), "absent"),
    (root(removed), 0, prove(removed, key_bits(0)), nothing),
    (root(removed), 1, prove(removed, key_bits(1)), nothing),
    (root(t17), 3, prove(t17, key_bits(4)), nothing),
    (root(t17), 3, b"\x12" + p3[1:], nothing),
    (root(t17), 3, none, nothing),
    (bytes(20), 3, bytes(8) + p3[8:], nothing),
    (root(t17), 3, p3[:-20], nothing),
    (root(t17), 3, p3 + bytes(20), nothing),
    (root(t17), 3, p3[:-1], nothing),
    (root(t17), 3, p3[:67], nothing),
]:
    print("shows", r.hex(), key, proof.hex(), result)
print("""# at TREE N EVENT PROOF yes|no: whether these bytes show the event EVENT (as for events) under the
# root of N events, TREE being 58, or under the same tree with 59: the place from 0 and the count,
# 8 bytes each, and the other side of each join from the leaf up. The ones refused: another place;
# a place past the end; another count; a hash too few and too many; another tree; a length that
# is none.""")
list_of = lambda n: [event(i) for i in range(n)]
for n, i in [(1, 0), (2, 1), (5, 4), (7, 2), (7, 6), (300, 299)]:
    print("at 58", n, i, place(list_of(n), i).hex(), "yes")
p7 = place(list_of(7), 6)
for tree, proof in [(58, b"\x05" + p7[1:]), (58, b"\x07" + p7[1:]), (58, p7[:8] + b"\x08" + p7[9:]),
                    (58, p7[:-20]), (58, p7 + bytes(20)), (59, p7), (58, p7[:-1]), (58, p7[:15])]:
    print("at", tree, 7, 6, proof.hex(), "no")
