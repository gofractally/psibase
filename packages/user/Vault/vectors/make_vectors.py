#!/usr/bin/env python3 -I
"""Independent reference for the suite-3 key derivation (gofractally/psibase#2554).
Standard library only: hashlib and plain big-integer elliptic-curve arithmetic.
It shares no code with the vault's TypeScript or Rust; both are held to what it writes.

    python3 -I packages/user/Vault/vectors/make_vectors.py packages/user/Vault/vectors/derivation-v3.json

makes `about`, `verifiers`, `cases`, `secretKeys` and `reductions` of that file again and keeps
the rest of it (`prfInput`, `passkeySecretLabel`, `purposes`, `passkeys`) as it is. With no
argument it prints what it makes. `passkeys` are written by the vault's TypeScript, afterwards:

    cd packages/user/Vault/ui && VAULT_WRITE_VECTORS=1 yarn vitest run src/passkey/derivation-v3.test.ts

THE ROOT. `cases` start from W, a passkey's secret of 64 bytes, whose root on a network is
H(1, W). `secretKeys` start from a SECRET KEY as a person types it: its 64 bytes ARE the root
of the network it is typed on, with nothing hashed and no network put to it. And the secret key
shown for a root (`secretKey`, in both) is that root, as 128 small hex characters.

An account's number goes into the keys (`account_number` below is psibase::AccountNumber):
when the coding of account numbers changes, change that one function, run both commands, and
the TypeScript and Rust tests say whether each implementation follows."""
import hashlib, json, struct, sys

SUITE = 3

def H(chain, purpose, *fields):
    assert len(chain) == 32
    return hashlib.sha512(struct.pack("<I", SUITE) + bytes([purpose]) + chain + b"".join(fields)).digest()

def u64(v):
    return struct.pack("<Q", v)

# ---- account name -> number (psibase::AccountNumber: doc/src/specifications/data-formats/account-numbers.md)
# A name of 1..24 characters of a-z, 0-9 and single inner hyphens is coded by a first-order arithmetic coder over
# the 798-byte model (rust/psibase_names/src/account-model.bin) into 55 bits, above the subaccount's byte (0 here).
# A name whose code does not fit is the XXH64 of its spelling; none of the names here is one, and this refuses it.
import os, re
from itertools import accumulate
_MODEL = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "..", "rust", "psibase_names", "src", "account-model.bin"), "rb").read()
assert len(_MODEL) == 798
SYMBOLS = "\0eaorintsldhmcuygbpkw-f12v0j3z9x47856q"
ROWS = [list(accumulate((1 << e for byte in _MODEL[o:o + 19] for e in (byte & 15, byte >> 4)), initial=0)) for o in range(0, 798, 21)]
for _o, _row in zip(range(0, 798, 21), ROWS): assert _row[-1] == _MODEL[_o + 19] + 256 * _MODEL[_o + 20]
NAME = re.compile(r"[a-z0-9]+(-[a-z0-9]+)*")
HALF, QUARTER, MASK = 1 << 31, 1 << 30, (1 << 32) - 1

def account_number(name):
    if len(name) > 24 or not NAME.fullmatch(name): return 0
    low, high, row, bits, deferred = 0, MASK, ROWS[0], "", 0
    for ch in name + "\0":
        symbol = SYMBOLS.index(ch)
        width = high - low + 1
        low, high = low + width * row[symbol] // row[-1], low + width * row[symbol + 1] // row[-1] - 1
        row = ROWS[symbol]
        while True:
            if (low ^ high) < HALF:
                bits += "1" + "0" * deferred if low >= HALF else "0" + "1" * deferred
                deferred = 0
            elif QUARTER <= low and high < 3 * QUARTER:
                deferred += 1
                low -= QUARTER
                high -= QUARTER
            else:
                break
            if len(bits) + deferred > 53: raise ValueError(name + ": its number is a hash (XXH64), which this script does not make")
            low, high = (low * 2) & MASK, (high * 2 + 1) & MASK
    bits += "1" + "0" * (deferred + 1) if low >= QUARTER else "0" + "1" * (deferred + 1)
    return int(bits.ljust(55, "0"), 2) << 8

# ---- curves (short Weierstrass y^2 = x^3 + a x + b over F_p)
CURVES = {
    "secp256k1": dict(
        p=2**256 - 2**32 - 977, a=0, b=7,
        gx=0x79BE667EF9DCBBAC55A06295CE870B07029BFCDB2DCE28D959F2815B16F81798,
        gy=0x483ADA7726A3C4655DA4FBFC0E1108A8FD17B448A68554199C47D08FFB10D4B8,
        n=0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141, size=32, wide=48),
    "P-256": dict(
        p=0xFFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF, a=-3,
        b=0x5AC635D8AA3A93E7B3EBBD55769886BC651D06B0CC53B0F63BCE3C3E27D2604B,
        gx=0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296,
        gy=0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5,
        n=0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551, size=32, wide=48),
    "P-384": dict(
        p=2**384 - 2**128 - 2**96 + 2**32 - 1, a=-3,
        b=0xB3312FA7E23EE7E4988E056BE3F82D19181D9C6EFE8141120314088F5013875AC656398D8A2ED19D2A85C8EDD3EC2AEF,
        gx=0xAA87CA22BE8B05378EB1C71EF320AD746E1D3B628BA79B9859F741E082542A385502F25DBF55296C3A545E3872760AB7,
        gy=0x3617DE4A96262C6F5D9E98BF9292DC29F8F41DBD289A147CE9DA3113B5F0B8C00A60B1CE1D7E819D7A431D7C90EA0E5F,
        n=0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFC7634D81F4372DDF581A0DB248B0A77AECEC196ACCC52973, size=48, wide=72),
}
VERIFIER_CURVE = {"verify-k1": "secp256k1", "verify-r1": "P-256", "verify-384": "P-384"}

def ec_add(c, P, Q):
    p = c["p"]
    if P is None: return Q
    if Q is None: return P
    if P[0] == Q[0]:
        if (P[1] + Q[1]) % p == 0: return None
        lam = (3 * P[0] * P[0] + c["a"]) * pow(2 * P[1], -1, p) % p
    else:
        lam = (Q[1] - P[1]) * pow(Q[0] - P[0], -1, p) % p
    x = (lam * lam - P[0] - Q[0]) % p
    return (x, (lam * (P[0] - x) - P[1]) % p)

def ec_mul(c, k):
    R, A = None, (c["gx"], c["gy"])
    while k:
        if k & 1: R = ec_add(c, R, A)
        A = ec_add(c, A, A)
        k >>= 1
    return R

def compressed(c, d):
    x, y = ec_mul(c, d)
    assert (y * y - (x ** 3 + c["a"] * x + c["b"])) % c["p"] == 0
    return bytes([2 + (y & 1)]) + x.to_bytes(c["size"], "big")

# ---- the in-module rule: from a type seed only
def stream(type_seed, n):
    out, i = b"", 0
    while len(out) < n:
        out += hashlib.sha512(type_seed + bytes([i])).digest()
        i += 1
    return out[:n]

def reduce_wide(c, wide):
    assert len(wide) == c["wide"]
    return (int.from_bytes(wide, "big") % (c["n"] - 1)) + 1

def scalar(curve, type_seed):
    assert len(type_seed) == 64
    c = CURVES[curve]
    return reduce_wide(c, stream(type_seed, c["wide"]))

def key(chain, seed, verifier):
    curve = VERIFIER_CURVE[verifier]
    c = CURVES[curve]
    ts = H(chain, 9, seed, u64(account_number(verifier)))
    d = scalar(curve, ts)
    assert 1 <= d < c["n"]
    return {"curve": curve, "typeSeed": ts.hex(), "privateKey": d.to_bytes(c["size"], "big").hex(), "publicKey": compressed(c, d).hex()}

def keys(chain, seed, verifiers):
    return {v: key(chain, seed, v) for v in verifiers}

def below(name, chain, start, root, account, owner_seq, active_seq):
    """What a root makes on one network. `start`: what the root was arrived at from."""
    assert len(root) == 64
    n = account_number(account)
    assert n != 0
    owner = H(chain, 3, root, u64(n), u64(owner_seq))
    active = H(chain, 4, owner, u64(n), u64(active_seq))
    guest = H(chain, 2, root)
    all3 = list(VERIFIER_CURVE)
    return {
        "name": name,
        "chainId": chain.hex(), **start,
        "account": account, "accountNumber": str(n),
        "ownerSeq": str(owner_seq), "activeSeq": str(active_seq),
        "root": root.hex(),
        # The secret key shown for this root: the root, written out.
        "secretKey": root.hex(),
        "guestSeed": guest.hex(), "guest": keys(chain, guest, ["verify-k1"]),
        "ownerSeed": owner.hex(), "owner": keys(chain, owner, all3),
        "activeSeed": active.hex(), "active": keys(chain, active, all3),
        "listLocator": H(chain, 5, root)[:32].hex(),
        "listKey": H(chain, 6, root)[:32].hex(),
        "vaultWrapKey": H(chain, 7, root, u64(n))[:32].hex(),
        "vaultSecret": H(chain, 8, root, u64(n))[:32].hex(),
    }

def case(name, chain, secret, account, owner_seq, active_seq):
    """From W, a passkey's secret: the root is this network's H(1, W)."""
    assert len(secret) == 64
    return below(name, chain, {"secret": secret.hex()}, H(chain, 1, secret), account, owner_seq, active_seq)

HEX = "0123456789abcdef"

def secret_key_case(name, chain, typed, account, owner_seq, active_seq):
    """From a secret key as it is typed: its 64 bytes are the root, as they are."""
    text = typed.lstrip()
    if text[:2].lower() == "0x": text = text[2:]
    digits = "".join(ch for ch in text.lower() if ch in HEX)
    assert len(digits) == 128
    root = bytes(int(digits[i:i + 2], 16) for i in range(0, 128, 2))
    made = below(name, chain, {"typed": typed}, root, account, owner_seq, active_seq)
    assert made["root"] == made["secretKey"] == digits
    return made

def reductions():
    out = []
    for curve, c in CURVES.items():
        n, w = c["n"], c["wide"]
        top = (1 << (8 * w)) - 1
        for label, v in [("zero", 0), ("one", 1), ("n-2", n - 2), ("n-1", n - 1), ("n", n), ("2(n-1)-1", 2 * (n - 1) - 1), ("all ones", top),
                         ("a multiple of n-1 near the top", (top // (n - 1)) * (n - 1)), ("one below it", (top // (n - 1)) * (n - 1) - 1)]:
            d = reduce_wide(c, v.to_bytes(w, "big"))
            assert 1 <= d < n
            out.append({"curve": curve, "what": label, "wide": v.to_bytes(w, "big").hex(), "privateKey": d.to_bytes(c["size"], "big").hex()})
    return out

ABOUT = ("Suite 3 key derivation (gofractally/psibase#2554). `cases` (from W, a passkey's secret of 64 bytes: the root is "
         "H(1, W) on the case's network), `secretKeys` (from a secret key as it is typed: its 64 bytes ARE the root of the network it "
         "is typed on) and `reductions` are made by an independent script (python3 standard library only). `secretKey`, wherever it "
         "is, is the secret key shown for that root: the root itself, 128 small hex characters. `passkeys` (a passkey's answer of 32 "
         "bytes made into W, W's root on one network, and that root written as a secret key) are written by the vault's TypeScript "
         "(packages/user/Vault/ui/src/passkey/derivation-v3.test.ts, VAULT_WRITE_VECTORS=1). The TypeScript and the Rust "
         "implementations are both held to all of it. u64 values are decimal strings; everything else is hex.")

def seq_bytes(start, n):
    return bytes((start + i) & 0xFF for i in range(n))

def main():
    one, other = bytes([0x11]) * 32, hashlib.sha256(b"another network").digest()
    key = seq_bytes(0, 64).hex()
    pasted = "  0x " + " ".join(key.upper()[i:i + 8] for i in range(0, 64, 8)) + "\n" + key.upper()[64:] + "\n"
    made = {
        "about": ABOUT,
        "verifiers": {v: {"number": str(account_number(v)), "curve": c} for v, c in VERIFIER_CURVE.items()},
        "cases": [
            case("alice, first keys", bytes([0x11]) * 32, seq_bytes(0, 64), "alice", 0, 0),
            case("alice, both keys changed", bytes([0x11]) * 32, seq_bytes(0, 64), "alice", 3, 7),
            case("another account, same passkey", bytes([0x11]) * 32, seq_bytes(0, 64), "bob-2", 0, 1),
            case("another network and passkey, large sequence numbers", hashlib.sha256(b"another network").digest(),
                 hashlib.sha256(b"out1").digest() + hashlib.sha256(b"out2").digest(), "carol9", 2**32 + 5, 2**64 - 1),
        ],
        # (The bytes of the first case's W, typed as a secret key: another root, and other keys.)
        "secretKeys": [
            secret_key_case("a secret key typed, alice", one, key, "alice", 0, 0),
            secret_key_case("the same secret key typed on another network: the same root, and other keys", other, key, "alice", 0, 0),
            secret_key_case("a secret key as a person pastes it, large sequence numbers", one, pasted, "bob-2", 2**32 + 5, 2**64 - 1),
        ],
        "reductions": reductions(),
    }
    assert made["secretKeys"][0]["root"] == made["secretKeys"][1]["root"] == made["secretKeys"][2]["root"] == key
    assert made["secretKeys"][0]["root"] == made["cases"][0]["secret"] and made["secretKeys"][0]["root"] != made["cases"][0]["root"]
    assert made["secretKeys"][0]["owner"] != made["secretKeys"][1]["owner"] and made["secretKeys"][0]["owner"] != made["cases"][0]["owner"]
    # sanity on the name encoder against known shapes
    assert account_number("") == 0 and account_number("-a") == 0 and account_number("a-") == 0 and account_number("A") == 0
    if len(sys.argv) > 1:
        doc = json.load(open(sys.argv[1]))
        for name in made:
            doc[name] = made[name]
        open(sys.argv[1], "w").write(json.dumps(doc, indent=2) + "\n")
    else:
        sys.stdout.write(json.dumps(made, indent=2) + "\n")

if __name__ == "__main__":
    main()
