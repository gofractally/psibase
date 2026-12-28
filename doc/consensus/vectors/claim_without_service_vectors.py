#!/usr/bin/env python3
"""A claim that names no code, in bytes, and where its proof is held to it (../header-v2.md,
section 4, L4; gofractally/psibase#3275), and the maker of the vector file beside it:

    claim-without-service.json   the packing of the claim that names no code, of a state
                                 signature under it, and for each place a proof is held to
                                 such a claim, the proofs that are taken and refused

    claim_without_service_vectors.py OUTPUT_DIRECTORY
    claim_without_service_vectors.py --check [DIRECTORY]

It puts the two packings together byte by byte from the frame written below, not from a node
program (it imports no node's code): the file is a further reading of the rule, and each
node's test packs the same values and compares. `--check` writes nothing: it compares what it
would write with the file in DIRECTORY (the directory of this program where none is given),
byte for byte, and exits 1 where they differ.

The file's name and the words of the refusal are from when a claim named its checker by an
account; they are kept.

Python 3, standard library only.
"""
import json
import os
import sys

FILE = "claim-without-service.json"

# ---------------------------------------------------------------------------------------------
# The bytes
# ---------------------------------------------------------------------------------------------


def u32(value):
    return value.to_bytes(4, "little")


def packed_claim(verifier, raw_data):
    """A claim {verifier, rawData}: the size of its fixed part (the 32 bytes of the hash and
    the place of `rawData`: 36), the hash, where `rawData` begins counted from the end of the
    size (36: directly behind the fixed part), and `rawData`. An empty `rawData` has its
    place and no bytes."""
    assert len(verifier) == 32
    return u32(36) + verifier + u32(36) + raw_data


def packed_state_signature(account, claim, raw_data):
    """A state signature {account, claim, rawData}: the size of its fixed part (the account's
    8 bytes and two places: 16), the account's number least significant byte first, where
    the claim begins and where `rawData` begins, each counted from the end of the size, then
    the claim and `rawData`."""
    fixed = 16
    return (u32(fixed) + account.to_bytes(8, "little") + u32(fixed) + u32(fixed + len(claim))
            + claim + raw_data)


# The claim that names no code: 32 zero bytes and no data.
NO_CODE = packed_claim(bytes(32), b"")

# The account `prod`, as its number.
PROD = 0x61CDE00000000000

# ---------------------------------------------------------------------------------------------
# The cases
# ---------------------------------------------------------------------------------------------

DEFINITION = ("doc/consensus/header-v2.md, section 4, L4: a claim that names no code (its "
              "`verifier` is 32 zero bytes) has exactly the empty proof.")

NOTE = [
    "`claim` is the packing of the claim {verifier: 32 zero bytes, rawData: empty}: what a "
    "producer without a key has in the producers' set.",
    "Each case: where a proof is held to such a claim, the proof (hex), and whether it is "
    "accepted. `refused` there means: a block signed so is refused by every node that runs "
    "it; a commit to a delta set so signed refuses the block that holds it; for a message or "
    "a signature in a BlockConfirm the check of the signature fails, as for any signature "
    "that does not verify; a state signature of a snapshot (in a file's footer, in a "
    "transfer, as message 42) is not counted, as one that does not verify.",
    "`stateSignature`: the packing of the StateSignature {account: \"prod\", claim, rawData: "
    "empty}, the one such a producer's node makes and a snapshot of its chain holds.",
    "A TRANSACTION's claim that names no code is refused whatever its proof, the empty one "
    "too: a transaction's claim is checked by running the code it names, and there is none. "
    "That was so before this rule.",
    "`why` is the Rust node's text and is not consensus. Its words, and this file's name, are "
    "from when a claim named its checker by an account; they are kept.",
]

BLOCK = "a block's signature"
COMMIT = "a commit to a delta set"
MESSAGE = "a signed message (prepare, commit, view change) and a signature in a BlockConfirm"
STATE = "a state signature of a snapshot"
TRANSACTION = "a transaction's claim"

# (where, the proof in hex, whether it is accepted)
CASES = [
    (BLOCK, "", True),
    (BLOCK, "07", False),
    (BLOCK, "00", False),
    (COMMIT, "", True),
    (COMMIT, "07", False),
    (MESSAGE, "", True),
    (MESSAGE, "07", False),
    (STATE, "", True),
    (STATE, "07", False),
    (STATE, "00", False),
    (TRANSACTION, "", False),
    (TRANSACTION, "07", False),
]

WHY = "a claim that names no service has the empty proof"


def file_bytes():
    cases = [{"where": where, "proof": proof, "outcome": "accepted" if taken else "refused"}
             for where, proof, taken in CASES]
    members = [
        ("definition", DEFINITION),
        ("note", NOTE),
        ("claim", NO_CODE.hex()),
        ("stateSignature", packed_state_signature(PROD, NO_CODE, b"").hex()),
        ("cases", cases),
        ("why", WHY),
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
        sys.exit("usage: claim_without_service_vectors.py OUTPUT_DIRECTORY | "
                 "claim_without_service_vectors.py --check [DIRECTORY]")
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
        sys.exit("%s is not what claim_without_service_vectors.py writes: they first differ at "
                 "byte %d (line %d)" % (path, at, stored[:at].count(b"\n") + 1))


if __name__ == "__main__":
    main()
