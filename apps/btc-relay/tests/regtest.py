#!/usr/bin/env python3
"""Mines regtest block headers for tests/walk.sh: real double-SHA256 proof
of work at regtest's target (bits 0x207fffff), ten minutes apart, the last
one a few minutes before now. No Bitcoin node is involved.

  regtest.py chain N              N headers from the zero hash (heights 0..N-1)
  regtest.py extend FILE N SALT   N headers on the last header of FILE
  regtest.py nowork FILE          one header on the first header of FILE's parent chain, WITHOUT work
  regtest.py stray                one mined header on a block that does not exist

Each prints a JSON list of {"raw": 80 bytes as hex, "id": the block hash}.
"""
import hashlib, json, struct, sys, time

BITS = 0x207FFFFF
TARGET = 0x7FFFFF << (8 * (0x20 - 3))


def block_hash(raw):
    return hashlib.sha256(hashlib.sha256(raw).digest()).digest()


def header(parent, when, salt, work=True):
    """`parent`: the parent's hash as bytes in header order."""
    nonce = 0
    while True:
        raw = struct.pack("<I", 0x20000000) + parent + bytes([salt]) * 32 + struct.pack("<III", when, BITS, nonce)
        met = int.from_bytes(block_hash(raw), "little") <= TARGET
        if met == work:
            return raw
        nonce += 1


def out(raws):
    print(json.dumps([{"raw": r.hex(), "id": block_hash(r)[::-1].hex()} for r in raws]))


def run(parent, when, count, salt):
    raws = []
    for _ in range(count):
        raw = header(parent, when, salt)
        raws.append(raw)
        parent, when = block_hash(raw), when + 600
    return raws


def last(path):
    raw = bytes.fromhex(json.load(open(path))[-1]["raw"])
    return block_hash(raw), struct.unpack("<I", raw[68:72])[0] + 600


command = sys.argv[1]
if command == "chain":
    count = int(sys.argv[2])
    # The last of these and of what is put on them stay within the two
    # hours a header may be ahead of the chain's clock, and the tip within
    # the six hours after which the relay is stale.
    out(run(bytes(32), int(time.time()) - 600 * (count + 2), count, 0))
elif command == "extend":
    parent, when = last(sys.argv[2])
    out(run(parent, when, int(sys.argv[3]), int(sys.argv[4])))
elif command == "nowork":
    first = bytes.fromhex(json.load(open(sys.argv[2]))[0]["raw"])
    out([header(first[4:36], struct.unpack("<I", first[68:72])[0], 9, work=False)])
elif command == "stray":
    out([header(bytes([7]) * 32, int(time.time()) - 600, 0)])
else:
    sys.exit(__doc__)
