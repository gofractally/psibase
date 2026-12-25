#!/usr/bin/env python3
"""Reference for the bytes of gofractally/psibase#3275 (changes 1 to 3) and the generator of
four vector files beside it:

    signed-transaction.json   the transaction's header, its id, what a key signs, the one byte
                              that names a block
    claim-gas.json            the 16-bit budget, the limit in force, the sum over a
                              transaction's claims
    code-id.json              the 64-bit id of verify code and the rule that binds it
    code-size.json            code as one Brotli stream, and the claim that states what it
                              inflates to

    claim_vectors.py OUTPUT_DIRECTORY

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
    """What a signer reads (not consensus; it may gain members, so the size of its members
    goes first; PSSZ writes that size in one byte for a record that can never pass 255 bytes):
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


def claim(code_id, raw):
    assert len(code_id) == 8
    return u32(12) + code_id + u32(12) + raw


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
    """record: (limit, setup, previousLimit, previousSetup, changeBlock). A transaction that
    names no block (named is None) is held to the current pair."""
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


def code_id(code):
    return sha256(code)[:8]


def hx(b):
    return b.hex()


def signed_transaction_file():
    verifier = code_id(EMPTY_MODULE)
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
                [claim(verifier, KEY), claim(code_id(b"another verifier"), b"\x01\x02")], 387, b387),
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
                           [claim(verifier, KEY), claim(code_id(b"another verifier"), b"\x01\x02")])
    pushed = [
        pushed_case("no claim, no proof", with_no_claim, []),
        pushed_case("one proof of 64 bytes", with_one, [some_bytes("proof 1", 64)]),
        pushed_case("two proofs, 64 and 3 bytes", with_two,
                    [some_bytes("proof 1", 64), b"\x01\x02\x03"]),
        pushed_case("one empty proof", with_one, [b""]),
        pushed_case("an empty proof before one of 64 bytes", with_two,
                    [b"", some_bytes("proof 2", 64)]),
    ]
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
                 "0 until block 1,048,576 takes that slot; a slot never written names nothing"],
        "header": header_cases,
        "signingHead": heads,
        "headNamed": head_named_cases,
        "loginData": [{"rootHost": host, "nonce": nonce, "method": hx(LOGIN_SYS),
                       "packed": hx(login_data(host, nonce))}
                      for host, nonce in (("psibase.io", 0x01020304), ("psibase.io", 0),
                                          ("", 7), ("m\u00fcnchen.example", 0xFFFFFFFF))],
        "transactions": tx,
        "signedTransaction": pushed,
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
    return {
        "about": "gofractally/psibase#3275, change 2: the transaction's 16-bit budget for the "
                 "proofs of its claims. 64-bit integers are decimal text; patterns and values are "
                 "JSON numbers. The limits and setups here are examples, not a chain's settings.",
        "rule": ["e = pattern >> 13, m = pattern & 0x1fff; e == 0: value = m; "
                 "e > 0: value = (8192 + m) << (e - 1)",
                 "gas = limit * value / top, rounded down (the product needs more than 64 bits)",
                 "a transaction that names a block at or after changeBlock, or no block, is held "
                 "to (limit, setup); one that names an earlier block to the previous pair",
                 "the pair may change in a block only if the current and the previous pair are "
                 "equal (it never changed) or the last change is at least 1,048,576 blocks back",
                 "a transaction with no claim states the budget 0",
                 "each claim's run draws `setup` and then what it uses; a run may use at most "
                 "gas - claims * setup, and so may all runs together; accepted, the sender is "
                 "billed `gas`"],
        "top": TOP,
        "reach": REACH,
        "value": [{"pattern": p, "value": value(p)} for p in patterns],
        "gas": [{"limit": str(l), "pattern": p, "gas": str(gas(l, p))}
                for l in limits for p in (0, 1, 0x1FFF, 0x2000, 0x89AB, 0xFFFE, 0xFFFF)],
        "smallest": [{"limit": str(l), "needed": str(n), "pattern": smallest(l, n)}
                     for l in (TOP, 1_000_000_000, 10**12, 2**64 - 1) for n in needs],
        "inForce": force,
        "change": change,
        "budget": budget,
    }


def code_id_file():
    codes = [("the empty module", EMPTY_MODULE),
             ("a module with one custom section", EMPTY_MODULE + bytes.fromhex("0005046e616d6501")),
             ("not a module at all (the id is of the bytes, whatever they are)", b"another verifier")]
    ids = []
    for name, code in codes:
        h = sha256(code)
        ids.append({"name": name, "code": hx(code), "codeHash": hx(h), "codeId": hx(h[:8])})
    h = sha256(EMPTY_MODULE)
    other = h[:8] + sha256(b"other code that meets the same id")[8:]
    zero = bytes(8) + h[8:]
    binding = [
        {"name": "an id that is free", "bound": None, "put": hx(h), "outcome": "accepted",
         "after": {"codeId": hx(h[:8]), "codeHash": hx(h)}},
        {"name": "the same code set again (its bytes were removed, or another account sets it)",
         "bound": {"codeId": hx(h[:8]), "codeHash": hx(h)}, "put": hx(h), "outcome": "accepted",
         "after": {"codeId": hx(h[:8]), "codeHash": hx(h)}},
        {"name": "other code that meets a bound id",
         "bound": {"codeId": hx(h[:8]), "codeHash": hx(other)}, "put": hx(h), "outcome": "refused",
         "after": {"codeId": hx(h[:8]), "codeHash": hx(other)},
         "note": "the hash in `bound` is made up: a test puts this entry in place and then sets "
                 "the empty module"},
        {"name": "code whose id is zero", "bound": None, "put": hx(zero), "outcome": "refused",
         "after": None,
         "note": "the hash is made up: 8 zero bytes are a claim that names no code"},
    ]
    return {
        "about": "gofractally/psibase#3275, change 1: verify code is named by the first 8 bytes "
                 "of its hash, and an id once bound to a hash is bound for good. Bytes are "
                 "lower-case hex.",
        "rule": ["codeHash = SHA-256(the code's bytes as they are stored: the compressed module); "
                 "the id does not look inside the bytes, and the `code` of the cases below is "
                 "not compressed",
                 "codeId = the first 8 bytes of codeHash, in order",
                 "when code is stored: an id not bound yet is bound to the hash; an id bound to "
                 "the same hash is accepted; an id bound to another hash is refused; 8 zero bytes "
                 "are refused",
                 "removing the code's bytes does not remove the entry"],
        "ids": ids,
        "binding": binding,
    }


# ---------------------------------------------------------------------------------------------
# Code is one Brotli stream; the claim that states what it inflates to
# ---------------------------------------------------------------------------------------------

SETCODE = bytes.fromhex("00000000881d5824")          # the account setcode
SET_CODE = bytes.fromhex("00000000008ad36d")         # its method setCode
MODULE_1 = EMPTY_MODULE + bytes.fromhex("0005046e616d6501")
PAD = b"psibase verify code vector. " * 24
MODULE_2 = EMPTY_MODULE + b"\x00" + bytes([0x80 | ((len(PAD) + 4) & 0x7F), (len(PAD) + 4) >> 7]) \
    + b"\x03pad" + PAD
# MODULE_2 as the reference encoder writes it at its highest quality (`brotli -q 11`, version
# 1.2.0). This program has no inflater: it takes these 52 bytes on trust, and both nodes'
# tests inflate them and compare with the size and hash below.
MODULE_2_BROTLI = bytes.fromhex(
    "a17015c0219f8e99d28524764310bedb7d8fe9309103f6164a7a627f231831a39180cd42603f535bf4547911"
    "7e1ff2d2ef3e2a02")
# A checker's id is the id of its code, whatever that is at the time: made up here.
CODE_CHECKER = sha256(b"the checker of code, made up for these vectors")[:8]


def brotli_stored(data):
    """One complete Brotli stream (RFC 7932) that holds `data` as it is, made by hand. Bits are
    taken from each byte least significant first: the bit 0 (a window of 2^16); one
    meta-block: the bit 0 (not the last), the bits 00 (its length is given in 16 bits), its
    length less one in 16 bits, the bit 1 (not compressed), zero bits to the end of the third
    byte, then the bytes themselves; and the last meta-block, empty: the bits 1 1, so the
    byte 03."""
    assert 1 <= len(data) <= 65536
    return (((len(data) - 1) << 4) | (1 << 20)).to_bytes(3, "little") + data + b"\x03"


def set_code_data(account, vm_type, vm_version, code):
    """The data of `setCode(service, vmType, vmVersion, code)`: 14 as a u32 (the size of the
    fixed part), the account, the two bytes, the code's offset from the start of the fixed
    part (14), then the code with no length before it. So the code begins at byte 18."""
    assert len(account) == 8
    return u32(14) + account + bytes([vm_type, vm_version]) + u32(14) + code


def code_size(code, inflated_size, offset):
    """The data of the claim: the hash of the compressed bytes, then what they inflate to,
    where they begin in the action's data, and how many they are, each a u32."""
    return sha256(code) + struct.pack("<III", inflated_size, offset, len(code))


def code_size_file():
    stored = brotli_stored(MODULE_1)
    assert stored.hex() == "f000100061736d010000000005046e616d650103"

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
        accepted("a module kept as it is, in one meta-block that is not compressed", stored,
                 MODULE_1),
        accepted("a module as the reference encoder compresses it at its highest quality",
                 MODULE_2_BROTLI, MODULE_2),
        accepted("the empty stream: nothing comes out of it", bytes.fromhex("06"), b""),
        accepted("the empty stream as the reference encoder writes it", bytes.fromhex("3f"), b""),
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

    budget = 0x0100                # any pattern: the claim's rule does not read the header
    head = tapos(1_800_000_008, 0, 3, budget)
    credit = action(ALICE, TOKENS, CREDIT, bytes(range(1, 25)))
    set_1 = action(ALICE, SETCODE, SET_CODE, set_code_data(ALICE, 0, 0, stored))
    set_2 = action(ALICE, SETCODE, SET_CODE, set_code_data(ALICE, 0, 0, MODULE_2_BROTLI))
    raw = action(ALICE, SETCODE, SET_CODE, set_code_data(ALICE, 0, 0, EMPTY_MODULE))
    # An action of the same size as set_1 whose data holds other bytes at the same place
    decoy = action(ALICE, SETCODE, SET_CODE, set_code_data(ALICE, 0, 0, bytes(len(stored))))
    # Code inside a larger action: bytes before it and after it
    nested_data = b"some other action's own packing " + MODULE_2_BROTLI + b" and more after it"
    nested = action(ALICE, TOKENS, CREDIT, nested_data)
    at = 18                        # where setCode's data holds the code

    def tx(actions, claim_data):
        return transaction(head, actions, [claim(CODE_CHECKER, claim_data)])

    def case(name, actions, claim_data, outcome, proof=b"", note=None, no_transaction=False):
        out = {"name": name,
               "transaction": None if no_transaction else hx(tx(actions, claim_data)),
               "claim": hx(claim_data), "proof": hx(proof), "outcome": outcome}
        if note:
            out["note"] = note
        return out

    right_1 = code_size(stored, len(MODULE_1), at)
    right_2 = code_size(MODULE_2_BROTLI, len(MODULE_2), at)
    n1, n2 = len(MODULE_1), len(MODULE_2)
    claims = [
        case("code given to setCode by its own account", [set_1], right_1, "accepted"),
        case("compressed code given to setCode", [set_2], right_2, "accepted"),
        case("the code is in the second action", [credit, set_2], right_2, "accepted"),
        case("an action of the same size holds other bytes at the place; the next holds the code",
             [decoy, set_1], right_1, "accepted"),
        case("the code is inside a larger action's data, with bytes before and after it",
             [nested], code_size(MODULE_2_BROTLI, n2, nested_data.index(MODULE_2_BROTLI)),
             "accepted"),
        case("two actions hold the same code: the first decides, and it is the same bytes",
             [set_1, set_1], right_1, "accepted"),
        case("the size stated is one too small", [set_1], code_size(stored, n1 - 1, at),
             "refused"),
        case("the size stated is one too large", [set_1], code_size(stored, n1 + 1, at),
             "refused"),
        case("the compressed code with a size one too small", [set_2],
             code_size(MODULE_2_BROTLI, n2 - 1, at), "refused"),
        case("the place is one byte early: the bytes there have another hash", [set_1],
             code_size(stored, n1, at - 1), "refused"),
        case("the place is past the end of every action's data", [credit, set_1],
             code_size(stored, n1, at + 1), "refused"),
        case("the hash of other code", [set_1],
             sha256(MODULE_2_BROTLI) + right_1[32:], "refused"),
        case("only the first bytes of the code are named: they have their own hash, and are no "
             "stream", [set_1], code_size(stored[:-1], n1, at), "refused"),
        case("the bytes are there and are a module that was not compressed", [raw],
             code_size(EMPTY_MODULE, len(EMPTY_MODULE), at), "refused"),
        case("the transaction holds no such bytes (it has one other action)", [credit], right_1,
             "refused"),
        case("a proof that is not empty", [set_1], right_1, "refused", proof=b"\x00"),
        case("the claim's data one byte short", [set_1], right_1[:-1], "refused"),
        case("the claim's data one byte long", [set_1], right_1 + b"\x00", "refused"),
        case("the claim is of no transaction (a claim in a block's header)", [], right_1,
             "refused", no_transaction=True),
    ]
    return {
        "about": "gofractally/psibase#3275 and #2480: code is stored as one Brotli stream, and "
                 "the claim that states what code inflates to. Bytes are lower-case hex.",
        "rule": ["code is exactly one complete Brotli stream as RFC 7932 defines it: no byte "
                 "after its end, not cut short, no dictionary given to the decoder, not the "
                 "large-window extension",
                 "the claim's data is 44 bytes: codeHash (SHA-256 of the compressed bytes), "
                 "then inflatedSize, offset and size, each a u32, least significant byte first; "
                 "its proof is empty",
                 "the claim holds if the transaction it is a claim of has an action whose data "
                 "holds, from byte `offset`, `size` bytes with that hash, and those bytes are "
                 "one stream that inflates to exactly `inflatedSize` bytes",
                 "the actions are tried in order; nothing else of the transaction is read"],
        "setCode": {"service": hx(SETCODE), "method": hx(SET_CODE), "account": hx(ALICE),
                    "vmType": 0, "vmVersion": 0, "code": hx(stored),
                    "data": hx(set_code_data(ALICE, 0, 0, stored)), "codeOffset": at},
        "checker": hx(CODE_CHECKER),
        "streams": streams,
        "claims": claims,
    }


def main():
    out_dir = sys.argv[1]
    checked = check_named_block()
    assert value(0xFFFF) == TOP
    assert all(value(p) < value(p + 1) for p in range(0xFFFF)), "strictly increasing"
    assert tapos(1_700_000_000, 0, 7, 0).hex() == "00f15365000000000000070000"
    for name, make in (("signed-transaction.json", signed_transaction_file),
                       ("claim-gas.json", claim_gas_file),
                       ("code-id.json", code_id_file),
                       ("code-size.json", code_size_file)):
        with open(os.path.join(out_dir, name), "w") as f:
            json.dump(make(), f, indent=1)
            f.write("\n")
    sys.stderr.write("named-block checks against a walk of the record: %d\n" % checked)


if __name__ == "__main__":
    main()
