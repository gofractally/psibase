#!/usr/bin/env python3 -I
"""Independent reference for the suite-3 key derivation (gofractally/psibase#2554).
Standard library only: hashlib and plain big-integer elliptic-curve arithmetic.
It shares no code with the vault's TypeScript or Rust; both are held to what it writes.

    python3 -I packages/user/Vault/vectors/make_vectors.py packages/user/Vault/vectors/derivation-v3.json

writes the whole of that file. With no argument it prints what it makes.

THE SEED. Everything of one person on one network is made of that network's SEED S: 32 bytes
that are a secp256k1 key number (above 0, below the group's order n).

    a passkey that answers : S = the first 32 bytes of H(11, answer), `answer` its 32 bytes
    a secret key, typed    : S = the 32 bytes the text holds
    W    = SHA-512("psibase/vault/passkey-secret/v1\n" || S)
    root = H(1, W)                 and everything below the root as before

A SECRET KEY IS A SEED AS IT IS WRITTEN: Bitcoin's wallet import format (WIF), 52 characters
that start with K or L (`secretKey` here). It is read in that form and in the older one of 51
characters that start with 5, with spaces and line ends dropped; a test network's forms and
anything that is no key are refused, each with its reason (`refused`). 32 bytes that are no key
number (0, or n and above: about 1 in 2^128, so no answer of a passkey that gives them can be
found) are made one by the rule every key number here is made by, (them mod (n - 1)) + 1
(`seedRule`). `passkeys` start from a passkey's answer, `secretKeys` from a key as a person
types it, and `cases` from W (64 bytes), which is where the root and all below it start.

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

# ---- a seed as it is written: Bitcoin's wallet import format, base58 with a check
B58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"
N = CURVES["secp256k1"]["n"]
PASSKEY_SECRET_LABEL = b"psibase/vault/passkey-secret/v1\n"
STAND_IN_ID_LABEL = b"psibase/vault/secret-key/stand-in-id/v1\n"

def b58(data):
    n, out = int.from_bytes(data, "big"), ""
    while n:
        n, r = divmod(n, 58)
        out = B58[r] + out
    return "1" * (len(data) - len(data.lstrip(b"\0"))) + out

def unb58(text):
    n = 0
    for ch in text: n = n * 58 + B58.index(ch)
    return b"\0" * (len(text) - len(text.lstrip("1"))) + n.to_bytes((n.bit_length() + 7) // 8, "big")

def check4(payload):
    return hashlib.sha256(hashlib.sha256(payload).digest()).digest()[:4]

def wif(secret, compressed=True, version=0x80, flag=1):
    """base58(version || secret || [flag] || check). What is written is compressed, version 0x80."""
    payload = bytes([version]) + secret + (bytes([flag]) if compressed else b"")
    return b58(payload + check4(payload))

def read_typed(text):
    """A secret key as a person types it: (its 32 bytes, None), or (None, why it is none)."""
    t = "".join(ch for ch in text if ch in B58)
    if not t: return None, "empty"
    if t[0] in "c9": return None, "test-network"
    if t[0] not in "KL5": return None, "start"
    want = 51 if t[0] == "5" else 52
    if len(t) < want: return None, "too-short"
    if len(t) > want: return None, "too-long"
    raw = unb58(t)
    if len(raw) not in (37, 38): return None, "not-a-key"
    payload, check = raw[:-4], raw[-4:]
    if check4(payload) != check: return None, "check"
    if payload[0] != 0x80 or (len(payload) == 34 and payload[33] != 1): return None, "not-a-key"
    if not 0 < int.from_bytes(payload[1:33], "big") < N: return None, "not-a-key"
    return payload[1:33], None

def as_seed(b32):
    """32 bytes as a seed: themselves where they are a key number, else (them mod (n - 1)) + 1."""
    assert len(b32) == 32
    v = int.from_bytes(b32, "big")
    return b32 if 0 < v < N else ((v % (N - 1)) + 1).to_bytes(32, "big")

def seed_of(chain, answer):
    assert len(answer) == 32
    return as_seed(H(chain, 11, answer)[:32])

def widened(seed):
    assert len(seed) == 32
    return hashlib.sha512(PASSKEY_SECRET_LABEL + seed).digest()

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

def from_seed(name, chain, start, seed, account, owner_seq, active_seq):
    """From a network's seed: W, the root, and what the root makes there. `secretKey`: the seed as it is written."""
    assert as_seed(seed) == seed
    w = widened(seed)
    written = wif(seed)
    assert len(written) == 52 and written[0] in "KL" and read_typed(written) == (seed, None)
    start = {**start, "seed": seed.hex(), "secretKey": written, "standInId": hashlib.sha256(STAND_IN_ID_LABEL + seed).hexdigest(), "secret": w.hex()}
    return below(name, chain, start, H(chain, 1, w), account, owner_seq, active_seq)

def passkey_case(name, chain, answer, account, owner_seq, active_seq):
    """From a passkey's answer: this network's seed is the first 32 bytes of H(11, answer)."""
    return from_seed(name, chain, {"answer": answer.hex()}, seed_of(chain, answer), account, owner_seq, active_seq)

def secret_key_case(name, chain, typed, account, owner_seq, active_seq):
    """From a secret key as it is typed: the 32 bytes it holds are the seed of the network it is typed on."""
    seed, why = read_typed(typed)
    assert why is None, (name, why)
    return from_seed(name, chain, {"typed": typed}, seed, account, owner_seq, active_seq)

def refused(what, typed, reason):
    assert read_typed(typed) == (None, reason), (what, read_typed(typed))
    return {"what": what, "typed": typed, "reason": reason}

def seed_rule():
    out = []
    for what, v in [("one", 1), ("n-1", N - 1), ("an ordinary 32 bytes", int.from_bytes(hashlib.sha256(b"an ordinary 32 bytes").digest(), "big")),
                    ("zero", 0), ("n", N), ("n+1", N + 1), ("all ones", 2**256 - 1)]:
        b32 = v.to_bytes(32, "big")
        seed = as_seed(b32)
        assert 0 < int.from_bytes(seed, "big") < N and (seed == b32) == (0 < v < N)
        out.append({"what": what, "bytes": b32.hex(), "seed": seed.hex()})
    return out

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

ABOUT = ("Suite 3 key derivation (gofractally/psibase#2554), all of it made by an independent script (make_vectors.py beside this "
         "file: python3 standard library only). `passkeys`: from a passkey's answer of 32 bytes, this network's seed S (the first 32 "
         "bytes of H(11, answer)), S as it is written (`secretKey`: a WIF of 52 characters), W = SHA-512(label || S), the root H(1, W) "
         "and what the root makes. `secretKeys`: from a secret key as a person types it (`typed`), the seed it holds and the same below "
         "it. `refused`: what is typed and is no secret key, and why. `seedRule`: 32 bytes as a seed (themselves where they are a "
         "secp256k1 key number; else (them mod (n - 1)) + 1). `cases`: from W (64 bytes), the root and what it makes. `reductions`: a "
         "wide number as a private key, at the edges. Purpose 10 is reserved and not used here. The TypeScript and the Rust "
         "implementations are both held to all of it. u64 values are decimal strings; a secret key is its text; everything else is hex.")

PURPOSES = {"root": 1, "guest": 2, "owner": 3, "active": 4, "listLocator": 5, "listKey": 6, "vaultWrap": 7, "vaultSecret": 8, "typeSeed": 9, "seed": 11}

def seq_bytes(start, n):
    return bytes((start + i) & 0xFF for i in range(n))

def main():
    one, other = bytes([0x11]) * 32, hashlib.sha256(b"another network").digest()
    answer, answer2 = seq_bytes(0, 32), hashlib.sha256(b"another passkey").digest()
    passkeys = [
        passkey_case("a passkey's answer, alice", one, answer, "alice", 0, 0),
        passkey_case("the same passkey on another network: another seed, another secret key, other keys", other, answer, "alice", 0, 0),
        passkey_case("another passkey, large sequence numbers", other, answer2, "carol9", 2**32 + 5, 2**64 - 1),
    ]
    here, there = passkeys[0], passkeys[1]
    assert here["answer"] == there["answer"] and here["seed"] != there["seed"] and here["secretKey"] != there["secretKey"]
    assert here["secret"] != there["secret"] and here["root"] != there["root"] and here["owner"] != there["owner"]
    key = here["secretKey"]
    seed = bytes.fromhex(here["seed"])
    pasted = "  " + " ".join(key[i:i + 4] for i in range(0, 28, 4)) + "\r\n" + key[28:] + "\n"
    older = wif(seed, compressed=False)
    assert len(older) == 51 and older[0] == "5" and pasted != key
    secret_keys = [
        secret_key_case("the first passkey's secret key, typed where it was shown: the passkey's own seed, root and keys", one, key, "alice", 0, 0),
        secret_key_case("the same secret key typed on another network: the same seed, another root, and not the passkey's keys there", other, key, "alice", 0, 0),
        secret_key_case("a secret key as a person pastes it (spaces, line ends), large sequence numbers", one, pasted, "bob-2", 2**32 + 5, 2**64 - 1),
        secret_key_case("the older form of 51 characters: the same seed, written again in 52", one, older, "alice", 0, 0),
    ]
    for name in ["seed", "secretKey", "secret", "root", "owner", "active", "guest", "vaultSecret"]:
        assert secret_keys[0][name] == here[name] and secret_keys[3][name] == here[name], name
    assert secret_keys[1]["seed"] == here["seed"] and secret_keys[1]["secret"] == here["secret"]
    assert secret_keys[1]["root"] not in (here["root"], there["root"]) and secret_keys[1]["owner"] not in (here["owner"], there["owner"])
    assert secret_keys[2]["seed"] == here["seed"] and secret_keys[2]["root"] == here["root"]

    swapped = key[:20] + key[21] + key[20] + key[22:]
    typo = key[:30] + ("x" if key[30] != "x" else "y") + key[31:]
    assert swapped != key and len(typo) == 52
    old_hex = "4b" + seq_bytes(1, 63).hex()
    other_version = wif(seed, version=0x81)
    assert other_version[0] in "KL" and len(other_version) == 52
    made = {
        "about": ABOUT,
        "suite": SUITE,
        "prfInput": "psibase/prf/application-key/v1",
        "passkeySecretLabel": PASSKEY_SECRET_LABEL.decode(),
        "purposes": PURPOSES,
        "verifiers": {v: {"number": str(account_number(v)), "curve": c} for v, c in VERIFIER_CURVE.items()},
        "passkeys": passkeys,
        "secretKeys": secret_keys,
        "refused": [
            refused("nothing typed", "", "empty"),
            refused("spaces and line ends only", "  \r\n\t ", "empty"),
            refused("the last character lost", key[:-1], "too-short"),
            refused("the first characters only", key[:8], "too-short"),
            refused("the older form, one character lost", older[:-1], "too-short"),
            refused("one character more", key + "3", "too-long"),
            refused("the key twice", key + " " + key, "too-long"),
            refused("a typo: one character is another", typo, "check"),
            refused("a typo: two characters changed places", swapped, "check"),
            refused("the older form with a typo", older[:25] + ("A" if older[25] != "A" else "B") + older[26:], "check"),
            refused("a test network's key (52 characters, starts with c)", wif(seed, version=0xEF), "test-network"),
            refused("a test network's key in the older form (51 characters, starts with 9)", wif(seed, compressed=False, version=0xEF), "test-network"),
            refused("a test network's key, not yet whole", wif(seed, version=0xEF)[:10], "test-network"),
            refused("128 hex characters, as a secret key once was written", old_hex, "start"),
            refused("a first character that no secret key starts with", "M" + key[1:], "start"),
            refused("zero as the key number, with a right check", wif(bytes(32)), "not-a-key"),
            refused("the group's order as the key number, with a right check", wif(N.to_bytes(32, "big")), "not-a-key"),
            refused("another mark than 01 after the key number, with a right check", wif(seed, flag=2), "not-a-key"),
            refused("another version than 0x80, with a right check", other_version, "not-a-key"),
        ],
        "seedRule": seed_rule(),
        "cases": [
            case("alice, first keys", bytes([0x11]) * 32, seq_bytes(0, 64), "alice", 0, 0),
            case("alice, both keys changed", bytes([0x11]) * 32, seq_bytes(0, 64), "alice", 3, 7),
            case("another account, same passkey", bytes([0x11]) * 32, seq_bytes(0, 64), "bob-2", 0, 1),
            case("another network and passkey, large sequence numbers", hashlib.sha256(b"another network").digest(),
                 hashlib.sha256(b"out1").digest() + hashlib.sha256(b"out2").digest(), "carol9", 2**32 + 5, 2**64 - 1),
        ],
        "reductions": reductions(),
    }
    # (The codec against Bitcoin's own example: the key number 0c28...aa1d in its two forms.)
    wiki = bytes.fromhex("0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d")
    assert wif(wiki) == "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617" and wif(wiki, compressed=False) == "5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ"
    assert read_typed("KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617") == (wiki, None) and read_typed("5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ") == (wiki, None)
    # sanity on the name encoder against known shapes
    assert account_number("") == 0 and account_number("-a") == 0 and account_number("a-") == 0 and account_number("A") == 0
    if len(sys.argv) > 1:
        open(sys.argv[1], "w").write(json.dumps(made, indent=2) + "\n")
    else:
        sys.stdout.write(json.dumps(made, indent=2) + "\n")

if __name__ == "__main__":
    main()
