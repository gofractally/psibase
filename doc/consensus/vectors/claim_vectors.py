#!/usr/bin/env python3
"""Reference for the bytes of gofractally/psibase#3275 (changes 1 to 3) and the generator of
six vector files beside it:

    signed-transaction.json   the transaction's header, its id, what a key signs, the one byte
                              that names a block
    claim-gas.json            the 16-bit budget, the limit in force, the sum over a
                              transaction's claims, the row that keeps the limit
    code-hash.json            the hash that names verify code, and the one action a node
                              enters such code with
    stored-code.json          code as one Brotli stream, and the size its uploader states
    code-window.json          the window the tools' compressor states for a module of a length
                              (the tools' choice, no rule of the chain)
    checkers.json             what a node answers to GET /common/checkers: the chain's key
                              checkers and the code each holds

    claim_vectors.py OUTPUT_DIRECTORY
    claim_vectors.py --check [DIRECTORY]

The first writes the six files into OUTPUT_DIRECTORY. The second WRITES NOTHING: it makes the
six in memory and compares each, byte for byte, with the file of that name in DIRECTORY
(without one: the folder this script is in, where the committed files are), names every file
that differs or is not there, and ends with status 1 where there is one. It is what holds
this script to the files beside it: a change to the script that changes a file, or a file
changed by hand (its line endings too), fails.

It packs the few records it needs by itself (it imports neither node's library), so that the
files are a third reading of the rules, not a copy of one implementation.
"""
import hashlib
import json
import os
import struct
import sys

# ---------------------------------------------------------------------------------------------
# The few packed records (PSSZ), as doc/consensus/vectors and rust-twins.json show them
# ---------------------------------------------------------------------------------------------

I64_MIN, I64_MAX = -(2**63), 2**63 - 1


def sha256(b):
    return hashlib.sha256(b).digest()


def u32(n):
    return struct.pack("<I", n)


def tapos(expiration, flags, ref_block_index, claim_budget):
    """13 bytes: expiration (i64 seconds), flags (u16), refBlockIndex (u8), claimBudget (u16)."""
    return struct.pack("<qHBH", expiration, flags, ref_block_index, claim_budget)


def signing_head(head_num, head_time, ref_block_index, ref_block_num, ref_block_id, is_final,
                 claim_gas_limit, claim_gas_setup):
    """What a signer reads (not consensus; it may gain members, so the size of its fixed part
    goes first (today the eight members, 66 bytes; a gained member adds a one-byte slot there
    and its value after the fixed part); PSSZ writes that size and each slot in one byte for a
    record whose inferred bound is at most 255):
    67 bytes = the byte 66, then headNum (u32), headTime (i64 seconds), refBlockIndex (u8),
    refBlockNum (u32), refBlockId (32), isFinal (one byte, 0 or 1), claimGasLimit (u64),
    claimGasSetup (u64)."""
    assert len(ref_block_id) == 32
    members = (struct.pack("<IqBI", head_num, head_time, ref_block_index, ref_block_num)
               + ref_block_id + struct.pack("<BQQ", 1 if is_final else 0, claim_gas_limit,
                                            claim_gas_setup))
    assert len(members) == 66
    return bytes([66]) + members


def action(sender, service, method, raw):
    """sender, service, method: the 8 bytes of each number, least significant first."""
    assert len(sender) == len(service) == len(method) == 8
    return u32(28) + sender + service + method + u32(28) + raw


def login_data(root_host, nonce):
    """The data of a sign-in's one action, loginSys: rootHost (text), nonce (u32). 8 as a u32
    (the size of the fixed part), the offset of the text from the start of the fixed part (8),
    the nonce, then the text's bytes with no length before them."""
    return u32(8) + u32(8) + u32(nonce) + root_host.encode()


def claim(named, raw):
    """A claim (doc/consensus/claims-build.md, H.2): 36 as a u32 (the size of the fixed part:
    the 32 bytes and one offset), the hash of the code that checks the claim, 36 as a u32
    (where rawData begins, from the start of the fixed part), then rawData to the end."""
    assert len(named) == 32
    return u32(36) + named + u32(36) + raw


# What a reader refuses a claim's bytes with. The texts are those of the Rust library's
# reader of a record; a reader in another language need only refuse.
CUTS = "pssz: header cuts a known field"
MISSING = "pssz: required record field missing"
PARTIAL = "pssz: partial unknown optional slot"
NO_OFFSET = "pssz: invalid record payload offset"
TRUNCATED = "pssz: record fixed region truncated"


def read_claim(packed):
    """THE FORMAT'S READER OF A RECORD, FOR A CLAIM (the 32 bytes, then the offset of rawData).
    The rule is the format's own (PSSZ: external/psio/docs/pssz-optional-evolution.md, and
    pssz-spec.md, 7.3 and 7.4): a record's fixed part may be LONGER than a reader knows, by
    whole places of 4 bytes, each an offset; "The first payload begins at the writer's
    fixed-region size; offsets are monotone, within the enclosing value"; "A header that
    cuts through a known slot or omits a required field is invalid". What a longer fixed
    part names beyond rawData, this reader drops.

    Returns (the 32 bytes, rawData, the bytes dropped), or the text of the refusal."""
    if len(packed) < 4:
        return "pssz: record header truncated"
    fixed = int.from_bytes(packed[:4], "little")
    body = packed[4:]
    if fixed > len(body):
        return TRUNCATED
    if fixed > 36 and (fixed - 36) % 4:
        return PARTIAL
    at = 0
    for size in (32, 4):
        if size > fixed - at:
            # the fixed part ends inside this member, or before it begins
            return CUTS if at != fixed else MISSING
        at += size
    places = [int.from_bytes(body[i:i + 4], "little") for i in range(32, fixed, 4)]
    if places[0] != fixed:
        return NO_OFFSET
    for before, place in zip(places, places[1:]):
        if place < before:
            return NO_OFFSET
    if places[-1] > len(body):
        return NO_OFFSET
    ends = places[1] if len(places) > 1 else len(body)
    return body[:32], body[places[0]:ends], body[ends:]


def packed_list(items):
    """A list of records of varying size: one 4-byte offset for each, then the records."""
    out, at = b"", 4 * len(items)
    for item in items:
        out += u32(at)
        at += len(item)
    return out + b"".join(items)


def transaction(tapos_bytes, actions, claims):
    a, c = packed_list(actions), packed_list(claims)
    fixed = len(tapos_bytes) + 8
    return u32(fixed) + tapos_bytes + u32(fixed) + u32(fixed + len(a)) + a + c


def signed_transaction(packed_transaction, proofs):
    """The record that is pushed (`SignedTransaction`): the packed transaction as a byte list,
    the proofs, and no subjectiveData. That last member is absent and takes no bytes: the
    fixed part is the two offsets before it. So: 8 as a u32, the offset of the transaction
    from the start of the fixed part (8), the offset of the proofs, the transaction's bytes
    with no length before them, then the proofs: one 4-byte offset for each, counted from the
    start of the list, then their bytes."""
    return (u32(8) + u32(8) + u32(8 + len(packed_transaction)) + packed_transaction
            + packed_list(proofs))


TAG = b"psibase:transaction:v1"
NO_BLOCK = bytes(32)


def signed_hash(block_id, transaction_id):
    assert len(TAG) == 22 and len(block_id) == 32 and len(transaction_id) == 32
    pre = TAG + block_id + transaction_id
    return pre, sha256(pre)


def block_id(number, text):
    """An id as a node forms it: the number in 4 bytes, most significant first, then 28 bytes
    of a hash. The hash here is of a fixed text: these ids are made up, which is enough for a
    function of the id's bytes."""
    return struct.pack(">I", number) + sha256(text.encode())[4:]


# ---------------------------------------------------------------------------------------------
# The byte that names a block, and the record a node keeps
# ---------------------------------------------------------------------------------------------

FIRST_BLOCK = 2  # the block a chain is booted with


def slots_written(number):
    """The slots of the record written when block `number` becomes the head."""
    out = [number & 0x7F]
    if number & 0x1FFF == 0:
        out.append(((number >> 13) & 0x7F) | 0x80)
    if number == FIRST_BLOCK:
        # no block has the number 0: the chain's first block stands in its slot, so that a
        # young chain has an old block to name
        out.append(0x80)
    return out


def named_block(head, index):
    """The block a transaction names with `index` when the head is `head`, or None if the slot
    was never written."""
    if index < 0x80:
        n = head - ((head - index) & 0x7F)
        return n if n >= FIRST_BLOCK else None
    k = index & 0x7F
    m = head >> 13                    # the newest multiple of 8,192 is m * 8192
    q = m - ((m - k) & 0x7F)
    if q >= 1:
        return q << 13
    return FIRST_BLOCK if q == 0 and head >= FIRST_BLOCK else None


def head_named(head, final, held_from):
    """What a node answers a signer: (index, number, is final). The newest final block while
    the record still holds it, the head being less than 128 blocks past it; otherwise the head,
    final only if it is the final block. `held_from`: the record holds no block before it."""
    if FIRST_BLOCK <= final < head and head - final < 128 and final >= held_from:
        return final & 0x7F, final, True
    return head & 0x7F, head, final == head


def check_named_block():
    slots = {}
    head = FIRST_BLOCK
    checked = 0
    stops = set(range(FIRST_BLOCK, 400)) | {8191, 8192, 8193, 16383, 16384, 24576, 1048575, 1048576,
                                            1048577, 1056768, 2097152}
    # walk only the blocks that write a slot we look at: every block writes a recent slot, so
    # walk them all up to the last stop (2 million steps is quick)
    last = max(stops)
    while head <= last:
        for s in slots_written(head):
            slots[s] = head
        if head in stops:
            for index in range(256):
                assert named_block(head, index) == slots.get(index), (head, index)
                checked += 1
        head += 1
    return checked


# ---------------------------------------------------------------------------------------------
# The budget
# ---------------------------------------------------------------------------------------------

TOP = 1_048_512
REACH = 1 << 20  # no block a transaction may name is this far behind the head


def value(p):
    assert 0 <= p <= 0xFFFF
    e, m = p >> 13, p & 0x1FFF
    return m if e == 0 else (8192 + m) << (e - 1)


def gas(limit, p):
    return limit * value(p) // TOP


def smallest(limit, needed):
    if gas(limit, 0xFFFF) < needed:
        return None
    lo, hi = 0, 0xFFFF
    while lo < hi:
        mid = (lo + hi) // 2
        if gas(limit, mid) >= needed:
            hi = mid
        else:
            lo = mid + 1
    return lo


def in_force(record, named):
    """record: (limit, setup, previousLimit, previousSetup, changeBlock). The pair in force at
    the block a transaction names. With no block named (named is None) the answer is the
    current pair: what a node holds a service's question to. A sign-in names no block either
    and is not held through this: the node that checks it goes by the pair of its own signing
    head (doc/consensus/claims-build.md, 3.5)."""
    limit, setup, p_limit, p_setup, change = record
    if named is None or named >= change:
        return limit, setup
    return p_limit, p_setup


def may_change(record, block):
    """May the pair change in block `block`? Yes while the current and the previous pair are
    equal (every block a transaction can name is then under the same pair, so nothing is
    forgotten: a chain that never changed them, whatever changeBlock says), or once the last
    change is REACH blocks back."""
    limit, setup, p_limit, p_setup, change = record
    return (limit, setup) == (p_limit, p_setup) or block - change >= REACH


def changed(record, block, new_limit, new_setup):
    limit, setup, _, _, _ = record
    return (new_limit, new_setup, limit, setup, block)


CLAIM_GAS_TABLE = 32
# PROVISIONAL DEFAULTS FROM MEASUREMENT ON TWO HOSTS (claims-build.md, 4.1, "The numbers"), as
# in the Rust library: the pair of a chain that never set one, which a chain changes by
# writing table 32. The record of a chain with no row in table 32 is this pair as both pairs
# and the change block 0.
DEFAULT_LIMIT, DEFAULT_SETUP = 4_294_967_296, 1_000_000
DEFAULT_RECORD = (DEFAULT_LIMIT, DEFAULT_SETUP, DEFAULT_LIMIT, DEFAULT_SETUP, 0)

ROW_FORMAT = "ClaimGasRow has invalid format"
ROW_KEY = "ClaimGasRow has incorrect key"
ROW_WITHOUT_PAIR = "ClaimGasRow changes its record without its pair"
ROW_TOO_SOON = "the claim gas pair changed less than 1,048,576 blocks ago"
ROW_NOT_RECORDED = "ClaimGasRow does not record its change"
ROW_REMOVED = "the claim gas record is not removed"
ROW_NO_CLAIM = "a transaction with no claim does not change the claim gas pair"
ROW_NOT_ACCEPTED = ("this transaction's proofs are not accepted under the claim gas pair it "
                    "writes: ")


def claim_gas_key():
    """The one key of native table 32: the table (2 bytes, most significant first) and the
    index (zero)."""
    return CLAIM_GAS_TABLE.to_bytes(2, "big") + bytes(1)


def claim_gas_row(record):
    """The row: limit, setup, previousLimit, previousSetup (8 bytes each) and changeBlock (4),
    least significant byte first, one after the other: 36 bytes. Its definition will not
    change."""
    return struct.pack("<QQQQI", *record)


def claim_gas_put(before, block, key, value):
    """What a service's put of `value` under `key` in block `block` is refused with, or None.
    `before` is the record there: the default record where there is no row."""
    if len(value) != 36:
        return ROW_FORMAT
    if key != claim_gas_key():
        return ROW_KEY
    row = struct.unpack("<QQQQI", value)
    if row[:2] == before[:2]:
        # The pair that is in force already: the record is put again, and nothing else of it
        # may differ.
        return None if row == before else ROW_WITHOUT_PAIR
    if not may_change(before, block):
        return ROW_TOO_SOON
    if row != changed(before, block, row[0], row[1]):
        return ROW_NOT_RECORDED
    return None


PAGES_A_SETUP = 4


def page(setup):
    """What one 64 KiB page of memory that an instance of verify code holds costs: the setup
    divided by 4, rounded down."""
    return setup // PAGES_A_SETUP


def run_used(setup, counted, called, pages):
    """What a claim's run used under a pair: what it counted, the setup of each code it called,
    and the charge of each page its instances held."""
    return counted + called * setup + pages * page(setup)


def claim_gas_changed_by(written, pattern, counted, called, pages):
    """What a put that CHANGES the pair to `written` is refused with for the transaction that
    makes it, or None: the transaction's own proofs have to be accepted under the pair it
    writes. `pattern` is its claimBudget; for each of its claims, `counted` is what the claim's
    run used but for what hangs on the pair, `called` how many codes it called (each drew one
    setup) and `pages` how many pages of memory its instances held (each drew a quarter of the
    setup). The runs are not made again: under `written` a run used
    counted + called * setup + pages * (setup // 4)."""
    if not counted:
        return ROW_NO_CLAIM
    used = [run_used(written[1], c, k, g) for c, k, g in zip(counted, called, pages)]
    _, outcome = budget_outcome(written[0], written[1], pattern, used)
    if outcome != "accepted":
        return ROW_NOT_ACCEPTED + outcome[len("refused: "):]
    return None


def budget_outcome(limit, setup, pattern, used):
    """used: the gas each claim's run draws beyond its setup, in the order of the claims."""
    g = gas(limit, pattern)
    n = len(used)
    if n == 0:
        return g, ("accepted" if pattern == 0 else
                   "refused: a transaction with no claim states the budget 0")
    if n * setup > g:
        return g, "refused: the budget is under the setup of its claims"
    cap = g - n * setup
    if any(u > cap for u in used):
        return g, "refused: a run is over the budget"
    if sum(used) > cap:
        return g, "refused: the runs together are over the budget"
    return g, "accepted"


# ---------------------------------------------------------------------------------------------
# The files
# ---------------------------------------------------------------------------------------------

ALICE = bytes.fromhex("00000000008f1709")
TOKENS = bytes.fromhex("00000000f46aa61f")
CREDIT = bytes.fromhex("000000000000483b")
LOGIN_SERVICE = bytes.fromhex("000000b8f5f1d21f")   # transact
LOGIN_SYS = bytes.fromhex("000000801be8b212")       # the method loginSys
EMPTY_MODULE = bytes.fromhex("0061736d01000000")
KEY = bytes.fromhex("3036301006072a8648ce3d020106052b8104000a03220002207bba70bc66309baa582a6ac120fd52"
                    "d68026c51f6326f8ccedcbd2c1b7eb82")


def code_hash(code):
    """What names code: the hash of its bytes, all 32."""
    return sha256(code)


def hx(b):
    return b.hex()


def signed_transaction_file():
    verifier = code_hash(EMPTY_MODULE)
    headers = []
    for expiration in (0, 1, 2**32 - 1, 1_700_000_000, I64_MIN, I64_MAX):
        headers.append((expiration, 0, 0, 0))
    for flags in (0, 1, 2, 3):
        headers.append((1_700_000_000, flags, 7, 0x2000))
    for index in (0, 2, 127, 128, 255):
        headers.append((1_700_000_000, 0, index, 0x2000))
    for budget in (0, 1, 0x1FFF, 0x2000, 0x89AB, 0xFFFF):
        headers.append((1_700_000_000, 0, 7, budget))
    seen, header_cases = set(), []
    for h in headers:
        if h in seen:
            continue
        seen.add(h)
        header_cases.append({"expiration": str(h[0]), "flags": h[1], "refBlockIndex": h[2],
                             "claimBudget": h[3], "packed": hx(tapos(*h))})

    def tx_case(name, tp, actions, claims, block_number, block, note=None):
        packed = transaction(tapos(*tp), actions, claims)
        tid = sha256(packed)
        pre, digest = signed_hash(block, tid)
        case = {"name": name,
                "tapos": {"expiration": str(tp[0]), "flags": tp[1], "refBlockIndex": tp[2],
                          "claimBudget": tp[3]},
                "transaction": hx(packed), "id": hx(tid),
                "namedBlock": block_number, "blockId": hx(block),
                "preimage": hx(pre), "signedHash": hx(digest)}
        if note:
            case["note"] = note
        return case

    credit = action(ALICE, TOKENS, CREDIT, bytes.fromhex("00017f80ff"))
    one_claim = [claim(verifier, KEY)]
    b387 = block_id(387, "signed-transaction.json: block 387")
    # The head a signer reads: the final block named (387, head 390), and a head that names
    # itself because no final block is near (not final).
    heads = []
    for name, head_num, ref_num, final in (("the newest final block is named", 390, 387, True),
                                           ("the head names itself", 387, 387, False)):
        heads.append({
            "name": name, "headNum": head_num, "headTime": "1800000000",
            "refBlockIndex": ref_num & 0x7F, "refBlockNum": ref_num, "refBlockId": hx(b387),
            "isFinal": final, "claimGasLimit": "4294967296", "claimGasSetup": "100000",
            "packed": hx(signing_head(head_num, 1_800_000_000, ref_num & 0x7F, ref_num, b387,
                                      final, 4_294_967_296, 100_000))})
    # Which block a node names for a signer, from its head, its newest final block and what
    # its record holds (the reader makes the ids: any id that begins with the number).
    head_named_cases = []
    for name, head_num, final_num, held_from in (
            ("3 blocks past the final block: it is named", 390, 387, 2),
            ("1 block past", 388, 387, 2),
            ("127 past: the last head whose record holds it", 514, 387, 2),
            ("128 past: its slot holds the head, which is named", 515, 387, 2),
            ("190 past", 390, 200, 2),
            ("the head is final: it names itself, and is final", 390, 390, 2),
            ("the record does not hold the final block: the head", 390, 387, 388),
            ("no block is final yet (1)", 5, 1, 2),
            ("no block is final yet (0)", 5, 0, 2),
            ("the first block is final", 5, 2, 2),
            ("the first block is the head and final", 2, 2, 2),
            ("the first block is the head, nothing final", 2, 0, 2),
            ("past a multiple of 8,192: the short slot is the one read", 8195, 8192, 2),
            ("a final number above the head is no final block", 390, 391, 2)):
        index, number, is_final = head_named(head_num, final_num, held_from)
        assert named_block(head_num, index) == number
        head_named_cases.append({"name": name, "headNum": head_num, "finalNum": final_num,
                                 "heldFrom": held_from, "refBlockIndex": index,
                                 "refBlockNum": number, "isFinal": is_final})
    b387_other = block_id(387, "signed-transaction.json: block 387 on another fork")
    b8192 = block_id(8192, "signed-transaction.json: block 8192")
    tx = [
        tx_case("one action, one claim, a recent block", (1_800_000_008, 0, 387 & 0x7F, 0x2000),
                [credit], one_claim, 387, b387),
        tx_case("the same transaction on a fork with another block 387",
                (1_800_000_008, 0, 387 & 0x7F, 0x2000), [credit], one_claim, 387, b387_other,
                "the id is the same; what a key signs is not"),
        tx_case("sequenced, an old block", (1_800_000_008, 2, (8192 >> 13) | 0x80, 0x2000),
                [credit], one_claim, 8192, b8192),
        tx_case("two actions, two claims", (1_800_000_008, 0, 387 & 0x7F, 0x4000),
                [credit, action(ALICE, TOKENS, CREDIT, b"")],
                [claim(verifier, KEY), claim(code_hash(b"another verifier"), b"\x01\x02")], 387, b387),
        tx_case("no claim", (1_800_000_008, 0, 387 & 0x7F, 0), [credit], [], 387, b387,
                "nothing signs it, and its budget is 0"),
        tx_case("a sign-in: it names no block", (1_800_000_008, 1, 0, 0x2000),
                [action(ALICE, LOGIN_SERVICE, LOGIN_SYS, login_data("psibase.io", 0x01020304))],
                one_claim,
                None, NO_BLOCK,
                "32 zero bytes stand where a block's id would; it carries flag 1 (do not "
                "broadcast) and is never in a block"),
    ]
    # The record as it is pushed. The proofs here are not signatures: any bytes, to pin the
    # packing (a proof of 64 bytes is the size of a secp256k1 signature; a proof may be empty).
    def some_bytes(text, size):
        return (sha256(text.encode()) + sha256((text + ", more").encode()))[:size]

    def pushed_case(name, packed, proofs):
        return {"name": name, "transaction": hx(packed), "proofs": [hx(p) for p in proofs],
                "packed": hx(signed_transaction(packed, proofs))}

    with_no_claim = transaction(tapos(1_800_000_008, 0, 387 & 0x7F, 0), [credit], [])
    with_one = transaction(tapos(1_800_000_008, 0, 387 & 0x7F, 0x2000), [credit], one_claim)
    with_two = transaction(tapos(1_800_000_008, 0, 387 & 0x7F, 0x4000),
                           [credit, action(ALICE, TOKENS, CREDIT, b"")],
                           [claim(verifier, KEY), claim(code_hash(b"another verifier"), b"\x01\x02")])
    pushed = [
        pushed_case("no claim, no proof", with_no_claim, []),
        pushed_case("one proof of 64 bytes", with_one, [some_bytes("proof 1", 64)]),
        pushed_case("two proofs, 64 and 3 bytes", with_two,
                    [some_bytes("proof 1", 64), b"\x01\x02\x03"]),
        pushed_case("one empty proof", with_one, [b""]),
        pushed_case("an empty proof before one of 64 bytes", with_two,
                    [b"", some_bytes("proof 2", 64)]),
    ]
    # A claim alone, member by member and packed (H.2). In JSON `verifier` is the 32 bytes as
    # 64 hex digits.
    def claim_case(name, named, raw, note=None):
        case = {"name": name, "verifier": hx(named), "rawData": hx(raw),
                "packed": hx(claim(named, raw))}
        if note:
            case["note"] = note
        return case

    claim_cases = [
        claim_case("a key's claim", verifier, KEY),
        claim_case("no rawData", code_hash(b"another verifier"), b""),
        claim_case("a hash whose first eight bytes are zero (made up): it names code as any "
                   "other does", bytes(8) + bytes(range(0x09, 0x21)), b"\x01\x02"),
        claim_case("32 zero bytes, which name no code", bytes(32), b"",
                   "a producer without a key has this claim, with the empty proof; a "
                   "transaction that holds it is refused by the node, not by the reader"),
    ]

    # BYTES OF THE FORM BEFORE THE WHOLE HASH ARE NO CLAIM (H.8, test 2). That form was 12 as
    # a u32 (the size of a fixed part of 8 bytes and one offset), the 8 bytes, 12 again, then
    # rawData. A reader refuses the transaction that holds one, at the size of the fixed part:
    # 12 ends inside the 32 bytes.
    def old_claim(raw):
        return u32(12) + verifier[:8] + u32(12) + raw

    def refused_case(name, claims, why, words):
        # (`words` is this program's own reading of the claims, by `read_claim`: the first
        # claim that is refused, and what with)
        read = [read_claim(c) for c in claims]
        assert [r for r in read if isinstance(r, str)][:1] == [words], (name, read)
        packed = transaction(tapos(1_800_000_008, 0, 387 & 0x7F, 0x2000 * len(claims)),
                             [credit], claims)
        proofs = [some_bytes("proof %d" % (i + 1), 64) for i in range(len(claims))]
        return {"name": name, "transaction": hx(packed), "proofs": [hx(p) for p in proofs],
                "packed": hx(signed_transaction(packed, proofs)), "why": why, "words": words}

    def shaped(fixed, places, after):
        """A claim's bytes written out: the size of its fixed part, the 32 bytes, what stands
        in the fixed part after them, what stands after the fixed part."""
        return u32(fixed) + verifier + b"".join(u32(p) for p in places) + after

    data = b"\xd1\xd2"

    # The third case is for a reader that does not read the size of the fixed part and takes
    # the 32 bytes and the offset where a claim of 32 bytes has them: this claim of the old
    # form has 36 there, and everything after its first four bytes is a claim of 32 bytes.
    looks_whole = old_claim(bytes(range(0x40, 0x54)) + u32(36) + b"\x01\x02")
    assert looks_whole[:4] == u32(12)
    assert looks_whole[4:] == claim(looks_whole[4:36], b"\x01\x02")[4:]
    refused = [
        refused_case("one claim of the form before the whole hash", [old_claim(KEY)],
                     "the claim's fixed part is 12: 8 bytes and one offset", CUTS),
        refused_case("two claims, the second of the form before the whole hash",
                     [claim(verifier, KEY), old_claim(KEY)],
                     "the second claim's fixed part is 12", CUTS),
        refused_case("a claim of the form before the whole hash whose bytes after the size "
                     "are those of a claim of 32 bytes", [looks_whole],
                     "the claim's fixed part is 12. A reader that skips that number finds 32 "
                     "bytes, then 36 where the offset of rawData would be, then two bytes: it "
                     "takes what is refused", CUTS),
        # EVERY OTHER SIZE UNDER 36, each with the whole body of a claim of 32 bytes behind
        # it: a reader that refuses 12 alone takes them.
        refused_case("a fixed part of 0", [shaped(0, [36], data)],
                     "the fixed part ends before the 32 bytes begin", MISSING),
        refused_case("a fixed part of 13", [shaped(13, [36], data)],
                     "the fixed part ends inside the 32 bytes", CUTS),
        refused_case("a fixed part of 32", [shaped(32, [36], data)],
                     "the fixed part ends before the offset of rawData begins", MISSING),
        refused_case("a fixed part of 35", [shaped(35, [36], data)],
                     "the fixed part ends inside the offset of rawData", CUTS),
        # OVER 36 a fixed part grows by whole places of 4 bytes
        refused_case("a fixed part of 37", [shaped(37, [37], b"\x00" + data)],
                     "one byte over 36 is no whole place of 4 bytes", PARTIAL),
        refused_case("a fixed part of 38", [shaped(38, [38], b"\x00\x00" + data)],
                     "two bytes over 36 are no whole place of 4 bytes", PARTIAL),
        refused_case("a fixed part of 39", [shaped(39, [39], b"\x00\x00\x00" + data)],
                     "three bytes over 36 are no whole place of 4 bytes", PARTIAL),
        # AT 36 the offset is 36
        refused_case("a fixed part of 36 and an offset of 38",
                     [shaped(36, [38], b"\xee\xee" + data)],
                     "two bytes would stand between the fixed part and rawData: rawData "
                     "begins at once after the fixed part", NO_OFFSET),
        refused_case("a fixed part of 36 and an offset of 32", [shaped(36, [32], data)],
                     "the offset points into the fixed part", NO_OFFSET),
        refused_case("a fixed part of 36 and an offset of 0", [shaped(36, [0], data)],
                     "the offset points at the fixed part's first byte", NO_OFFSET),
        refused_case("a fixed part of 36 and an offset one past the end of the claim",
                     [shaped(36, [36 + len(data) + 1], data)],
                     "the offset is not 36, and points past the claim's last byte",
                     NO_OFFSET),
        # A LONGER FIXED PART whose places are not offsets in order
        refused_case("a fixed part of 40 whose first place is 36",
                     [shaped(40, [36, 40 + len(data)], data)],
                     "the offset of rawData is not the size of the fixed part, 40: it points "
                     "into the fixed part", NO_OFFSET),
        refused_case("a fixed part of 40 whose second place is before the first",
                     [shaped(40, [40, 39], data)],
                     "the second place, 39, is under the first, 40: the places are offsets "
                     "in order", NO_OFFSET),
        refused_case("a fixed part of 40 whose second place is past the end of the claim",
                     [shaped(40, [40, 40 + len(data) + 1], data)],
                     "the second place points past the claim's last byte", NO_OFFSET),
    ]
    assert {case["words"] for case in refused} == {CUTS, MISSING, PARTIAL, NO_OFFSET}

    # A LONGER FIXED PART THAT IS TAKEN. The format lets a record gain members at its end,
    # each one more place of 4 bytes in the fixed part, and a reader that does not know them
    # reads the record without them (`read_claim`). So these bytes are read as a claim, and
    # the claim that is read packs to OTHER bytes, the plain form: one claim, two byte
    # strings. Nothing forms the longer one today.
    def longer_case(name, places, after, note):
        fixed = 36 + 4 * (len(places) - 1)
        assert places[0] == fixed
        packed = shaped(fixed, places, after)
        named, raw, dropped = read_claim(packed)
        assert named == verifier and raw + dropped == after
        plain = claim(named, raw)
        assert plain != packed and read_claim(plain) == (named, raw, b"")
        trx = transaction(tapos(1_800_000_008, 0, 387 & 0x7F, 0x2000), [credit], [packed])
        return {"name": name, "packed": hx(packed), "verifier": hx(named), "rawData": hx(raw),
                "dropped": hx(dropped), "plain": hx(plain), "transaction": hx(trx),
                "note": note}

    taken_longer = [
        longer_case("a fixed part of 40, places 40 and 40", [40, 40], data,
                    "rawData ends where it begins: it is empty, and the two bytes are dropped"),
        longer_case("a fixed part of 40, places 40 and 41", [40, 41], data,
                    "rawData is one byte, and one byte is dropped"),
        longer_case("a fixed part of 40, places 40 and 42 (the end)", [40, 42], data,
                    "rawData is both bytes, and nothing is dropped: what the second place "
                    "names is empty"),
        longer_case("a fixed part of 44, places 44, 44 and 46", [44, 44, 46], data,
                    "two places more: rawData is empty, and the two bytes are dropped"),
    ]
    # (the plain form and every refused shape, read by the same reader)
    assert all(read_claim(bytes.fromhex(case["packed"])) ==
               (bytes.fromhex(case["verifier"]), bytes.fromhex(case["rawData"]), b"")
               for case in claim_cases)
    named = []
    for head in (2, 3, 128, 129, 130, 386, 387, 8191, 8192, 8193, 16384, 1048575, 1048576, 1056768):
        for index in (0, 1, 2, 3, 127, 128, 129, 130, 255):
            named.append({"head": head, "refBlockIndex": index, "names": named_block(head, index)})
    return {
        "about": "gofractally/psibase#3275, change 3 (design: #3274): the transaction's header, "
                 "its id, what a key signs, and the block one byte names. Bytes are lower-case "
                 "hex; 64-bit integers are decimal text. The block ids are made up by the "
                 "generator (doc/consensus/vectors/claim_vectors.py).",
        "tag": TAG.decode(),
        "rule": ["id = SHA-256(transaction)",
                 "signedHash = SHA-256(tag | blockId | id): 22 + 32 + 32 = 86 bytes",
                 "refBlockIndex under 128 names the newest block whose number has those low 7 "
                 "bits; 128 or more names the newest multiple of 8,192 whose number / 8,192 has "
                 "those low 7 bits; the first block of a chain is 2, and it stands for the multiple "
                 "0 until block 1,048,576 takes that slot; a slot never written names nothing",
                 "a claim = 24000000 | codeHash | 24000000 | rawData: 36 as a u32 (the size of "
                 "its fixed part: the 32 bytes and one offset), the 32 bytes of the hash of the "
                 "code that checks the claim, 36 again (where rawData begins), then rawData to "
                 "the end of the claim",
                 "A CLAIM IS READ BY THE FORMAT'S OWN READER OF A RECORD, and by no reader "
                 "made for it. The rule is PSSZ's (external/psio at the pin: "
                 "docs/pssz-optional-evolution.md, lines 5 and 9; docs/pssz-spec.md, 7.3 and "
                 "7.4), in its words: 'Every appended optional occupies one width-sized offset "
                 "slot when present in that region'; 'An older reader can therefore read "
                 "unknown suffix slots as offsets without knowing the appended payload types. "
                 "These offsets also delimit its last known variable payload'; 'The first "
                 "payload begins at the writer's fixed-region size; offsets are monotone, "
                 "within the enclosing value, and may be equal for empty optional payloads. "
                 "The unknown suffix length is a multiple of the offset width relative to the "
                 "known fixed region'; 'A header that cuts through a known slot or omits a "
                 "required field is invalid'. The width is 4",
                 "for a claim that is: the fixed part is 36 OR MORE. UNDER 36 the claim is "
                 "REFUSED and never read as a shorter claim: a size that ends inside a member "
                 "(12, the form before the whole hash; 13; 35) and a size that ends before a "
                 "member begins (0; 32). AT 36 the offset is 36: rawData begins at once after "
                 "the fixed part, and every byte after it to the end of the claim is rawData. "
                 "OVER 36 the fixed part grows only by whole places of 4 bytes, each an "
                 "offset, in order: the offset of rawData is then the size of the fixed part "
                 "itself, the place after it says where rawData ends, and the bytes from there "
                 "on THIS VERSION DROPS. 37, 38 and 39 are refused, and so is a place that is "
                 "no offset in order or that points past the end of the claim",
                 "what follows from it: one claim (the 32 bytes and rawData) has more than "
                 "one byte string. The id and the signatures are over the bytes as they are "
                 "sent, so two byte strings are two transactions "
                 "(doc/consensus/header-v2.md, 'What L3 does not reach'); a claim's code is "
                 "shown the 32 bytes and rawData and never the dropped bytes. FORM THE PLAIN "
                 "FORM ONLY (`claim`). `takenLonger` has claims with a longer fixed part, "
                 "which a reader takes: `packed` is the claim as it is read, `verifier` and "
                 "`rawData` what is read, `dropped` the bytes after rawData, `plain` the "
                 "bytes the claim that was read packs to, and `transaction` the first "
                 "transaction of this file with `packed` as its claim",
                 "`refused` has the cases. THE BYTES TO REFUSE ARE `transaction`, where it is "
                 "read as a transaction. `packed` is NOT bytes that are refused as they stand, "
                 "which `packed` of a refused case is in other files of this folder: it is the "
                 "record that is pushed around the transaction, with a proof for each claim. "
                 "Its own two offsets read well, and the transaction in it is refused the "
                 "same way wherever it is read. `why` is for a person and is not compared. "
                 "`words` is the text the Rust library's reader refuses with, which that "
                 "library's test compares: a reader in another language need only refuse",
                 "`claim` is a claim alone, member by member and `packed`. In JSON `verifier` "
                 "is the 32 bytes as 64 hex digits and `rawData` is hex. 32 zero bytes name "
                 "no code; no other 32 bytes are special, and no part of them is read by "
                 "itself",
                 "every size and every offset is a u32, least significant byte first. A record "
                 "begins with the size of its fixed part, and an offset in that part counts "
                 "from the START OF THE FIXED PART, which is the byte after the size: so the "
                 "FIRST thing that follows a fixed part of 36 (a claim), of 28 (an action) or "
                 "of 8 (the record that is pushed) stands at that same number, and what comes "
                 "after it stands where its own offset says. In a list of records each offset "
                 "counts from the start of the list",
                 "a list has no count in front: its first offset divided by 4 is the number "
                 "of its items, a list of none is no bytes at all, and an item ends where the "
                 "next begins or where the list ends. Bytes (rawData, a proof, the "
                 "transaction in the record that is pushed) have no size of their own: they "
                 "run to the end of their place. The record that is pushed has a fixed part "
                 "of 8 here because its third member is absent",
                 "the hashes in the claims of `transactions`, `signedTransaction` and "
                 "`refused` are of two of the `codes` of code-hash.json, bytes that are not "
                 "compressed: they name no code that a chain stores, and nothing in this file "
                 "needs them to. Do not look them up. Two cases of `claim` have 32 bytes that "
                 "are the hash of nothing: a made-up hash, and 32 zero bytes"],
        "header": header_cases,
        "signingHead": heads,
        "headNamed": head_named_cases,
        "loginData": [{"rootHost": host, "nonce": nonce, "method": hx(LOGIN_SYS),
                       "packed": hx(login_data(host, nonce))}
                      for host, nonce in (("psibase.io", 0x01020304), ("psibase.io", 0),
                                          ("", 7), ("m\u00fcnchen.example", 0xFFFFFFFF))],
        "claim": claim_cases,
        "takenLonger": taken_longer,
        "transactions": tx,
        "signedTransaction": pushed,
        "refused": refused,
        "namedBlock": named,
    }


def claim_gas_file():
    patterns = sorted({0, 1, 2, 0x0FFF, 0x1FFE, 0x1FFF, 0x2000, 0x2001, 0x3FFF, 0x4000, 0x4001, 0x5FFF,
                       0x6000, 0x7FFF, 0x8000, 0x9FFF, 0xA000, 0xBFFF, 0xC000, 0xDFFF, 0xE000, 0xE001,
                       0xFFFE, 0xFFFF, 0x1234, 0x89AB, 0xCAFE, 0x7A31})
    limits = [0, 1, TOP - 1, TOP, TOP + 1, 1_000_000_000, 2**32, 10**12, 2**63, 2**64 - 1]
    needs = [0, 1, 2, 953, 954, 100_000, 3_000_000, 2**40]
    rec0 = (1_000_000_000, 50_000, 1_000_000_000, 50_000, 0)
    rec1 = changed(rec0, 5_000, 2_000_000_000, 60_000)
    rec2 = changed(rec1, 5_000 + REACH, 3_000_000_000, 60_000)
    # Current and previous equal with a change block that is not 0: may change at once.
    # Only the limits equal: it is a change like any other.
    rec_same = (1_000_000_000, 50_000, 1_000_000_000, 50_000, 9_000)
    rec_setup = (1_000_000_000, 60_000, 1_000_000_000, 50_000, 9_000)
    force = []
    for name, rec in (("never changed", rec0), ("changed in block 5,000", rec1),
                      ("changed again", rec2)):
        for named in (None, 2, rec[4] - 1, rec[4], rec[4] + 1):
            if named is not None and named < FIRST_BLOCK:
                continue
            limit, setup = in_force(rec, named)
            force.append({"record": name, "limit": str(rec[0]), "setup": str(rec[1]),
                          "previousLimit": str(rec[2]), "previousSetup": str(rec[3]),
                          "changeBlock": rec[4], "namedBlock": named,
                          "limitInForce": str(limit), "setupInForce": str(setup)})
    change = []
    for name, rec, block in (("the first change, at any time", rec0, 5_000),
                             ("a second change one block later", rec1, 5_001),
                             ("a second change one block short of the reach", rec1, 5_000 + REACH - 1),
                             ("a second change at the reach", rec1, 5_000 + REACH),
                             ("a third change, counted from the second", rec2, 5_000 + REACH + 1),
                             ("a third change at the reach of the second", rec2, 5_000 + 2 * REACH),
                             ("equal pairs and a change block one block back", rec_same, 9_001),
                             ("equal limits, another setup, one block back", rec_setup, 9_001)):
        change.append({"name": name, "limit": str(rec[0]), "setup": str(rec[1]),
                       "previousLimit": str(rec[2]), "previousSetup": str(rec[3]),
                       "changeBlock": rec[4], "block": block,
                       "outcome": "accepted" if may_change(rec, block) else "refused"})
    budget = []
    L, S = 1_000_000_000, 50_000
    for name, pattern, used in (
            ("one claim, well inside", smallest(L, 400_000), [300_000]),
            ("one claim, to the last unit", smallest(L, 400_000), None),
            ("one claim, one unit over", smallest(L, 400_000), "over"),
            ("no claim, budget 0", 0, []),
            ("no claim, a budget stated anyway", 0x2000, []),
            ("one claim, budget 0", 0, [0]),
            ("two claims, the budget under two setups", smallest(L, 2 * S) - 1, [0, 0]),
            ("two claims, exactly two setups, runs of nothing", smallest(L, 2 * S), [0, 0]),
            ("three claims, each inside, together inside", smallest(L, 1_000_000), [200_000, 300_000, 100_000]),
            ("three claims, each inside, together over", smallest(L, 1_000_000), [400_000, 400_000, 400_000]),
            ("the whole limit", 0xFFFF, [L - S]),
            ("the whole limit, one unit over", 0xFFFF, [L - S + 1])):
        g = gas(L, pattern)
        if used is None:
            used = [g - S]
        elif used == "over":
            used = [g - S + 1]
        g2, outcome = budget_outcome(L, S, pattern, used)
        budget.append({"name": name, "limit": str(L), "setup": str(S), "claimBudget": pattern,
                       "gas": str(g2), "used": [str(u) for u in used], "outcome": outcome,
                       "billed": str(g2) if outcome == "accepted" else None})
    # The edge no pattern of the pair above meets: a budget that is EXACTLY the setups of its
    # claims (accepted; its runs may use nothing). Under the limit `top` the gas is the value.
    for name, pattern, used in (
            ("exactly the setups of two claims, runs of nothing", 100, [0, 0]),
            ("exactly the setups of two claims, a run of one unit", 100, [1, 0]),
            ("one claim more than the budget has setups for", 100, [0, 0, 0])):
        g2, outcome = budget_outcome(TOP, 50, pattern, used)
        assert g2 == 100
        budget.append({"name": name, "limit": str(TOP), "setup": "50", "claimBudget": pattern,
                       "gas": str(g2), "used": [str(u) for u in used], "outcome": outcome,
                       "billed": str(g2) if outcome == "accepted" else None})

    # Where the record lives: native table 32. What a service's put of its one row is held
    # to, and what a row in a state delta is held to.
    key = claim_gas_key()
    row = claim_gas_row
    none = DEFAULT_RECORD
    first = changed(none, 7, 2_000_000_000, 60_000)
    at_reach = 5_000 + REACH
    assert rec2 == changed(rec1, at_reach, 3_000_000_000, 60_000)
    puts = []

    def put(name, before, block, value, why=None, under=key):
        """`why` is written by hand; the function above has to give the same."""
        got = claim_gas_put(none if before is None else before, block, under, value)
        assert got == why, (name, got, why)
        case = {"name": name, "before": None if before is None else hx(row(before)),
                "block": block, "key": hx(under), "value": hx(value),
                "outcome": "refused" if why else "accepted"}
        if why:
            case["why"] = why
        puts.append(case)

    # No row: the record before is the default record.
    put("no row: the default record, put as it is", None, 7, row(none))
    put("no row: the first change", None, 7, row(first))
    put("no row: the default pair with a change block", None, 7, row(none[:4] + (7,)),
        ROW_WITHOUT_PAIR)
    put("no row: the default pair with another previous pair", None, 7,
        row((DEFAULT_LIMIT, DEFAULT_SETUP, DEFAULT_LIMIT, DEFAULT_SETUP + 1, 0)),
        ROW_WITHOUT_PAIR)
    put("no row: a change whose previous pair is not the default pair", None, 7,
        row((2_000_000_000, 60_000, 1_000_000_000, 50_000, 7)), ROW_NOT_RECORDED)
    put("no row: a change recorded one block back", None, 7, row(first[:4] + (6,)),
        ROW_NOT_RECORDED)
    put("no row: a change recorded one block on", None, 7, row(first[:4] + (8,)),
        ROW_NOT_RECORDED)
    put("no row: a change recorded in block 0", None, 7, row(first[:4] + (0,)),
        ROW_NOT_RECORDED)
    # A row: the record changed in block 5,000.
    put("the same row again, in the block of its change", rec1, 5_000, row(rec1))
    put("the same row again, one block later", rec1, 5_001, row(rec1))
    put("the same pair, the change block moved to this block", rec1, 5_001,
        row(rec1[:4] + (5_001,)), ROW_WITHOUT_PAIR)
    put("the same pair, the previous pair made equal to it (the record would read as never "
        "changed, and could change at once)", rec1, 5_001,
        row((rec1[0], rec1[1], rec1[0], rec1[1], rec1[4])), ROW_WITHOUT_PAIR)
    put("another pair in the block of the change", rec1, 5_000,
        row(changed(rec1, 5_000, 3_000_000_000, 60_000)), ROW_TOO_SOON)
    put("another pair one block after the change", rec1, 5_001,
        row(changed(rec1, 5_001, 3_000_000_000, 60_000)), ROW_TOO_SOON)
    put("back to the pair before, one block after the change", rec1, 5_001,
        row(changed(rec1, 5_001, rec1[2], rec1[3])), ROW_TOO_SOON)
    put("only the setup differs, one block after the change", rec1, 5_001,
        row(changed(rec1, 5_001, rec1[0], 70_000)), ROW_TOO_SOON)
    put("another pair one block short of the reach", rec1, at_reach - 1,
        row(changed(rec1, at_reach - 1, 3_000_000_000, 60_000)), ROW_TOO_SOON)
    put("another pair in a block before the change block (no chain has one)", rec1, 4_999,
        row(changed(rec1, 4_999, 3_000_000_000, 60_000)), ROW_TOO_SOON)
    put("another pair at the reach", rec1, at_reach, row(rec2))
    put("only the setup differs, at the reach", rec1, at_reach,
        row(changed(rec1, at_reach, rec1[0], 70_000)))
    put("at the reach, the previous pair left as it was", rec1, at_reach,
        row((3_000_000_000, 60_000, rec1[2], rec1[3], at_reach)), ROW_NOT_RECORDED)
    put("at the reach, the change block left as it was", rec1, at_reach,
        row((3_000_000_000, 60_000, rec1[0], rec1[1], rec1[4])), ROW_NOT_RECORDED)
    put("the next change, counted from the second: one block short", rec2, at_reach + REACH - 1,
        row(changed(rec2, at_reach + REACH - 1, 1, 1)), ROW_TOO_SOON)
    put("the next change, counted from the second: at its reach", rec2, at_reach + REACH,
        row(changed(rec2, at_reach + REACH, 1, 1)))
    # Equal pairs with a change block (no put leaves such a row; a chain may start with one).
    put("equal pairs and a change block one block back: a change", rec_same, 9_001,
        row(changed(rec_same, 9_001, 2_000_000_000, 50_000)))
    # No number is refused.
    put("a setup above the limit", None, 7, row(changed(none, 7, 10, 11)))
    put("a limit and a setup of 0", None, 7, row(changed(none, 7, 0, 0)))
    put("the largest numbers, in the last block there can be", None, 2**32 - 1,
        row(changed(none, 2**32 - 1, 2**64 - 1, 2**64 - 1)))
    # The form, then the key, before anything of the record.
    put("one byte short", None, 7, row(first)[:-1], ROW_FORMAT)
    put("one byte more", None, 7, row(first) + bytes(1), ROW_FORMAT)
    put("no bytes", None, 7, b"", ROW_FORMAT)
    put("the row under index 1", None, 7, row(first), ROW_KEY, under=key[:2] + bytes([1]))
    put("the row under a key with a byte after the index", None, 7, row(first), ROW_KEY,
        under=key + bytes(1))
    put("the row under the table alone", None, 7, row(first), ROW_KEY, under=key[:2])
    put("neither the form nor the key: the form is looked at first", None, 7, row(first)[:-1],
        ROW_FORMAT, under=key + bytes(1))
    put("another key and a change too soon: the key is looked at first", rec1, 5_001,
        row(changed(rec1, 5_001, 3_000_000_000, 60_000)), ROW_KEY, under=key + bytes(1))
    assert ({c.get("why") for c in puts}
            == {None, ROW_FORMAT, ROW_KEY, ROW_WITHOUT_PAIR, ROW_TOO_SOON, ROW_NOT_RECORDED})

    def delta_row(name, under, value, why=None):
        case = {"name": name, "key": hx(under), "value": hx(value),
                "outcome": "refused" if why else "accepted"}
        if why:
            case["why"] = why
        return case

    delta_rows = [
        delta_row("the row of a record changed in block 5,000", key, row(rec1)),
        delta_row("the default record as a row", key, row(none)),
        delta_row("a row no put leaves (the row alone is looked at)", key,
                  row((7, 9, 11, 13, 2**32 - 1))),
        delta_row("one byte short", key, row(rec1)[:-1], ROW_FORMAT),
        delta_row("one byte more", key, row(rec1) + bytes(1), ROW_FORMAT),
        delta_row("no bytes", key, b"", ROW_FORMAT),
        delta_row("the row under index 1", key[:2] + bytes([1]), row(rec1), ROW_KEY),
        delta_row("the row under a key with a byte after the index", key + bytes(1), row(rec1),
                  ROW_KEY),
        delta_row("the row under the table alone", key[:2], row(rec1), ROW_KEY),
        delta_row("neither the form nor the key: the form is looked at first", key + bytes(1),
                  row(rec1)[:-1], ROW_FORMAT),
    ]
    # The transaction that changes the pair (G6): its own proofs are accepted under the pair
    # it writes, so that whoever changed the pair can change it again.
    changed_by = []
    P = (1_000_000_000, 50_000)

    def by(name, written, pattern, counted, called, why=None, pages=None):
        """`why` is written by hand; the function above has to give the same. Every case is a
        transaction the pair in force accepts: otherwise it never ran. `pages`: one for each
        claim where none is given (the least a checker's instance holds)."""
        if pages is None:
            pages = [1] * len(counted)
        in_force = [run_used(P[1], c, k, g) for c, k, g in zip(counted, called, pages)]
        assert budget_outcome(P[0], P[1], pattern, in_force)[1] == "accepted", name
        got = claim_gas_changed_by(written, pattern, counted, called, pages)
        assert got == why, (name, got, why)
        case = {"name": name,
                "inForce": {"limit": str(P[0]), "setup": str(P[1])},
                "written": {"limit": str(written[0]), "setup": str(written[1])},
                "claimBudget": pattern,
                "counted": [str(c) for c in counted], "called": called, "pages": pages,
                "usedInForce": [str(u) for u in in_force],
                "usedWritten": [str(run_used(written[1], c, k, g))
                                for c, k, g in zip(counted, called, pages)],
                "gasWritten": str(gas(written[0], pattern)),
                "outcome": "refused" if why else "accepted"}
        if why:
            case["why"] = why
        changed_by.append(case)

    # A claim's own instance holds a page, 12,500 under P: a run that counted 287,500 used
    # 300,000.
    one = smallest(P[0], 1_000_000)      # one claim, with room: 50,000 and a run of 300,000
    two = smallest(P[0], 700_000)        # two claims: 100,000 and two runs of 300,000
    under_setup = ROW_NOT_ACCEPTED + "the budget is under the setup of its claims"
    run_over = ROW_NOT_ACCEPTED + "a run is over the budget"
    together_over = ROW_NOT_ACCEPTED + "the runs together are over the budget"
    by("a larger limit and another setup: the transaction fits under both", (2_000_000_000, 60_000),
       one, [287_500], [0])
    by("half the limit: the same budget is half the gas, and still covers it",
       (500_000_000, 50_000), one, [287_500], [0])
    by("a setup above the limit: nothing with a claim would pass again", (10, 11), one,
       [287_500], [0], under_setup)
    by("a setup the budget does not cover", (1_000_000_000, 2_000_000), one, [287_500], [0],
       under_setup)
    by("a limit under what the transaction's own run used, the whole limit stated",
       (299_999, 0), 0xFFFF, [300_000], [0], run_over)
    by("a limit that is exactly what the run used, the whole limit stated", (300_000, 0),
       0xFFFF, [300_000], [0])
    by("a tenth of the limit: the same budget no longer covers the run",
       (100_000_000, 50_000), one, [287_500], [0], run_over)
    by("two claims: each run inside the new pair, the two together over",
       (1_000_000_000, 100_000), two, [287_500, 287_500], [0, 0], together_over)
    by("two claims: the new pair covers both (its setup is no multiple of 4: a page is the "
       "quarter rounded down, 12,500)", (1_000_000_000, 50_001), two,
       [287_500, 287_500], [0, 0])
    by("a run that called two codes is counted with the new setup for each, and each of its "
       "three instances with the new page: over",
       (1_000_000_000, 300_000), one, [200_000], [2], run_over, pages=[3])
    by("a run that called two codes, a new setup it still fits under",
       (1_000_000_000, 200_000), one, [200_000], [2], pages=[3])
    by("the pages alone: a run whose instance held 40 pages is over under a larger setup",
       (1_000_000_000, 100_000), one, [200_000], [0], run_over, pages=[40])
    by("the pages alone, under a setup the run still fits",
       (1_000_000_000, 60_000), one, [200_000], [0], pages=[40])
    by("a setup of 3: a page costs nothing (3 / 4 rounded down), and the run fits to the unit",
       (300_003, 3), 0xFFFF, [300_000], [0], pages=[1000])
    by("no claim: a transaction that shows nothing changes no pair", (2_000_000_000, 60_000),
       0, [], [], ROW_NO_CLAIM)
    by("no claim, only the setup changed", (1_000_000_000, 50_001), 0, [], [], ROW_NO_CLAIM)
    assert ({c.get("why") for c in changed_by}
            == {None, ROW_NO_CLAIM, under_setup, run_over, together_over})

    assert len(row(rec1)) == 36 and hx(key) == "002000"
    table = {
        "note": "where a node keeps the record: native table 32 of the database `native`, one "
                "row. Its key is the table (2 bytes, most significant first) and the index (1 "
                "byte, zero); its value is limit, setup, previousLimit, previousSetup (8 bytes "
                "each) and changeBlock (4), least significant byte first: 36 bytes. A chain "
                "with no row is held to `default`: its pair as both pairs, changeBlock 0 (THE "
                "PAIR IS A PROVISIONAL DEFAULT FROM MEASUREMENT ON TWO HOSTS; the cases below "
                "that have no row before are made with it). `puts` is what a service's put is "
                "held to, with `before` the row there "
                "(null: none) and `block` the number of the block the put is in, in the order "
                "form, key, the record. `changedBy` is what a put that CHANGES the pair is held "
                "to besides, by the transaction that makes it (BUILT in the Rust node): the "
                "transaction has a claim, and its own proofs are accepted under the "
                "pair it writes, `written`, as they were under the pair in force, `inForce`. "
                "For each of its claims `counted` is what the claim's run used but for what "
                "hangs on the pair, `called` how many codes it called (each drew one setup) "
                "and `pages` how many 64 KiB pages of memory its instances held, its own and "
                "those of the codes it called (each drew a quarter of the setup, rounded "
                "down: `page`); a run used counted + called * setup + pages * (setup / 4) "
                "under a pair (`usedInForce`, `usedWritten`), "
                "and `gasWritten` is what its claimBudget states under the pair written. "
                "`rows` is what a row of the table in a state delta is "
                "held to, in the order form, key: a refusal reads `state delta: native table "
                "32: ` and the text. The row is never removed: a service's removal is refused "
                "with `removed`, a delta's with `state delta: native table 32: Unrecognized key "
                "in nativeConstrained`",
        "number": CLAIM_GAS_TABLE,
        "key": hx(key),
        "default": {"limit": str(none[0]), "setup": str(none[1]),
                    "previousLimit": str(none[2]), "previousSetup": str(none[3]),
                    "changeBlock": none[4], "value": hx(row(none))},
        "row": {"limit": str(rec1[0]), "setup": str(rec1[1]),
                "previousLimit": str(rec1[2]), "previousSetup": str(rec1[3]),
                "changeBlock": rec1[4], "key": hx(key), "value": hx(row(rec1))},
        "puts": puts,
        "changedBy": changed_by,
        "rows": delta_rows,
        "removed": ROW_REMOVED,
    }
    return {
        "about": "gofractally/psibase#3275, change 2: the transaction's 16-bit budget for the "
                 "proofs of its claims. 64-bit integers are decimal text; patterns and values are "
                 "JSON numbers. The limits and setups here are examples, not a chain's settings.",
        "rule": ["e = pattern >> 13, m = pattern & 0x1fff; e == 0: value = m; "
                 "e > 0: value = (8192 + m) << (e - 1)",
                 "gas = limit * value / top, rounded down (the product needs more than 64 bits)",
                 "a transaction that names a block at or after changeBlock is held to (limit, "
                 "setup); one that names an earlier block to the previous pair; with no block "
                 "named (`namedBlock` null) the answer is (limit, setup), which is what a node "
                 "holds a service's question to; a sign-in names no block either and is not held "
                 "by this rule: the node that checks it goes by the pair of its own signing head",
                 "the pair may change in a block only if the current and the previous pair are "
                 "equal (it never changed) or the last change is at least 1,048,576 blocks back",
                 "a transaction with no claim states the budget 0",
                 "each claim's run draws `setup` and then what it uses; a run may use at most "
                 "gas - claims * setup, and so may all runs together; accepted, the sender is "
                 "billed `gas`",
                 "the record is kept in native table 32 (`table`): a put of its row that keeps "
                 "the pair keeps the whole record; one that changes the pair is held to the "
                 "rule above and has to be the record changed in the block it is put in (the "
                 "pair that was in force as its previous pair, that block as changeBlock)",
                 "a put that changes the pair is made by a transaction that has a claim and "
                 "whose own proofs are accepted under the pair it writes, with what its runs "
                 "used (the setup of each code a run called and the charge of each page its "
                 "instances held taken at the new setup): the runs are not made again "
                 "(`table.changedBy`)",
                 "a 64 KiB page of memory that an instance of verify code holds costs the "
                 "setup divided by 4, rounded down (`page`); it is drawn from the run like "
                 "what the run counts"],
        "top": TOP,
        "reach": REACH,
        "value": [{"pattern": p, "value": value(p)} for p in patterns],
        "gas": [{"limit": str(l), "pattern": p, "gas": str(gas(l, p))}
                for l in limits for p in (0, 1, 0x1FFF, 0x2000, 0x89AB, 0xFFFE, 0xFFFF)],
        "smallest": [{"limit": str(l), "needed": str(n), "pattern": smallest(l, n)}
                     for l in (TOP, 1_000_000_000, 10**12, 2**64 - 1) for n in needs],
        "inForce": force,
        "page": [{"setup": str(s), "page": str(page(s))}
                 for s in (0, 1, 3, 4, 5, 7, 8, 50_000, 50_001, 50_003, 1_000_000, 2**64 - 1)],
        "change": change,
        "budget": budget,
        "table": table,
    }


# A module of 16 bytes: the header and one custom section (id 0, 6 bytes: the name "note" with
# its length, and one byte).
MODULE_1 = EMPTY_MODULE + bytes.fromhex("00") + bytes([6, 4]) + b"note" + b"\x2a"

# The smallest module a chain takes as a service, 41 bytes: one function type
# (i64, i64, i64, i32, i32) -> (), one function of it with an empty body, exported as `called`.
SERVICE_MODULE = (EMPTY_MODULE
                  + bytes.fromhex("01 09 01 60 05 7e 7e 7e 7f 7f 00")      # type section
                  + bytes.fromhex("03 02 01 00")                           # function section
                  + bytes.fromhex("07 0a 01 06") + b"called" + bytes(2)    # export section
                  + bytes.fromhex("0a 04 01 02 00 0b"))                    # code section
assert len(SERVICE_MODULE) == 41


# The method verifySys as a number, least significant byte first. TYPED IN, not worked out
# here: doc/method-names/names.csv has the number (0x7cfdcf0000000000).
VERIFY_SYS = bytes.fromhex("0000000000cffd7c")


def verify_args(signed, claim_bytes, proof):
    """What the code a claim names is handed to check one proof: the record of the hash a key
    signs, the claim IN ITS PLAIN FORM, and the proof. 40 as a u32 (the size of the fixed
    part: the hash and two offsets), the hash, the offset of the claim from the start of the
    fixed part (40), the offset of the proof, the claim's bytes, then the proof's bytes with
    no length before them. The claim is packed here from what was read of it: where a
    transaction carries it with a longer fixed part, these are not the bytes it carries."""
    assert len(signed) == 32
    return u32(40) + signed + u32(40) + u32(40 + len(claim_bytes)) + claim_bytes + proof


def entry_cases():
    key = b"\x02" + bytes(range(0x40, 0x60))
    cases = [
        ("a key's claim and a proof of 64 bytes", code_hash(EMPTY_MODULE), key,
         bytes(range(0x80, 0xC0))),
        ("a claim with no data and an empty proof", code_hash(MODULE_1), b"", b""),
        ("a hash whose first eight bytes are zero (made up): it names code as any other does",
         bytes(8) + bytes(range(0x09, 0x21)), b"\x00", b"\xff"),
        ("a proof of 300 bytes", code_hash(b"another verifier"), key, bytes(300)),
    ]
    out = []
    for i, (name, named, raw, proof) in enumerate(cases):
        assert len(named) == 32
        signed = sha256(b"entry vector %d" % i)
        args = verify_args(signed, claim(named, raw), proof)
        out.append({"name": name, "signedHash": hx(signed), "codeHash": hx(named),
                    "rawData": hx(raw), "proof": hx(proof), "args": hx(args),
                    "action": hx(action(bytes(8), bytes(8), VERIFY_SYS, named + args)),
                    "handed": hx(action(bytes(8), bytes(8), VERIFY_SYS, args))})

    # THE CODE IS HANDED THE PLAIN FORM, WHATEVER THE TRANSACTION CARRIED. One case made
    # from a transaction whose claim has a longer fixed part (signed-transaction.json,
    # `takenLonger`): the claim that is read of it is the 32 bytes and `rawData`, and the
    # arguments hold THAT claim packed, 36 | hash | 36 | rawData. Neither the place more nor
    # the byte that was dropped reaches the code. A node that handed the code the claim's
    # bytes as the transaction carries them would run it on other arguments.
    longer = {case["name"]: case for case in signed_transaction_file()["takenLonger"]}[
        "a fixed part of 40, places 40 and 41"]
    named, raw = bytes.fromhex(longer["verifier"]), bytes.fromhex(longer["rawData"])
    carried, plain = bytes.fromhex(longer["packed"]), bytes.fromhex(longer["plain"])
    assert plain == claim(named, raw) and carried != plain and len(raw) == 1
    assert bytes.fromhex(longer["dropped"]) == b"\xd2"
    assert carried in bytes.fromhex(longer["transaction"])
    signed = sha256(b"entry vector %d" % len(out))
    proof = bytes(range(0x20, 0x60))
    args = verify_args(signed, plain, proof)
    assert plain in args and carried not in args and b"\xd2" not in args
    out.append({"name": "a claim the transaction carries with a longer fixed part: the code "
                        "is handed the plain form",
                "signedHash": hx(signed), "codeHash": hx(named), "rawData": hx(raw),
                "proof": hx(proof), "args": hx(args),
                "action": hx(action(bytes(8), bytes(8), VERIFY_SYS, named + args)),
                "handed": hx(action(bytes(8), bytes(8), VERIFY_SYS, args)),
                "takenLonger": longer["name"], "transaction": longer["transaction"],
                "carried": longer["packed"]})
    return out


def code_hash_file():
    codes = [("the empty module", EMPTY_MODULE),
             ("a module with one custom section", MODULE_1),
             ("not a module at all (the hash is of the bytes, whatever they are)",
              b"another verifier")]
    return {
        "about": "gofractally/psibase#3275: verify code is named by the hash of its bytes, all "
                 "32 of them, and by nothing shorter. Bytes are lower-case hex.",
        "rule": ["codeHash = SHA-256(the code's bytes as they are stored); the hash does not look "
                 "inside the bytes",
                 "ON A CHAIN the bytes that are stored are the module COMPRESSED, one Brotli "
                 "stream (stored-code.json): a chain's codeHash is the hash of that stream and "
                 "never of the bare module. A reader that hashes a bare module gets a hash no "
                 "node knows",
                 "IN THIS FILE the `code` of each case is NOT compressed, and its codeHash is of "
                 "those bare bytes as they stand. A reader that compresses them first gets other "
                 "hashes here",
                 "a claim names the code that checks it by the 32 bytes of codeHash; no part of "
                 "them stands for the whole, and nothing finds code by fewer",
                 "32 zero bytes name no code, and nothing else names none: a hash whose first "
                 "eight bytes are zero is a hash like any other (the third case of `entry`)",
                 "an action that names code, and no account, is entered with sender 0, service 0 "
                 "and the hash as the first 32 bytes of its data (`entry`)",
                 "`entry` gives ONE action as TWO values, on purpose: `action` is what a trace "
                 "shows (the hash in front of the data), `handed` is what the code receives "
                 "(the same without the 32 bytes). A reader of traces wants the first",
                 "an offset counts from the start of the fixed part it stands in, the byte "
                 "after that part's 4-byte size: what follows a fixed part of 40 (`args`) or of "
                 "28 (an action) stands at that same number (signed-transaction.json, `rule`)",
                 "the numbers of accounts and of methods are packed bytes, least significant "
                 "first, typed into the program that wrote this file. Names with their numbers "
                 "are in account-names.json beside this file (some accounts) and in "
                 "doc/method-names/names.csv (some methods: `id`, most significant digit "
                 "first; `verifySys` is there)"],
        "codes": [{"name": name, "code": hx(code), "codeHash": hx(code_hash(code))}
                  for name, code in codes],
        "entry": {"note": "how a node enters the code a claim names, to check one proof: ONE "
                          "action, which is two values. AS IT IS ENTERED (`action`: the packed "
                          "action, as a trace has it): sender, the zero account; service, zero; "
                          "method, verifySys (`method`: its number, least significant byte "
                          "first; typed into the program that wrote this file, not worked out "
                          "by it); rawData, the 32 bytes of the claim's codeHash and then the "
                          "arguments. WHAT THE CODE IS HANDED (`handed`): the same action "
                          "without the 32 bytes, so that its rawData is the arguments alone. "
                          "The arguments (`args`) are the packed record of signedHash (what a "
                          "key signs), the claim IN ITS PLAIN FORM (36, the 32 bytes, 36, "
                          "rawData), and the proof. The claim is packed from what was read of "
                          "it, and is not the bytes a transaction carried where those have a "
                          "longer fixed part: THE LAST CASE is made from such a transaction "
                          "(`transaction`, the case `takenLonger` of signed-transaction.json "
                          "that it names; `carried`, the claim's bytes in it), and its `args` "
                          "hold neither the place more nor the byte that was dropped. "
                          "The signedHash of case N is made up: SHA-256 of the text `entry "
                          "vector N`.",
                  "method": hx(VERIFY_SYS),
                  "cases": entry_cases()},
    }


# ---------------------------------------------------------------------------------------------
# What a node answers to GET /common/checkers
# ---------------------------------------------------------------------------------------------

# Checker accounts as numbers, least significant byte first. TYPED IN, not worked out here:
# this program packs no name.
VERIFY_K1 = bytes.fromhex("0000fa8f55e48771")
VERIFY_R1 = bytes.fromhex("000004cc54e48771")
VERIFY_384 = bytes.fromhex("008011b255e48771")
VERIFY_BR1 = bytes.fromhex("0080d37755e48771")
VERIFY_NEW = bytes.fromhex("0048aad354e48771")       # verify-new: an account no reader knows


def checkers_file():
    of_k1, of_r1, of_384 = (code_hash(code)
                            for code in (EMPTY_MODULE, MODULE_1, b"another verifier"))

    def packed(entries):
        return b"".join(account + code for account, code in entries)

    def accepted(name, entries):
        return {"name": name, "packed": hx(packed(entries)), "outcome": "accepted",
                "entries": [{"account": str(int.from_bytes(account, "little")),
                             "codeHash": hx(code)} for account, code in entries]}

    def refused(name, answer, why):
        return {"name": name, "packed": hx(answer), "outcome": "refused", "why": why}

    def no_multiple(name, answer, more=""):
        assert len(answer) % 40
        return refused(name, answer, "%d bytes: no multiple of 40%s" % (len(answer), more))

    three = [(VERIFY_K1, of_k1), (VERIFY_R1, of_r1), (VERIFY_384, of_384)]
    whole = packed(three)

    def with_second(*entries):
        """The three, with these entries where verify-r1's is."""
        return three[:1] + list(entries) + three[2:]

    cases = [
        accepted("the empty list", []),
        accepted("one entry", [(VERIFY_R1, of_k1)]),
        accepted("the default checker of each key type (verify-k1, verify-r1, verify-384) with "
                 "the three hashes", three),
        accepted("an account the reader does not know among them (verify-new)",
                 with_second((VERIFY_NEW, of_r1), (VERIFY_R1, of_r1))),
        accepted("two accounts holding the same hash (verify-r1 and verify-br1)",
                 with_second((VERIFY_R1, of_r1), (VERIFY_BR1, of_r1))),
        accepted("a hash whose first eight bytes are zero (made up): it names code as any "
                 "other does", with_second((VERIFY_R1, bytes(8) + of_r1[8:]))),
        no_multiple("one byte short", whole[:-1]),
        no_multiple("one byte more", whole + bytes(1)),
        no_multiple("8 bytes more (an account and no hash)", whole + VERIFY_BR1,
                    "; the last 8 are an account with no hash"),
        refused("a hash of 32 zero bytes", packed(with_second((VERIFY_R1, bytes(32)))),
                "verify-r1's hash is 32 zero bytes, which name no code"),
        refused("the same account twice",
                packed(with_second((VERIFY_R1, of_r1), (VERIFY_R1, of_r1))),
                "verify-r1 is listed twice (with one hash: an account is listed once, whatever "
                "the hashes)"),
        refused("the same account twice, with another hash",
                packed(with_second((VERIFY_R1, of_r1), (VERIFY_R1, of_384))),
                "verify-r1 is listed twice (with two hashes: which code it holds now cannot be "
                "said)"),
    ]
    return {
        "about": "gofractally/psibase#3275: what a node answers to GET /common/checkers, the "
                 "network's key checkers and the code each holds now. A reader takes an answer "
                 "whole or refuses it whole. Bytes are lower-case hex.",
        "rule": ["Checkers = list of Checker; Checker = account (8 bytes: the account's number, "
                 "little-endian), codeHash (32 bytes: the hash of the code the account holds)",
                 "the bytes are pSSZ as the packer writes them: a bare list, 40 bytes for each "
                 "entry, no size in front; there is no count in them, so none can disagree with "
                 "them",
                 "one entry for each checker account that holds code the chain runs, in the "
                 "table's order",
                 "the empty table is zero bytes: an empty body (status 200, "
                 "application/octet-stream) is a valid answer and means this chain has no key "
                 "checker",
                 "refused as a whole: a length that is no multiple of 40; a hash of 32 zero "
                 "bytes (it names no code); the same account twice (with the same hash or with "
                 "another)",
                 "accepted: two accounts with the same hash (two checker accounts may hold one "
                 "code); an account the reader does not know (kept as it is, never looked up); "
                 "a hash of which a part is zero bytes (no part of a hash is read by itself)",
                 "`packed` is the whole answer; `entries` (accepted cases) is what it says, in "
                 "its order: `account` is the account's number as a decimal string, `codeHash` "
                 "64 hex digits; `why` (refused cases) is for a reader and is not compared",
                 "`account` is a whole number of 64 bits, written as decimal text because a "
                 "number of 53 bits does not hold it; in `packed` it is least significant byte "
                 "first",
                 "the hashes are those of `codes` in code-hash.json, which are of bytes that are "
                 "not compressed; on a chain a hash in this answer is of the compressed bytes "
                 "(code-hash.json, `rule`)",
                 "ONE HASH IS MADE UP: the one whose first eight bytes are zero is verify-r1's "
                 "with those bytes set to zero, and is another than the made-up hash of "
                 "code-hash.json's own such case"],
        "cases": cases,
    }


# ---------------------------------------------------------------------------------------------
# Code is one Brotli stream, and its uploader states what it inflates to
# ---------------------------------------------------------------------------------------------

SETCODE = bytes.fromhex("00000000881d5824")          # the account setcode
SET_CODE = bytes.fromhex("00000000008ad36d")         # its method setCode
PAD = b"psibase verify code vector. " * 24
MODULE_2 = EMPTY_MODULE + b"\x00" + bytes([0x80 | ((len(PAD) + 4) & 0x7F), (len(PAD) + 4) >> 7]) \
    + b"\x03pad" + PAD
# MODULE_2 as the reference encoder writes it at its highest quality (`brotli -q 11`, version
# 1.2.0). This program has no inflater: it takes these 52 bytes on trust, and both nodes'
# tests inflate them and compare with the size and hash below.
MODULE_2_BROTLI = bytes.fromhex(
    "a17015c0219f8e99d28524764310bedb7d8fe9309103f6164a7a627f231831a39180cd42603f535bf4547911"
    "7e1ff2d2ef3e2a02")


def brotli_stored(data):
    """One complete Brotli stream (RFC 7932) that holds `data` as it is, made by hand. Bits are
    taken from each byte least significant first: the bit 0 (a window of 2^16); one
    meta-block: the bit 0 (not the last), the bits 00 (its length is given in 16 bits), its
    length less one in 16 bits, the bit 1 (not compressed), zero bits to the end of the third
    byte, then the bytes themselves; and the last meta-block, empty: the bits 1 1, so the
    byte 03."""
    assert 1 <= len(data) <= 65536
    return (((len(data) - 1) << 4) | (1 << 20)).to_bytes(3, "little") + data + b"\x03"


class Bits:
    """Bits written least significant first into each byte, as RFC 7932 reads them."""

    def __init__(self):
        self.out, self.n = bytearray(), 0

    def put(self, value, width):
        for i in range(width):
            if self.n % 8 == 0:
                self.out.append(0)
            self.out[-1] |= ((value >> i) & 1) << (self.n % 8)
            self.n += 1

    def align(self, fill=0):
        while self.n % 8:
            self.put(fill, 1)

    def raw(self, data):
        assert self.n % 8 == 0
        self.out += data
        self.n += 8 * len(data)


def brotli_by_hand(parts, fill=0, last_fill=0, window=16, last_is_metadata=False):
    """One Brotli stream made by hand from `parts`, with a window of 2^16 (or of 2^`window`,
    18 to 24). A part is ("data", bytes): a meta-block that is not compressed; or
    ("data", bytes, nibbles): the same with its length written in 5 or 6 nibbles; or
    ("meta", bytes): a metadata meta-block, whose bytes a decoder skips and which gives no
    output; or ("meta", bytes, reserved, length bytes) to set the reserved bit or to write the
    length in more bytes than it needs. `fill`: the bits before a part's bytes, up to the
    byte boundary; `last_fill`: those after the last meta-block. The last meta-block is the
    empty one, or with `last_is_metadata` a metadata meta-block of no bytes that says it is
    the last. A stream is as the RFC has it only with both fills 0 and no length written
    longer than it needs."""
    b = Bits()
    if window == 16:
        b.put(0, 1)                           # WBITS: one bit 0, a window of 2^16
    else:
        assert 18 <= window <= 24
        b.put(1, 1)                           # WBITS: the bit 1, then the window less 17
        b.put(window - 17, 3)
    for part in parts:
        kind, data = part[0], part[1]
        b.put(0, 1)                           # ISLAST: no
        if kind == "data":
            assert 1 <= len(data) <= 65536
            nibbles = part[2] if len(part) > 2 else 4
            b.put(nibbles - 4, 2)             # MNIBBLES: 4 (the length in 16 bits), 5 or 6
            b.put(len(data) - 1, 4 * nibbles)
            b.put(1, 1)                       # ISUNCOMPRESSED
        else:
            b.put(3, 2)                       # MNIBBLES: 0, a metadata meta-block
            b.put(part[2] if len(part) > 2 else 0, 1)        # the reserved bit
            need = 0 if not data else ((len(data) - 1).bit_length() + 7) // 8 or 1
            count = part[3] if len(part) > 3 else need
            b.put(count, 2)                   # MSKIPBYTES
            if count:
                b.put(len(data) - 1, 8 * count)
        b.align(fill)
        b.raw(data)
    if last_is_metadata:
        b.put(1, 1)                           # ISLAST
        b.put(0, 1)                           # ISLASTEMPTY: no
        b.put(3, 2)                           # MNIBBLES: 0, a metadata meta-block
        b.put(0, 1)                           # the reserved bit
        b.put(0, 2)                           # MSKIPBYTES: none
    else:
        b.put(3, 2)                           # ISLAST, ISLASTEMPTY
    b.align(last_fill)
    return bytes(b.out)


def set_code_data(account, vm_type, vm_version, inflated_size, code):
    """The data of `setCode(service, vmType, vmVersion, inflatedSize, code)`: 18 as a u32 (the
    size of the fixed part), the account, the two bytes, the stated size (u32), the code's
    offset from the start of the fixed part (18), then the code with no length before it."""
    assert len(account) == 8
    return (u32(18) + account + bytes([vm_type, vm_version]) + u32(inflated_size) + u32(18)
            + code)


def storage_cost(key_len, value_len):
    """What a row is counted as where storage is billed (doc/consensus/storage-billing.md)."""
    n = key_len + value_len
    return n + 12 + n * n // 256 if n <= 178 else n + 136


# The key of a code's row in `native`: the table (3, a u16) and the index (0), most significant
# byte first, then codeHash, vmType, vmVersion.
CODE_BY_HASH_TABLE = 3


def code_row_key(code_hash, vm_type, vm_version):
    assert len(code_hash) == 32
    return CODE_BY_HASH_TABLE.to_bytes(2, "big") + b"\x00" + code_hash + bytes([vm_type,
                                                                                vm_version])


def code_row(vm_type, vm_version, inflated_size, code):
    """The code's row: 42 as a u32 (the size of the fixed part), codeHash, vmType, vmVersion,
    inflatedSize (u32), the code's offset from the start of the fixed part (42), the code."""
    return (u32(42) + sha256(code) + bytes([vm_type, vm_version]) + u32(inflated_size) + u32(42)
            + code)


# The most a module may be on any chain: the ceiling of the engine's `maxModuleBytes`.
MAX_MODULE = 15 * 1024 * 1024


def stored_code_file():
    stored = brotli_stored(SERVICE_MODULE)
    assert stored == bytes.fromhex("800210") + SERVICE_MODULE + bytes.fromhex("03"), stored.hex()
    assert brotli_by_hand([("data", SERVICE_MODULE)]) == stored
    assert brotli_by_hand([("data", MODULE_1)]).hex() == "f000100061736d010000000006046e6f74652a03"
    assert brotli_by_hand([]) == bytes.fromhex("06")
    # A stream may carry bytes that give no output (metadata): 1,000 of them before a module
    # of 16 bytes. It is code, and far longer than what it inflates to.
    padded = brotli_by_hand([("meta", bytes(range(250)) * 4), ("data", MODULE_1)])
    assert len(padded) == 3 + 1000 + 3 + 16 + 1

    def accepted(name, code, module, note=None):
        case = {"name": name, "code": hx(code), "outcome": "accepted",
                "inflatedSize": len(module), "inflatedHash": hx(sha256(module))}
        if note:
            case["note"] = note
        return case

    def refused(name, code, note=None):
        case = {"name": name, "code": hx(code), "outcome": "refused"}
        if note:
            case["note"] = note
        return case

    streams = [
        accepted("the smallest service, kept as it is in one meta-block that is not compressed",
                 stored, SERVICE_MODULE,
                 "41 bytes: a module with one function (i64, i64, i64, i32, i32) -> () that "
                 "does nothing, exported as `called`. A chain takes it as code it runs"),
        accepted("a module of 16 bytes that is no service, kept the same way",
                 brotli_by_hand([("data", MODULE_1)]), MODULE_1,
                 "the header and one custom section. The streams made by hand below hold "
                 "this module"),
        accepted("a module as the reference encoder compresses it at its highest quality",
                 MODULE_2_BROTLI, MODULE_2),
        accepted("the empty stream: nothing comes out of it", bytes.fromhex("06"), b""),
        accepted("the empty stream as the reference encoder writes it", bytes.fromhex("3f"), b""),
        accepted("the module in two meta-blocks",
                 brotli_by_hand([("data", MODULE_1[:5]), ("data", MODULE_1[5:])]), MODULE_1),
        accepted("1,000 bytes of metadata, which give no output, before the module", padded,
                 MODULE_1,
                 "code, though it is far longer than its module: it is counted by its length "
                 "(`counted`)"),
        accepted("an empty metadata meta-block before the module",
                 brotli_by_hand([("meta", b""), ("data", MODULE_1)]), MODULE_1),
        refused("a metadata meta-block whose reserved bit is set",
                brotli_by_hand([("meta", b"skip", 1), ("data", MODULE_1)])),
        refused("a metadata length written in two bytes where one holds it",
                brotli_by_hand([("meta", b"skip", 0, 2), ("data", MODULE_1)])),
        refused("fill bits that are not zero before bytes that are not compressed",
                brotli_by_hand([("data", MODULE_1)], fill=1)),
        refused("fill bits that are not zero before the bytes of metadata",
                brotli_by_hand([("meta", b"skip"), ("data", MODULE_1)], fill=1)),
        accepted("fill bits that are not zero after the last meta-block",
                 brotli_by_hand([("data", MODULE_1)], last_fill=1), MODULE_1,
                 "RFC 7932, section 9.2, has such a stream rejected; the decoder both nodes "
                 "run does not look at these bits, and what it says is the rule. The stream "
                 "is code. A decoder that came to refuse it would change what a chain "
                 "accepts"),
        accepted("a metadata meta-block of 4 bytes after the module",
                 brotli_by_hand([("data", MODULE_1), ("meta", b"tail")]), MODULE_1),
        accepted("the module in a stream that declares a window of 2^24",
                 brotli_by_hand([("data", MODULE_1)], window=24), MODULE_1,
                 "the window a stream declares does not bound what it inflates to: the size "
                 "stated for the code does"),
        refused("the module's length written in 5 nibbles where 4 hold it",
                brotli_by_hand([("data", MODULE_1, 5)])),
        accepted("a stream whose last meta-block is metadata of no bytes (one byte)",
                 brotli_by_hand([], last_is_metadata=True), b""),
        accepted("the same in a stream that declares a window of 2^24: the metadata "
                 "meta-block's own five fill bits, all zero",
                 brotli_by_hand([], last_is_metadata=True, window=24), b"",
                 "the bytes df 00. With a window of 2^16 the meta-block ends its byte and has "
                 "no fill bit. Nothing is ever left over after a last meta-block that is "
                 "metadata: the bits up to the byte boundary are its own fill bits"),
        refused("the same with those five fill bits set",
                brotli_by_hand([], last_is_metadata=True, window=24, last_fill=0x1f),
                "the bytes df f8: fill bits of a metadata meta-block that are not zero, as in "
                "the case above with bytes of metadata, and refused as RFC 7932 has it. It is "
                "only after a last meta-block that is EMPTY that this decoder does not look "
                "at the bits left in the byte"),
        refused("a byte after the end of the stream", stored + b"\x00"),
        refused("the stream without its last byte", stored[:-1]),
        refused("the stream cut in the middle of the module", stored[:10]),
        refused("the compressed stream without its last byte", MODULE_2_BROTLI[:-1]),
        refused("the compressed stream twice", MODULE_2_BROTLI + MODULE_2_BROTLI),
        refused("the large-window extension (an empty stream that asks for a window of 2^25)",
                bytes.fromhex("11d9"),
                "not RFC 7932. Some decoders take it unless told not to: the reference "
                "command-line tool does, and so does the Rust decoder by default"),
        refused("a module that was not compressed", EMPTY_MODULE),
        refused("no bytes at all", b""),
    ]

    # The texts a node refuses a code row with (the same in both nodes).
    not_a_stream = "the code is not one complete Brotli stream"
    after_the_end = "bytes follow the end of the code's Brotli stream"
    other_size = "the code does not inflate to the size stated for it"
    above_the_limit = "the code states a size above the limit for a module"

    def stated(name, code, size, why=None, note=None):
        """`why`: the text it is refused with; none where it is accepted."""
        case = {"name": name, "code": hx(code), "inflatedSize": size,
                "outcome": "refused" if why else "accepted"}
        if why:
            case["why"] = why
        if note:
            case["note"] = note
        return case

    n1, n2 = len(SERVICE_MODULE), len(MODULE_2)
    sizes = [
        stated("the size the module has", stored, n1),
        stated("the size the compressed module has", MODULE_2_BROTLI, n2),
        stated("nothing, stated for the empty stream", bytes.fromhex("06"), 0),
        stated("one byte less than the module has", stored, n1 - 1, other_size),
        stated("one byte more than the module has", stored, n1 + 1, other_size),
        stated("one byte less than the compressed module has", MODULE_2_BROTLI, n2 - 1,
               other_size),
        stated("one byte more than the compressed module has", MODULE_2_BROTLI, n2 + 1,
               other_size),
        stated("nothing, stated for a module", stored, 0, other_size),
        stated("the largest number, stated for a module", stored, 0xFFFFFFFF, above_the_limit),
        stated("one byte above the limit, stated for a module", stored, MAX_MODULE + 1,
               above_the_limit),
        stated("the size the module has, with metadata before it", padded, len(MODULE_1)),
        stated("one byte, stated for the empty stream", bytes.fromhex("06"), 1, other_size),
        stated("the right size for a stream with a byte after its end", stored + b"\x00", n1,
               after_the_end),
        stated("the right size for a stream cut short", stored[:-1], n1, not_a_stream),
        stated("the size of a module that was not compressed", EMPTY_MODULE, len(EMPTY_MODULE),
               not_a_stream),
        # Wrong in two ways: which text. The stated size is held to the limit before anything
        # is inflated; then the stream is read from its start, and the first fault met is the
        # answer, more coming out than was stated among them.
        stated("above the limit, stated for bytes that are no stream", EMPTY_MODULE,
               MAX_MODULE + 1, above_the_limit),
        stated("one byte less than the module has, for a stream with a byte after its end",
               stored + b"\x00", n1 - 1, other_size),
        stated("one byte more than the module has, for a stream with a byte after its end",
               stored + b"\x00", n1 + 1, after_the_end),
        stated("one byte less than the module has, for a stream cut short after the module",
               stored[:-1], n1 - 1, other_size),
        stated("one byte more than the module has, for a stream cut short after the module",
               stored[:-1], n1 + 1, not_a_stream),
        stated("one byte less than the module has, for a stream that is damaged after the "
               "module (a metadata meta-block whose reserved bit is set)",
               brotli_by_hand([("data", MODULE_1), ("meta", b"skip", 1)]), len(MODULE_1) - 1,
               not_a_stream,
               "the decoder reads on past the module before it hands any of it out, and "
               "meets the damage first: here the fault later in the stream is the answer, "
               "where for a stream cut short or with a byte after its end (above) the size "
               "is. Either way the code is refused"),
        stated("the size the module has, for that stream",
               brotli_by_hand([("data", MODULE_1), ("meta", b"skip", 1)]), len(MODULE_1),
               not_a_stream),
    ]

    # A row's own checks come before its code is inflated, in this order: its form, its hash,
    # its key. Each row here is wrong in one of them AND holds code that is no stream.
    def row_case(name, key, value, why=None):
        case = {"name": name, "key": hx(key), "value": hx(value),
                "outcome": "refused" if why else "accepted"}
        if why:
            case["why"] = why
        return case

    no_stream = EMPTY_MODULE
    good_key = code_row_key(sha256(no_stream), 1, 1)
    good_value = code_row(1, 1, len(no_stream), no_stream)
    other_hash = u32(42) + bytes([9]) * 32 + good_value[36:]
    rows = [
        row_case("bytes that are no row", good_key, b"junk",
                 "CodeByHashRow has invalid format"),
        row_case("a row cut before its code's offset", good_key, good_value[:44],
                 "CodeByHashRow has invalid format"),
        row_case("a hash that is not of the row's code", code_row_key(bytes([9]) * 32, 1, 1),
                 other_hash, "CodeByHashRow has incorrect codeHash"),
        row_case("a hash that is not of the row's code, under the key of another version",
                 code_row_key(bytes([9]) * 32, 1, 2), other_hash,
                 "CodeByHashRow has incorrect codeHash"),
        row_case("the row under the key of another version", code_row_key(sha256(no_stream), 1, 2),
                 good_value, "CodeByHashRow has incorrect key"),
        row_case("the row under the key of another version, stating a size above the limit",
                 code_row_key(sha256(no_stream), 1, 2),
                 code_row(1, 1, MAX_MODULE + 1, no_stream), "CodeByHashRow has incorrect key"),
        row_case("the row under its own key, stating a size above the limit", good_key,
                 code_row(1, 1, MAX_MODULE + 1, no_stream), above_the_limit),
        row_case("the row under its own key", good_key, good_value, not_a_stream),
        row_case("a row whose code is a stream of the size stated",
                 code_row_key(sha256(stored), 1, 1), code_row(1, 1, n1, stored)),
    ]
    def count_of(name, code, size):
        """A row whose stream is given: its value is 46 bytes and the stream."""
        value_len = len(code_row(1, 1, size, code))
        assert value_len == 46 + len(code)
        return {"name": name, "inflatedSize": size, "code": hx(code), "keyLen": 37,
                "valueLen": value_len,
                "counted": storage_cost(37, max(value_len, 4 * size)), "removed": 0}

    def count_at(size):
        """A row of a larger module, whose stream a test makes: any stream no longer than
        4 * size - 46 bytes."""
        return {"name": "a module of %d bytes, in any stream of at most %d" % (size, 4 * size - 46),
                "inflatedSize": size, "keyLen": 37, "counted": storage_cost(37, 4 * size),
                "removed": 0}

    def kept(size):
        return brotli_stored(bytes([7]) * size)

    counted = [
        count_of("the empty stream: counted by its value", bytes.fromhex("06"), 0),
        count_of("one byte: counted by its value", kept(1), 1),
        count_of("16 bytes: the value is two bytes longer than 4 times the size", kept(16), 16),
        count_of("17 bytes: 4 times the size is one byte longer than the value", kept(17), 17),
        count_of("35 bytes: the last count on the curve", kept(35), 35),
        count_of("36 bytes: the first count past the curve", kept(36), 36),
        count_of("the compressed module", MODULE_2_BROTLI, n2),
        count_of("1,000 bytes of metadata before a module of 16: counted by its value", padded,
                 len(MODULE_1)),
        count_at(1000), count_at(100_000), count_at(MAX_MODULE),
        # The same edge of the curve reached by the value's length: streams of nothing but
        # metadata (92 and 93 bytes of it), which inflate to nothing.
        count_of("a value of 141 bytes that inflates to nothing: the last count on the curve",
                 brotli_by_hand([("meta", bytes(92))]), 0),
        count_of("a value of 142 bytes that inflates to nothing: the first count past the curve",
                 brotli_by_hand([("meta", bytes(93))]), 0),
    ]
    assert [c["valueLen"] - 4 * c["inflatedSize"] for c in counted[2:4]] == [2, -1]
    assert [37 + 4 * c["inflatedSize"] for c in counted[4:6]] == [177, 181]
    assert [37 + c["valueLen"] for c in counted[-2:]] == [178, 179]
    assert [c["counted"] for c in counted[-2:]] == [313, 315]

    # A module put in a stream WITHOUT compressing it: what a service does that makes a module,
    # or hands one on, inside a transaction (no compressor runs there), and what C++ code that
    # runs as a wasm does. Meta-blocks that are not compressed, each of at most 65,536 bytes;
    # for no bytes, the empty stream. The modules here are the byte 07 repeated.
    def not_compressed(length):
        module = bytes([7]) * length
        code = brotli_by_hand([("data", module[at:at + 65536])
                               for at in range(0, length, 65536)])
        assert len(code) == length + 3 * ((length + 65535) // 65536) + 1
        case = {"length": length, "codeLength": len(code), "codeHash": hx(sha256(code))}
        if length <= 64:
            case["code"] = hx(code)
        return case

    plain = [not_compressed(n) for n in (0, 1, 41, 65535, 65536, 65537, 131072, 131073)]
    assert plain[0]["code"] == "06" and plain[1]["code"] == "0000100703"

    return {
        "about": "gofractally/psibase#3275 and #2480: code is stored as one Brotli stream, and "
                 "its uploader states what it inflates to. Bytes are lower-case hex.",
        "rule": ["code is exactly one complete Brotli stream as RFC 7932 defines it: no byte "
                 "after its end, not cut short, no dictionary given to the decoder, not the "
                 "large-window extension",
                 "what is a stream is what one decoder says, the same one in both nodes "
                 "(the Rust crate brotli-decompressor, version 4.0.3): `streams` holds its "
                 "answer for each corner found, and the one place it is known to take what "
                 "RFC 7932 has rejected is the bits left in the last byte after a last "
                 "meta-block that is empty, which it does not look at (a last meta-block that "
                 "is metadata leaves none: the bits up to the byte boundary are its own fill "
                 "bits, held to zero)",
                 "whoever stores code states the size it inflates to; a node that is given the "
                 "code to store inflates it, never past the stated size, and refuses it unless "
                 "it is one stream that inflates to exactly that size",
                 "the hash a code is known by is of the compressed bytes",
                 "the stated size is at most `limit` (the most a module may be on any chain), "
                 "which a node checks before it inflates anything",
                 "where storage is billed a code's row is counted as its key (37 bytes) and the "
                 "larger of the length of its value and 4 times the stated size: "
                 "counted = cost(37 + max(valueLen, 4 * inflatedSize)), cost as in "
                 "storage-billing.md",
                 "that is counted as added when the row is written where there was none. "
                 "Nothing is counted as removed when a code's row is removed (`removed`), or "
                 "when it is written over: code is shared between the accounts that run it, "
                 "so whoever lets go of it last would be counted the removal of what another "
                 "account's upload was counted for",
                 "a row is held to its form, its hash and its key, in that order, before its "
                 "code is inflated (`rows`); which text a code gets that is wrong in more "
                 "than one way is what the one function gives (`stated` has examples), and "
                 "only whether it is taken is part of the rule"],
        "limit": MAX_MODULE,
        "setCode": {"note": "setCode(service, vmType, vmVersion, inflatedSize, code): the data "
                            "of the action for the first stream of `streams`",
                    "service": hx(SETCODE), "method": hx(SET_CODE), "account": hx(ALICE),
                    "vmType": 0, "vmVersion": 0, "inflatedSize": n1, "code": hx(stored),
                    "codeHash": hx(sha256(stored)),
                    "data": hx(set_code_data(ALICE, 0, 0, n1, stored))},
        "row": {"note": "the row of `native` that holds the first stream of `streams` as code "
                        "the chain runs (vmType 0) under version 1, which is where the "
                        "`setCode` above stores it on a chain whose default version is 1: its "
                        "key and its value",
                "vmType": 0, "vmVersion": 1,
                "key": hx(code_row_key(sha256(stored), 0, 1)),
                "value": hx(code_row(0, 1, n1, stored))},
        "counted": counted,
        "streams": streams,
        "stated": sizes,
        "rows": rows,
        "notCompressed": {
            "note": "not a rule of the chain: the one way a module is put in a stream WITHOUT "
                    "compressing it, so that whoever does it (a service inside a transaction, "
                    "C++ code that runs as a wasm) gives the same bytes and so the same hash. "
                    "The bit 0 (a window of 2^16); for every 65,536 bytes of the module, and "
                    "for the rest, one meta-block: the bit 0 (not the last), the bits 00 (its "
                    "length in 16 bits), its length less one, the bit 1 (not compressed), zero "
                    "bits to the end of the byte, then the bytes; then the bits 1 1. So 3 "
                    "bytes before each piece and the byte 03 at the end; a module of no bytes "
                    "is the one byte 06. Each case: a module of `length` bytes, each the byte "
                    "07; the code's length and SHA-256, and the code itself where it is short",
            "cases": plain,
        },
    }


# ---------------------------------------------------------------------------------------------
# The window the tools' compressor states. No rule of the chain: a node takes any window the
# rules of stored code allow. No compressed bytes and no hash of them are in this file: what
# an encoder makes of a module is not pinned anywhere.
# ---------------------------------------------------------------------------------------------

WINDOWS = (16, 18, 19, 20, 21, 22, 23, 24)   # as exponents; never 17


def code_window(length):
    """The n of the window of 2^n bytes that the tools' compressor states for a module of
    `length` bytes. A window of 2^n reaches back 2^n - 16 bytes (RFC 7932, section 9.1), and
    the window is the smallest of WINDOWS that reaches back at least `length` bytes; a longer
    module has the widest."""
    for n in WINDOWS:
        if (1 << n) - 16 >= length:
            return n
    return WINDOWS[-1]


def window_header(n):
    """How a stream states a window of 2^n in its first bits (RFC 7932, section 9.1), as (how
    many bits, their value): they are the lowest bits of the stream's first byte."""
    if n == 16:
        return (1, 0)
    assert 18 <= n <= 24
    return (4, 1 | (n - 17) << 1)


def code_window_file():
    lengths = [0, 1]
    for n in range(16, 25):                 # 17 too: its edges show that it is passed over
        lengths += [(1 << n) - 17, (1 << n) - 16, (1 << n) - 15]
    lengths += [MAX_MODULE, MAX_MODULE + 1]
    cases = []
    for length in sorted(set(lengths)):
        n = code_window(length)
        (bits, header) = window_header(n)
        cases.append({"length": length, "windowBits": n, "headerBits": bits, "header": header})
    assert [c["windowBits"] for c in cases if c["length"] in (65520, 65521, 131056, 131057,
                                                              262128, 262129)] \
        == [16, 18, 18, 18, 18, 19]
    return {
        "about": "gofractally/psibase#3275: the window that the tools' compressor states for a "
                 "module (`compress_code` and `compress_code_quick` of `rust/psibase_code`). "
                 "NOT A RULE OF THE CHAIN: a node takes a stream that states any window the "
                 "rules of stored code allow (`stored-code.json`), and code that states "
                 "another window than this is code like any other. It is written down so that "
                 "whoever compresses for a chain can keep the encoder's memory as small: an "
                 "encoder asks for its memory by the window.",
        "rule": ["a Brotli stream states its window as n, for a window of 2^n bytes, which "
                 "reaches back 2^n - 16 bytes (RFC 7932, section 9.1)",
                 "the window is the smallest of 2^16, 2^18, 2^19, 2^20, 2^21, 2^22, 2^23 and "
                 "2^24 that reaches back at least the module's length in bytes: `windowBits` "
                 "is the least n of `windows` with 2^n - 16 >= `length`",
                 "2^17 is never stated: a stream states it in 7 bits, where 2^16 takes 1 bit "
                 "and each of the others 4",
                 "a module longer than 2^24 - 16 bytes has 2^24 (no module within the limit of "
                 "stored code is that long)",
                 "`headerBits` and `header`: how the stream states the window, as the lowest "
                 "`headerBits` bits of its first byte",
                 "no case holds compressed bytes or a hash of them: what an encoder makes of a "
                 "module, at any setting, is not pinned"],
        "windows": list(WINDOWS),
        "cases": cases,
    }


def files():
    """The six files, each with its name: the text that is written, and that is compared."""
    return [(name, json.dumps(make(), indent=1) + "\n")
            for name, make in (("signed-transaction.json", signed_transaction_file),
                               ("claim-gas.json", claim_gas_file),
                               ("code-hash.json", code_hash_file),
                               ("stored-code.json", stored_code_file),
                               ("code-window.json", code_window_file),
                               ("checkers.json", checkers_file))]


def differing(directory):
    """The names of the files in `directory` that are not what this script writes.

    BYTES are compared, not text: a file read as text has its line endings made one, so a
    copy with CR before each LF read as the same, and a byte that is no text ended the
    check with a traceback and no name.
    """
    names = []
    for name, text in files():
        try:
            with open(os.path.join(directory, name), "rb") as f:
                same = f.read() == text.encode()
        except OSError:
            same = False
        if not same:
            names.append(name)
    return names


def main():
    arguments = sys.argv[1:]
    check = arguments[:1] == ["--check"]
    if len(arguments) != 1 and not (check and len(arguments) == 2):
        sys.exit("usage: claim_vectors.py OUTPUT_DIRECTORY | claim_vectors.py --check [DIRECTORY]")
    checked = check_named_block()
    assert value(0xFFFF) == TOP
    assert all(value(p) < value(p + 1) for p in range(0xFFFF)), "strictly increasing"
    assert tapos(1_700_000_000, 0, 7, 0).hex() == "00f15365000000000000070000"
    # (the form of a claim, written out by hand: what holds `claim` itself)
    assert claim(bytes(range(1, 33)), b"\xd1\xd2").hex() == (
        "24000000" "0102030405060708090a0b0c0d0e0f10" "1112131415161718191a1b1c1d1e1f20"
        "24000000" "d1d2")
    sys.stderr.write("named-block checks against a walk of the record: %d\n" % checked)
    if check:
        beside = arguments[1] if len(arguments) == 2 else os.path.dirname(os.path.abspath(__file__))
        names = differing(beside)
        for name in names:
            sys.stderr.write("%s is not what this script writes\n" % os.path.join(beside, name))
        if names:
            sys.exit(1)
        sys.stderr.write("the six files in %s are what this script writes\n" % beside)
        return
    # (written as the bytes the check compares: no platform's line ending is put in)
    for name, text in files():
        with open(os.path.join(arguments[0], name), "wb") as f:
            f.write(text.encode())


if __name__ == "__main__":
    main()
