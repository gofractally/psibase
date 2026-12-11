#!/usr/bin/env python3
"""What tests/walk.sh needs of Bitcoin, with no Bitcoin node: regtest blocks
mined here (real double-SHA256 proof of work at regtest's target), a payment
to an address, transaction ids and Merkle proofs.

  bitcoin.py init STATE N          mine N blocks from the zero hash; STATE keeps the chain
  bitcoin.py mine STATE [ROOT]     mine one block on the tip, committing to ROOT (64 hex); prints {"raw","id"}
  bitcoin.py policy R1 R2 R3       the bridge's policy for regtest on three public roots (xpub...), as JSON
  bitcoin.py pay SCRIPT SATS       a transaction paying SATS to SCRIPT (hex); prints {"raw","txid"}
  bitcoin.py txid RAW              the id of a transaction (witness data is not part of it)
  bitcoin.py proof TXID            a block of two transactions, another one and TXID: {"root","siblings","position"}
"""
import hashlib, json, struct, sys, time

BITS = 0x207FFFFF
TARGET = 0x7FFFFF << (8 * (0x20 - 3))
ALPHABET = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"


def sha256d(data):
    return hashlib.sha256(hashlib.sha256(data).digest()).digest()


def mine(parent, when, root):
    nonce = 0
    while True:
        raw = struct.pack("<I", 0x20000000) + parent + root + struct.pack("<III", when, BITS, nonce)
        if int.from_bytes(sha256d(raw), "little") <= TARGET:
            return raw
        nonce += 1


def shown(raw):
    return {"raw": raw.hex(), "id": sha256d(raw)[::-1].hex()}


def base58check_decode(text):
    number = 0
    for char in text:
        number = number * 58 + ALPHABET.index(char)
    data = number.to_bytes(82, "big")
    assert sha256d(data[:-4])[:4] == data[-4:], "not a base58check string of 78 bytes"
    return data[:-4]


def base58check_encode(data):
    data += sha256d(data)[:4]
    number, text = int.from_bytes(data, "big"), ""
    while number:
        number, digit = divmod(number, 58)
        text = ALPHABET[digit] + text
    return text


def varint(data, at):
    first = data[at]
    if first < 0xFD:
        return first, at + 1
    size = {0xFD: 2, 0xFE: 4, 0xFF: 8}[first]
    return int.from_bytes(data[at + 1 : at + 1 + size], "little"), at + 1 + size


def txid(raw):
    """The id: the double hash of the transaction WITHOUT its witness data."""
    segwit = raw[4:6] == b"\x00\x01"
    at = start = 6 if segwit else 4
    count, at = varint(raw, at)
    for _ in range(count):
        at += 36
        length, at = varint(raw, at)
        at += length + 4
    count, at = varint(raw, at)
    for _ in range(count):
        at += 8
        length, at = varint(raw, at)
        at += length
    return sha256d(raw[:4] + raw[start:at] + raw[-4:])[::-1].hex()


command = sys.argv[1]
if command == "init":
    count = int(sys.argv[3])
    # The last block and what is mined on it stay within the two hours a
    # header may be ahead of the chain's clock.
    parent, when, blocks = bytes(32), int(time.time()) - 600 * (count + 6), []
    for n in range(count):
        raw = mine(parent, when, bytes([n + 1]) * 32)
        blocks.append(shown(raw))
        parent, when = sha256d(raw), when + 600
    json.dump(blocks, open(sys.argv[2], "w"))
elif command == "mine":
    blocks = json.load(open(sys.argv[2]))
    last = bytes.fromhex(blocks[-1]["raw"])
    root = bytes.fromhex(sys.argv[3]) if len(sys.argv) > 3 else bytes([len(blocks) % 251 + 1]) * 32
    raw = mine(sha256d(last), struct.unpack("<I", last[68:72])[0] + 600, root)
    blocks.append(shown(raw))
    json.dump(blocks, open(sys.argv[2], "w"))
    print(json.dumps(blocks[-1]))
elif command == "policy":
    # A provider publishes its key as Bitcoin's main network writes one
    # (xpub...); the policy names it as regtest does (tpub...): the same
    # key, with the test networks' four version bytes.
    xpubs = [base58check_encode(bytes.fromhex("043587cf") + base58check_decode(root)[4:]) for root in sys.argv[2:5]]
    print(json.dumps({"network": "regtest", "xpubs": xpubs, "fee_rate": 2, "max_fee_rate": 100, "service_fee": 100, "min_withdrawal": 10000,
                      "min_deposit": 1000, "dust": 1000, "batch_seconds": 300, "batch_size": 1, "max_inputs": 64}))
elif command == "pay":
    script = bytes.fromhex(sys.argv[2])
    raw = (struct.pack("<I", 2) + b"\x01" + bytes([9]) * 32 + struct.pack("<I", 0) + b"\x00" + b"\xff" * 4
           + b"\x01" + struct.pack("<Q", int(sys.argv[3])) + bytes([len(script)]) + script + struct.pack("<I", 0))
    print(json.dumps({"raw": raw.hex(), "txid": txid(raw)}))
elif command == "txid":
    print(txid(bytes.fromhex(sys.argv[2])))
elif command == "proof":
    other = bytes([0xAB]) * 32
    print(json.dumps({"root": sha256d(other + bytes.fromhex(sys.argv[2])[::-1]).hex(), "siblings": [other[::-1].hex()], "position": 1}))
else:
    sys.exit(__doc__)
